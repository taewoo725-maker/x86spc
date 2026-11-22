/* 만든이: KimTaeWoo */
/* x86spc - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/*
 * x1_headless.c - X1 / X1 turbo 헤드리스 부팅 시험기 (src/x1.c)
 *   ipl.rom 을 올리고 D88 디스크를 꽂아 N 프레임 돌린 뒤 글자 화면(글자 RAM)과 장치 상태를 덤프한다.
 * 사용법: x1run --ipl ipl.rom [--ank8 ank8.rom] [--disk a.d88] [--diskb b.d88] [--frames N] [--turbo]
 *              [--io N] [--key CODE@FRAME[+HOLD]] [--ppm out.ppm] [--fdc]
 *   --tape x.tap : 카세트 이미지 (메뉴에서 C 키 = 0x43)
 *   --io N  : 처음 N 개 I/O 접근 출력,  --fdc : FDC 접근(0FF8~0FFF)만 출력,  --key : X1 글자 코드(16진)를 그 프레임에 눌러 HOLD 프레임 유지
 */
#include "../src/x1.h"
#include "../src/x1vid.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static uint8_t *slurp(const char *p, size_t *n)
{
    FILE *f = fopen(p, "rb"); if (!f) { fprintf(stderr, "열 수 없음: %s\n", p); return 0; }
    fseek(f, 0, SEEK_END); long l = ftell(f); fseek(f, 0, SEEK_SET);
    uint8_t *b = malloc((size_t)l + 1); if (!b) { fclose(f); return 0; }
    *n = fread(b, 1, (size_t)l, f); fclose(f);
    return b;
}

/* 원시 2D(256 B x 16 섹터 x 트랙) → D88 (시험용: 프런트엔드 다리와 같은 변환). 새 버퍼를 돌려줌 */
static uint8_t *raw_to_d88(const uint8_t *d, size_t size, size_t *outn)
{
    if (size == 0 || size % 4096 || size / 4096 > 160) return 0;
    size_t tracks = size / 4096, cap = 0x2B0 + tracks * 16 * 272;
    uint8_t *o = calloc(1, cap);
    size_t p = 0x2B0;
    for (size_t t = 0; t < tracks; t++) {
        o[0x20 + 4 * t] = (uint8_t)p; o[0x21 + 4 * t] = (uint8_t)(p >> 8); o[0x22 + 4 * t] = (uint8_t)(p >> 16); o[0x23 + 4 * t] = (uint8_t)(p >> 24);
        for (size_t s = 0; s < 16; s++) {
            o[p] = (uint8_t)(t >> 1); o[p + 1] = (uint8_t)(t & 1); o[p + 2] = (uint8_t)(s + 1); o[p + 3] = 1; o[p + 4] = 16; o[p + 14] = 0; o[p + 15] = 1;
            memcpy(o + p + 16, d + (t * 16 + s) * 256, 256);
            p += 272;
        }
    }
    o[0x1C] = (uint8_t)p; o[0x1D] = (uint8_t)(p >> 8); o[0x1E] = (uint8_t)(p >> 16); o[0x1F] = (uint8_t)(p >> 24);
    *outn = p;
    return o;
}
static uint8_t *load_disk(const char *path, size_t *n)
{
    uint8_t *b = slurp(path, n);
    if (!b) return 0;
    if (*n > 0x2B0 + 16) {                                          /* D88: 머리의 크기가 파일과 같거나(작으면 끝에 쓰레기가 붙은 이미지) 트랙 표가 말이 됨 */
        uint32_t sz = (uint32_t)b[0x1C] | (uint32_t)b[0x1D] << 8 | (uint32_t)b[0x1E] << 16 | (uint32_t)b[0x1F] << 24;
        uint32_t t0 = (uint32_t)b[0x20] | (uint32_t)b[0x21] << 8 | (uint32_t)b[0x22] << 16 | (uint32_t)b[0x23] << 24;
        if (sz == *n || (sz < *n && sz >= 0x2B0 + 16 && t0 >= 0x2B0 && (uint64_t)t0 + 16 <= sz)) return b;
    }
    size_t m = 0; uint8_t *o = raw_to_d88(b, *n, &m);
    if (!o) { fprintf(stderr, "디스크 형식을 모름: %s\n", path); return 0; }
    free(b); *n = m;
    return o;
}

static int io_limit, io_count, fdc_only, io_hlo = -1, io_hhi = -1, io_from;
static uint8_t *late_disk; static size_t late_len; static int late_frame = -1;
static void on_io(void *u, int w, uint16_t port, uint8_t v)
{
    X1 *x = (X1 *)u;
    if (fdc_only && (port & 0xFFF8) != 0x0FF8) return;
    if (getenv("X1NZ") && w && v == 0) return;                  /* X1NZ=1: 0 쓰기는 건너뜀 */
    if (io_hlo >= 0 && ((int)(port >> 8) < io_hlo || (int)(port >> 8) > io_hhi)) return;
    if ((int)x->frame_count < io_from) return;                  /* --iofrom F: 그 프레임부터만 */
    if (io_count < io_limit) {
        int line = (int)((uint64_t)x->frame_pos * 256u / x->cpl256);
        int col = (int)(((uint64_t)x->frame_pos * 256u % x->cpl256) * (uint64_t)((x->crtc[0] ? x->crtc[0] : 0x6F) + 1) / x->cpl256);
        printf("  io %s %04X %02X pc=%04X f=%llu line=%d col=%d\n", w ? "W" : "R", port, v, x->cpu.pc, (unsigned long long)x->frame_count, line, col);
        io_count++;
    }
}

static void dump_text(const X1 *x)
{
    int cols = x->crtc[1] ? x->crtc[1] : 80, rows = x->crtc[6] ? x->crtc[6] : 25;
    if (cols > 80) cols = 80;
    int start = ((x->crtc[12] << 8) | x->crtc[13]) & 0x7FF;
    printf("---- text %dx%d start=%03X ----\n", cols, rows, start);
    for (int r = 0; r < rows; r++) {
        char line[96]; int n = 0;
        for (int c = 0; c < cols; c++) {
            uint8_t ch = x->tvram[(start + r * cols + c) & 0x7FF];
            line[n++] = (ch >= 0x20 && ch < 0x7F) ? (char)ch : (ch ? '.' : ' ');
        }
        while (n > 0 && line[n - 1] == ' ') n--;
        line[n] = 0;
        printf("%s\n", line);
    }
}

int main(int argc, char **argv)
{
    int dipv = -1; uint8_t *hdbuf[2] = { 0, 0 }; size_t hdlen[2] = { 0, 0 }; const char *hdsave = 0;
    const char *cartp = 0, *fmwavp = 0;
    const char *ipl = 0, *ank8 = 0, *ank16 = 0, *kdir = 0, *hdp[2] = { 0, 0 }, *da = 0, *db = 0, *ppm = 0, *tape = 0;
    int frames = 300, turbo = 0, tapeinv = 0, pcwatch = -1, romentry = 0, trace_n = 0, pcsample = 0, nopcatch = 0, shots[16], nshots = 0; unsigned dump_a = 0, dump_n = 0;
    struct { int code, frame, hold; } keys[512]; int nkeys = 0;
    for (int i = 1; i < argc; i++) {
        if (!strcmp(argv[i], "--ipl") && i + 1 < argc) ipl = argv[++i];
        else if (!strcmp(argv[i], "--ank8") && i + 1 < argc) ank8 = argv[++i];
        else if (!strcmp(argv[i], "--ank16") && i + 1 < argc) ank16 = argv[++i];
        else if (!strcmp(argv[i], "--dip") && i + 1 < argc) dipv = (int)strtol(argv[++i], 0, 16);   /* turbo DIP 스위치 값(16진, 1FF0): 0F = 자동 부팅 SASI 하드 */
        else if (!strcmp(argv[i], "--hdsave") && i + 1 < argc) hdsave = argv[++i];                  /* 끝난 뒤 HD0 이미지를 이 파일로 저장(쓰기 시험) */
        else if (!strcmp(argv[i], "--hd0") && i + 1 < argc) hdp[0] = argv[++i];                 /* 하드디스크 이미지 (turbo, SASI) */
        else if (!strcmp(argv[i], "--hd1") && i + 1 < argc) hdp[1] = argv[++i];
        else if (!strcmp(argv[i], "--kanji") && i + 1 < argc) kdir = argv[++i];                 /* 폴더 안의 kanji1~4.rom */
        else if (!strcmp(argv[i], "--disk") && i + 1 < argc) da = argv[++i];
        else if (!strcmp(argv[i], "--diskb") && i + 1 < argc) db = argv[++i];
        else if (!strcmp(argv[i], "--frames") && i + 1 < argc) frames = atoi(argv[++i]);
        else if (!strcmp(argv[i], "--io") && i + 1 < argc) io_limit = atoi(argv[++i]);
        else if (!strcmp(argv[i], "--iofrom") && i + 1 < argc) io_from = atoi(argv[++i]);
        else if (!strcmp(argv[i], "--fdc")) fdc_only = 1;
        else if (!strcmp(argv[i], "--iohi") && i + 1 < argc) { if (sscanf(argv[++i], "%x-%x", &io_hlo, &io_hhi) < 2) io_hhi = io_hlo; }
        else if (!strcmp(argv[i], "--turbo")) turbo = 1;
        else if (!strcmp(argv[i], "--fmwav") && i + 1 < argc) fmwavp = argv[++i];                /* turbo FM(YM2151) 소리를 WAV 로 저장하고 요약 출력 */
        else if (!strcmp(argv[i], "--cart") && i + 1 < argc) cartp = argv[++i];                 /* ROM 카드 (I/O 0E00~0E03) */
        else if (!strcmp(argv[i], "--tape") && i + 1 < argc) tape = argv[++i];
        else if (!strcmp(argv[i], "--tapeinv")) tapeinv = 1;
        else if (!strcmp(argv[i], "--romentry")) romentry = 1;
        else if (!strcmp(argv[i], "--nopcatch")) nopcatch = 1;   /* RAM 에서 NOP(00)을 연속 8번 실행하면 그 직전 40개 명령 이력을 출력하고 끝 */
        else if (!strcmp(argv[i], "--shots") && i + 1 < argc) {   /* --shots F1,F2,... : 그 프레임마다 화면을 <ppm>.<프레임>.ppm 으로 */
            char *t = argv[++i];
            while (*t && nshots < 16) { shots[nshots++] = atoi(t); while (*t && *t != ',') t++; if (*t == ',') t++; }
        }
        else if (!strcmp(argv[i], "--pcsample") && i + 1 < argc) pcsample = atoi(argv[++i]);   /* N 프레임마다 PC 출력 */
        else if (!strcmp(argv[i], "--trace") && i + 1 < argc) trace_n = atoi(argv[++i]);   /* --pcwatch 와 함께: 처음 닿은 뒤 N 개 명령의 PC 를 출력 */
        else if (!strcmp(argv[i], "--pcwatch") && i + 1 < argc) pcwatch = (int)strtol(argv[++i], 0, 16);
        else if (!strcmp(argv[i], "--dump") && i + 1 < argc) sscanf(argv[++i], "%x:%x", &dump_a, &dump_n);
        else if (!strcmp(argv[i], "--ppm") && i + 1 < argc) ppm = argv[++i];
        else if (!strcmp(argv[i], "--type") && i + 1 < argc) {         /* --type FRAME:글자들 (| = 엔터): 6프레임 간격으로 한 글자씩 */
            const char *t = argv[++i]; int fr = atoi(t); const char *c = strchr(t, ':');
            for (c = c ? c + 1 : ""; *c && nkeys < 512; c++, fr += 6) { keys[nkeys].code = *c == '|' ? 0x0D : (unsigned char)*c; keys[nkeys].frame = fr; keys[nkeys].hold = 3; nkeys++; }
        }
        else if (!strcmp(argv[i], "--late-disk") && i + 1 < argc) { char *at = strrchr(argv[++i], '@'); if (at) { *at = 0; late_frame = atoi(at + 1); size_t ln = 0; late_disk = load_disk(argv[i], &ln); late_len = ln; if (!late_disk) return 1; } }
        else if (!strcmp(argv[i], "--key") && i + 1 < argc && nkeys < 512) {
            int code = 0, fr = 0, hold = 3;
            if (sscanf(argv[++i], "%x@%d+%d", &code, &fr, &hold) >= 2) { keys[nkeys].code = code; keys[nkeys].frame = fr; keys[nkeys].hold = hold; nkeys++; }
        } else { fprintf(stderr, "알 수 없는 인수: %s\n", argv[i]); return 2; }
    }
    if (!ipl) { fprintf(stderr, "usage: x1run --ipl ipl.rom [--disk a.d88] [--frames N] ...\n"); return 2; }
    static X1 x;
    x1_init(&x, turbo ? X1_MODEL_TURBO : X1_MODEL_X1);
    size_t n;
    uint8_t *b = slurp(ipl, &n);
    if (!b || !x1_load_rom(&x, 0, b, n)) { fprintf(stderr, "ipl.rom 크기가 맞지 않음 (%zu)\n", n); return 1; }
    if (ank8) { b = slurp(ank8, &n); if (!b || !x1_load_rom(&x, 1, b, n)) { fprintf(stderr, "ank8.rom 크기가 맞지 않음\n"); return 1; } }
    if (ank16) { b = slurp(ank16, &n); if (!b || !x1_load_rom(&x, 2, b, n)) { fprintf(stderr, "ank16.rom 크기가 맞지 않음\n"); return 1; } }
    if (kdir) for (int k = 1; k <= 4; k++) { char kp[512]; snprintf(kp, sizeof kp, "%s/kanji%d.rom", kdir, k); b = slurp(kp, &n); if (!b || !x1_load_rom(&x, 2 + k, b, n)) { fprintf(stderr, "kanji%d.rom 을 못 읽음\n", k); return 1; } }
    if (cartp) { b = slurp(cartp, &n); if (!b) { fprintf(stderr, "ROM 카드를 못 읽음: %s\n", cartp); return 1; } x1_cart_insert(&x, b, (uint32_t)n); }
    if (dipv >= 0) x.dip = (uint8_t)dipv;
    for (int h = 0; h < 2; h++) if (hdp[h]) { b = slurp(hdp[h], &n); hdbuf[h] = b; hdlen[h] = n; if (!b || !x1_hd_insert(&x, h, b, (uint32_t)n)) { fprintf(stderr, "hd image error: %s\n", hdp[h]); return 1; } }
    if (da) { b = load_disk(da, &n); if (!b) return 1; x1_disk_insert(&x, 0, b, (uint32_t)n, 0); }
    if (db) { b = load_disk(db, &n); if (!b) return 1; x1_disk_insert(&x, 1, b, (uint32_t)n, 0); }
    if (tape) { b = slurp(tape, &n); if (b && tapeinv) for (size_t k = 0x28; k < n; k++) b[k] = (uint8_t)~b[k];   /* 파형 극성 반전 (시험용) */
        if (b && !getenv("X1NOREGEN")) n = x1_tape_regen(b, (uint32_t)n);
       if (b && getenv("X1DUMPTAPE")) { FILE *df = fopen(getenv("X1DUMPTAPE"), "wb"); if (df) { fwrite(b, 1, n, df); fclose(df); } }   /* 정규화된 테이프 저장 (시험용) */
       if (!b || !x1_tape_insert(&x, b, (uint32_t)n)) { fprintf(stderr, "tape 형식 오류\n"); return 1; } }
    x.on_io = on_io; x.on_io_user = &x;
    x1_reset(&x);
    static int16_t *fmw; static size_t fmw_n, fmw_cap;          /* --fmwav: turbo FM(YM2151) 소리를 모아 WAV 로 (62.5 kHz 스테레오) */
    for (int f = 0; f < frames; f++) {
        if (fmwavp && x.fm_on && x.fm_n) {
            if (fmw_n + (size_t)x.fm_n * 2 > fmw_cap) { fmw_cap = (fmw_cap + (size_t)x.fm_n * 2) * 2; fmw = realloc(fmw, fmw_cap * sizeof *fmw); }
            for (int i = 0; i < x.fm_n; i++) { int32_t a = x.fm_l[i], b = x.fm_r[i]; fmw[fmw_n++] = (int16_t)(a > 32767 ? 32767 : a < -32768 ? -32768 : a); fmw[fmw_n++] = (int16_t)(b > 32767 ? 32767 : b < -32768 ? -32768 : b); }
            x.fm_n = 0;
        }
        for (int q = 0; q < nshots && ppm; q++) if (f == shots[q]) {
            static uint32_t sfb[X1_FB_W * X1_FB_H]; char nm[600];
            snprintf(nm, sizeof nm, "%s.%d.ppm", ppm, f);
            x1_render(&x, sfb);
            FILE *sf = fopen(nm, "wb");
            if (sf) { fprintf(sf, "P6\n%d %d\n255\n", X1_FB_W, X1_FB_H); for (int i = 0; i < X1_FB_W * X1_FB_H; i++) { fputc((sfb[i] >> 16) & 255, sf); fputc((sfb[i] >> 8) & 255, sf); fputc(sfb[i] & 255, sf); } fclose(sf); }
        }
        if (pcsample && f % pcsample == 0) printf("PC@%d %04X ram_bank=%02X iff1=%d\n", f, x.cpu.pc, x.ram_bank, x.cpu.iff1);
        if (late_disk && f == late_frame) { x1_disk_insert(&x, 0, late_disk, (uint32_t)late_len, 0); printf("late disk inserted at frame %d\n", f); }   /* --late-disk 파일@프레임: 부팅 메뉴가 뜬 뒤에 디스크를 꽂는 경우 (메뉴의 디스크 삽입과 같음) */
        for (int k = 0; k < nkeys; k++) {
            if (f == keys[k].frame) x1_key(&x, keys[k].code, 1);
            if (f == keys[k].frame + keys[k].hold) x1_key(&x, keys[k].code, 0);
        }
        if (pcwatch < 0 && !romentry && !trace_n && !nopcatch) x1_run_frame(&x);
        else {                                                  /* --pcwatch ADDR: PC 가 처음 그 주소에 닿을 때 레지스터 출력 */
            static int hit, rhit; static uint16_t prev; uint64_t t = x.frame_count + 1;
            static struct { uint16_t pc, af, bc, de, hl, sp; uint8_t op, rb; } ring[40]; static unsigned rn; static int nops;
            while (x.frame_count < t) {
                if (nopcatch) {
                    unsigned k = rn++ % 40; ring[k].pc = x.cpu.pc; ring[k].af = x.cpu.af.w; ring[k].bc = x.cpu.bc.w; ring[k].de = x.cpu.de.w; ring[k].hl = x.cpu.hl.w; ring[k].sp = x.cpu.sp.w; ring[k].op = (x.ram_bank == 0 && x.cpu.pc < 0x8000) ? x.ipl[x.cpu.pc] : x.ram[x.cpu.pc]; ring[k].rb = x.ram_bank;
                    nops = (x.ram_bank && ring[k].op == 0 && x.cpu.pc >= 0x1000) ? nops + 1 : 0;
                    { static int wa = -2, wn; static uint8_t wv;   /* X1WATCHW=주소: 그 RAM 바이트가 바뀌는 순간의 PC·값 (처음 6번, --nopcatch 와 함께) */
                      if (wa == -2) { const char *e = getenv("X1WATCHW"); wa = e ? (int)strtol(e, 0, 16) : -1; if (wa >= 0) wv = x.ram[wa]; }
                      if (wa >= 0 && x.ram[wa] != wv && wn < 6) { wn++; printf("WATCHW %04X %02X->%02X frame=%d prevpc=%04X pc=%04X HL=%04X DE=%04X BC=%04X SP=%04X\n", wa, wv, x.ram[wa], f, ring[(rn + 38) % 40].pc, x.cpu.pc, x.cpu.hl.w, x.cpu.de.w, x.cpu.bc.w, x.cpu.sp.w); } if (wa >= 0) wv = x.ram[wa]; }
                    static int rlo = -2, rhi;
                    if (rlo == -2) { rlo = -1; const char *e = getenv("X1RING"); if (e && sscanf(e, "%x-%x", (unsigned *)&rlo, (unsigned *)&rhi) == 2) {} else rlo = -1; }   /* X1RING=LO-HI: PC 가 그 범위에 처음 들어올 때 이력 출력 (--nopcatch 와 함께) */
                    int rin = rlo >= 0 && x.cpu.pc >= rlo && x.cpu.pc <= rhi && (ring[(rn + 38) % 40].pc < rlo || ring[(rn + 38) % 40].pc > rhi);
                    if (nops >= 8 || rin) {
                        printf("NOPCATCH frame=%d: 연속 NOP 직전 이력\n", f);
                        for (unsigned j = 0; j < 40; j++) { unsigned q = (rn + j) % 40; printf("  %04X %s op=%02X AF=%04X BC=%04X DE=%04X HL=%04X SP=%04X\n", ring[q].pc, ring[q].rb ? "RAM" : "ROM", ring[q].op, ring[q].af, ring[q].bc, ring[q].de, ring[q].hl, ring[q].sp); }
                        return 0;
                    }
                }
                if (romentry && rhit < 6 && x.ram_bank == 0 && x.cpu.pc < 0x1000 && prev >= 0x8000) { rhit++; printf("ROMENTRY pc=%04X hit#%d: frame=%d from=%04X AF=%04X BC=%04X DE=%04X HL=%04X SP=%04X\n", x.cpu.pc, rhit, f, prev, x.cpu.af.w, x.cpu.bc.w, x.cpu.de.w, x.cpu.hl.w, x.cpu.sp.w); }
                if (pcwatch >= 0 && hit < 4 && x.cpu.pc == (uint16_t)pcwatch && prev != (uint16_t)pcwatch) { hit++; printf("PCWATCH %04X hit#%d: frame=%d from=%04X AF=%04X BC=%04X DE=%04X HL=%04X SP=%04X ram_bank=%02X\n", pcwatch, hit, f, prev, x.cpu.af.w, x.cpu.bc.w, x.cpu.de.w, x.cpu.hl.w, x.cpu.sp.w, x.ram_bank); }
                if (trace_n && hit >= 1 && trace_n > 0) { static int tn; if (tn < trace_n) { tn++; printf("T %04X AF=%04X BC=%04X DE=%04X HL=%04X SP=%04X rb=%02X op=%02X\n", x.cpu.pc, x.cpu.af.w, x.cpu.bc.w, x.cpu.de.w, x.cpu.hl.w, x.cpu.sp.w, x.ram_bank, x.ram[x.cpu.pc]); } }
                prev = x.cpu.pc;
                x1_step(&x);
            }
        }
    }
    printf("frames=%d pc=%04X sp=%04X ram_bank=%02X iff1=%d im=%d key_vec=%02X ctc_vec=%02X pend=%02X\n", frames, x.cpu.pc, x.cpu.sp.w, x.ram_bank, x.cpu.iff1, x.cpu.im, x.key_vec, x.ctc_vec, x.irq_pend);
    if (x.ipl_miss) printf("주의: 4 KB IPL 인데 ROM 0x1000 이상을 읽음 → 이 게임은 turbo IPL ROM(32 KB ipl.rom)이 필요합니다\n");
    printf("timing: hres320=%d io_sys=%02X cpl=%.2f frame_len=%u scrn=%02X\n", x.hres320 != 0, x.io_sys, x.cpl256 / 256.0, x.frame_len, x.scrn);
    if (x.model == X1_MODEL_TURBO) printf("dma: en=%d dir=%s A=%04X(%s,m%d) B=%04X(%s,m%d) cnt=%04X len=%04X  fdc mode=%d i=%d n=%d\n", x.dma.enabled, x.dma.dir_a_to_b ? "A>B" : "B>A", x.dma.a_cur, x.dma.a_io ? "io" : "mem", x.dma.a_mode, x.dma.b_cur, x.dma.b_io ? "io" : "mem", x.dma.b_mode, x.dma.cnt, x.dma.len, x.fdc_mode, x.fdc_i, x.fdc_n);
    printf("crtc:"); for (int i = 0; i < 16; i++) printf(" %02X", x.crtc[i]); printf("\n");
    printf("pal B/R/G=%02X/%02X/%02X pri=%02X fdc: cmd=%02X trk=%02X sec=%02X stat=%02X cyl0=%d\n", x.pal[0], x.pal[1], x.pal[2], x.pri, x.fdc_cmd, x.fdc_trk, x.fdc_sec, x.fdc_stat, x.fdc_cyl[0]);
    {   /* VRAM 사용량 요약: 0 이 아닌 바이트 수 */
        int na = 0, nt = 0, nk = 0, ng[2][3] = { { 0 } }, np = 0;
        for (int i = 0; i < 0x800; i++) { na += x.avram[i] != 0; nt += x.tvram[i] != 0; nk += x.kvram[i] != 0; }
        for (int b = 0; b < 2; b++) for (int pl = 0; pl < 3; pl++) for (int i = 0; i < 0x4000; i++) ng[b][pl] += x.gram[b][pl][i] != 0;
        for (int pl = 0; pl < 3; pl++) for (int i = 0; i < 0x800; i++) np += x.pcg[pl][i] != 0;
        printf("vram nonzero: attr=%d text=%d kanji=%d pcg=%d gram0 B/R/G=%d/%d/%d gram1 B/R/G=%d/%d/%d scrn=%02X pri=%02X\n", na, nt, nk, np, ng[0][0], ng[0][1], ng[0][2], ng[1][0], ng[1][1], ng[1][2], x.scrn, x.pri);
    }
    dump_text(&x);
    if (getenv("X1GDUMP")) {                                      /* X1GDUMP=뱅크:면:주소:개수 (16진) — 그래픽 RAM 바이트 */
        unsigned gb = 0, gp = 0, ga = 0, gn = 0;
        if (sscanf(getenv("X1GDUMP"), "%x:%x:%x:%x", &gb, &gp, &ga, &gn) == 4)
            for (unsigned i = 0; i < gn; i++) { if (!(i & 15)) printf("\nG%u.%u.%04X:", gb & 1, gp % 3, (ga + i) & 0x3FFF); printf(" %02X", x.gram[gb & 1][gp % 3][(ga + i) & 0x3FFF]); }
        printf("\n");
    }
    if (getenv("X1CELLS")) printf("cells: avram[7FF]=%02X tvram[7FF]=%02X kvram[7FF]=%02X  avram[3FF]=%02X tvram[3FF]=%02X kvram[3FF]=%02X  crtc9=%02X\n", x.avram[0x7FF], x.tvram[0x7FF], x.kvram[0x7FF], x.avram[0x3FF], x.tvram[0x3FF], x.kvram[0x3FF], x.crtc[9]);
    if (hdsave && hdbuf[0]) { FILE *hf = fopen(hdsave, "wb"); if (hf) { fwrite(hdbuf[0], 1, hdlen[0], hf); fclose(hf); } }
    if (getenv("X1KDUMP")) {                                      /* X1KDUMP=1: 속성·글자·한자 VRAM 을 행마다 16진으로 */
        int cols = x.crtc[1] ? x.crtc[1] : 80, rows = x.crtc[6] ? x.crtc[6] : 25, start = ((x.crtc[12] << 8) | x.crtc[13]) & 0x7FF;
        for (int r = 0; r < rows; r++) {
            printf("K%02d:", r);
            for (int c = 0; c < cols && c < 40; c++) { int a = (start + r * cols + c) & 0x7FF; printf(" %02X%02X%02X", x.avram[a], x.kvram[a], x.tvram[a]); }
            printf("\n");
        }
    }
    if (fmwavp) {                                               /* FM 소리 요약 + WAV */
        int pk = 0; for (size_t i = 0; i < fmw_n; i++) { int v = fmw[i] < 0 ? -fmw[i] : fmw[i]; if (v > pk) pk = v; }
        printf("FM: 접근 %s, 샘플 %zu, 최대 진폭 %d\n", x.fm_on ? "있음" : "없음", fmw_n / 2, pk);
        if (fmw_n) {
            FILE *w = fopen(fmwavp, "wb");
            if (w) {
                uint32_t dl = (uint32_t)(fmw_n * 2), sr = 62500, br = sr * 4, rl = 36 + dl; uint16_t one = 1, two = 2, bits = 16, blk = 4, fmt = 16;
                fwrite("RIFF", 1, 4, w); fwrite(&rl, 4, 1, w); fwrite("WAVEfmt ", 1, 8, w); { uint32_t fl = 16; fwrite(&fl, 4, 1, w); } fwrite(&one, 2, 1, w); fwrite(&two, 2, 1, w);
                fwrite(&sr, 4, 1, w); fwrite(&br, 4, 1, w); fwrite(&blk, 2, 1, w); fwrite(&bits, 2, 1, w); (void)fmt; fwrite("data", 1, 4, w); fwrite(&dl, 4, 1, w); fwrite(fmw, 2, fmw_n, w); fclose(w);
            }
        }
    }
    if (dump_n) {
        for (unsigned a = 0; a < dump_n; a++) {
            if (!(a & 15)) printf("\n%04X:", (dump_a + a) & 0xFFFF);
            printf(" %02X", x.ram[(dump_a + a) & 0xFFFF]);
        }
        printf("\n");
    }
    if (ppm) {                                                  /* 화면 전체(텍스트+그래픽, 640x400) PPM */
        static uint32_t fb[X1_FB_W * X1_FB_H];
        x1_render(&x, fb);
        FILE *f = fopen(ppm, "wb");
        if (f) {
            fprintf(f, "P6\n%d %d\n255\n", X1_FB_W, X1_FB_H);
            for (int i = 0; i < X1_FB_W * X1_FB_H; i++) { fputc((fb[i] >> 16) & 255, f); fputc((fb[i] >> 8) & 255, f); fputc(fb[i] & 255, f); }
            fclose(f);
        }
    }
    return 0;
}
