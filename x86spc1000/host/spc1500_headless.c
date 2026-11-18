/* 만든이: KimTaeWoo */
/* x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/*
 * spc1500_headless.c - SPC-1500 헤드리스 부팅 시험기 (src/spc1500.c)
 *   ROM(ipl.rom basic.rom ss150~153fnt.bin)을 읽어 N 프레임 돌리고 텍스트 화면(글자 RAM)과 CRTC·장치 상태를 덤프한다.
 * 사용법: spc15run --dir machines/SPC-1500 [--frames N] [--dip HEX] [--io N]   (--io: 처음 N 개 I/O 접근을 출력)
 */
#include "../src/spc1500.h"
#include "../src/spc1500vid.h"
#include "../src/spc1500key.h"
#include "../src/spcfdd.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static uint8_t buf[65536];

static size_t load(const char *dir, const char *name, uint8_t *b, size_t cap)
{
    char p[512]; snprintf(p, sizeof p, "%s/%s", dir, name);
    FILE *f = fopen(p, "rb"); if (!f) return 0;
    size_t n = fread(b, 1, cap, f); fclose(f); return n;
}

static int io_limit, io_count;
static struct { int w; uint16_t port; uint8_t v; } ring[64];   /* 마지막 64개 I/O (--watch 두 번째 도달 때 출력) */
static unsigned ring_n;
static struct { int row, bit, frame, hold; } press[16]; static int npress;
static struct { unsigned mask; int frame, hold; } joyp[16]; static int njoy;      /* --joy 마스크@프레임[+유지] : 조이스틱(눌림=1, bit0 위 1 아래 2 왼쪽 3 오른쪽 .. 5·6 단추) */
static int tail, dump_len; static unsigned dump_addr;
static uint16_t br[32][2]; static unsigned br_n;     /* 흐름이 이어지지 않은 곳(분기·호출·반환)의 (출발, 도착) */
static int iow_from = -1, iow_to = -1;                /* --iowin 시작:끝 (프레임): 이 구간의 포트 쓰기를 (pc, 포트 구간)별로 모아 끝에 출력 */
static struct { uint16_t pc, lo, hi; unsigned n; uint8_t vals[8]; int nv; } iow[48]; static int iow_n;
static void iow_add(uint16_t pc, uint16_t port, uint8_t v)
{
    int k;
    for (k = 0; k < iow_n; k++) if (iow[k].pc == pc && port >= (uint16_t)(iow[k].lo - 0x100) && port <= (uint16_t)(iow[k].hi + 0x100)) break;
    if (k == iow_n) { if (iow_n >= 48) return; iow[iow_n].pc = pc; iow[iow_n].lo = iow[iow_n].hi = port; iow[iow_n].n = 0; iow[iow_n].nv = 0; iow_n++; }
    if (port < iow[k].lo) iow[k].lo = port;
    if (port > iow[k].hi) iow[k].hi = port;
    iow[k].n++;
    for (int i = 0; i < iow[k].nv; i++) if (iow[k].vals[i] == v) return;
    if (iow[k].nv < 8) iow[k].vals[iow[k].nv++] = v;
}
static void on_io(void *u, int w, uint16_t port, uint8_t v)
{
    if (w && iow_from >= 0 && (int)((Spc15 *)u)->frame_count >= iow_from && (int)((Spc15 *)u)->frame_count <= iow_to && (!getenv("IOWHI") || (port >> 8) == (unsigned)strtoul(getenv("IOWHI"), 0, 16))) iow_add(((Spc15 *)u)->cpu.pc, port, v);
    ring[ring_n++ & 63].w = w; ring[(ring_n - 1) & 63].port = port; ring[(ring_n - 1) & 63].v = v;
    if (io_count < io_limit) { printf("  io %s %04X %02X pc=%04X\n", w ? "W" : "R", port, v, ((Spc15 *)u)->cpu.pc); io_count++; }
}
static int mw_lo = -1, mw_hi, mw_count;
static int wrmap_from = -1, wrmap_now; static uint8_t wrmap[65536];     /* --wrmap 시작프레임: 그 프레임부터 쓰여진 주소 표시 → 끝에 '한 번도 안 쓴 영 구간' 출력 */
static void on_mem(void *u, uint16_t a, uint8_t v, uint16_t pc)
{
    (void)u;
    if (wrmap_from >= 0 && wrmap_now >= wrmap_from) wrmap[a] = 1;
    if (a >= mw_lo && a <= mw_hi && v != 0 && mw_count < 24) {                  /* 0 쓰기(RAM 지우기)는 건너뜀 */ printf("  memwrite %04X <- %02X  by pc=%04X\n", a, v, pc); mw_count++; }
}
static void dump_ring(void)
{
    printf("  last I/O before this point:\n");
    for (unsigned i = ring_n > 40 ? ring_n - 40 : 0; i < ring_n; i++) printf("    %s %04X %02X\n", ring[i & 63].w ? "W" : "R", ring[i & 63].port, ring[i & 63].v);
}

int main(int argc, char **argv)
{
    const char *dir = "machines/SPC-1500";
    const char *ppm = 0, *type_text = 0, *tapeout = 0, *tapein = 0; int want_hash = 0, type_frame = 1000;
    static uint8_t tapebuf[1 << 22]; uint32_t tapelen = 0;
    const char *diskin = 0, *diskb = 0; int fddtrace = 0;
    static uint8_t diskbuf[2][1 << 20]; static SpcFdd fdd;
    int frames = 300, watch = -1; unsigned dip = S15_DIP_COL80 | S15_DIP_KOREAN | S15_DIP_VRES400;
    for (int i = 1; i < argc; i++) {
        if (!strcmp(argv[i], "--dir") && i + 1 < argc) dir = argv[++i];
        else if (!strcmp(argv[i], "--frames") && i + 1 < argc) frames = atoi(argv[++i]);
        else if (!strcmp(argv[i], "--dip") && i + 1 < argc) dip = (unsigned)strtoul(argv[++i], 0, 16);
        else if (!strcmp(argv[i], "--io") && i + 1 < argc) io_limit = atoi(argv[++i]);
        else if (!strcmp(argv[i], "--iowin") && i + 1 < argc) { sscanf(argv[++i], "%d:%d", &iow_from, &iow_to); }
        else if (!strcmp(argv[i], "--watch") && i + 1 < argc) watch = (int)strtoul(argv[++i], 0, 16);
        else if (!strcmp(argv[i], "--tail")) tail = 1;
        else if (!strcmp(argv[i], "--ppm") && i + 1 < argc) ppm = argv[++i];
        else if (!strcmp(argv[i], "--hash")) want_hash = 1;
        else if (!strcmp(argv[i], "--tapeout") && i + 1 < argc) tapeout = argv[++i];     /* SAVE 로 녹음된 테이프를 .cas 로 저장 */
        else if (!strcmp(argv[i], "--tapein") && i + 1 < argc) tapein = argv[++i];       /* 테이프(.cas/.tap) 꽂기 */
        else if (!strcmp(argv[i], "--disk") && i + 1 < argc) diskin = argv[++i];         /* SD-1500A 드라이브 A 에 디스크 이미지(.dsk 원시 섹터) */
        else if (!strcmp(argv[i], "--diskb") && i + 1 < argc) diskb = argv[++i];         /* 드라이브 B 에 디스크 이미지 */
        else if (!strcmp(argv[i], "--fddtrace")) fddtrace = 1;        else if (!strcmp(argv[i], "--type") && i + 1 < argc) type_text = argv[++i];
        else if (!strcmp(argv[i], "--typeat") && i + 1 < argc) type_frame = atoi(argv[++i]);
        else if (!strcmp(argv[i], "--wrmap") && i + 1 < argc) { wrmap_from = atoi(argv[++i]); if (mw_lo < 0) { mw_lo = 0x10000; mw_hi = 0; } }
        else if (!strcmp(argv[i], "--wwatch") && i + 1 < argc) { unsigned a, b; int k = sscanf(argv[++i], "%x-%x", &a, &b); if (k >= 1) { mw_lo = (int)a; mw_hi = k == 2 ? (int)b : (int)a; } }
        else if (!strcmp(argv[i], "--ramdump") && i + 1 < argc) { unsigned a, l; if (sscanf(argv[++i], "%x:%u", &a, &l) == 2) { dump_addr = a; dump_len = (int)l; } }
        else if (!strcmp(argv[i], "--joy") && i + 1 < argc && njoy < 16) { unsigned m; int f, h = 20; if (sscanf(argv[++i], "%x@%d+%d", &m, &f, &h) >= 2) { joyp[njoy].mask = m; joyp[njoy].frame = f; joyp[njoy].hold = h; njoy++; } }
        else if (!strcmp(argv[i], "--press") && i + 1 < argc && npress < 16) { int r, b, f, h = 6; if (sscanf(argv[++i], "%d:%d@%d+%d", &r, &b, &f, &h) >= 3) { press[npress].row = r; press[npress].bit = b; press[npress].frame = f; press[npress].hold = h; npress++; } }   /* 행:비트@프레임[+누름 프레임, 기본 6] */
        else { fprintf(stderr, "usage: spc15run --dir machines/SPC-1500 [--frames N] [--dip HEX] [--io N]\n"); return 2; }
    }
    static Spc15 s;
    spc15_init(&s, (uint8_t)dip);
    size_t n = load(dir, "ipl.rom", buf, sizeof buf);
    if (!spc15_load_rom(&s, 0, buf, n)) { fprintf(stderr, "bad ipl.rom (%zu)\n", n); return 1; }
    n = load(dir, "basic.rom", buf, sizeof buf);
    if (!spc15_load_rom(&s, 1, buf, n)) { fprintf(stderr, "bad basic.rom (%zu)\n", n); return 1; }
    static uint8_t font[32768];
    const char *fn[4] = { "ss150fnt.bin", "ss151fnt.bin", "ss152fnt.bin", "ss153fnt.bin" };
    for (int i = 0; i < 4; i++) {
        if (load(dir, fn[i], font + 0x2000 * i, 0x2000) != 0x2000) { fprintf(stderr, "bad %s\n", fn[i]); return 1; }
    }
    spc15_load_rom(&s, 2, font, sizeof font);
    spc15_reset(&s);
    s.on_io = on_io; s.on_io_user = &s;
    if (diskin || diskb) {
        spcfdd_init(&fdd); fdd.us_off = 1; fdd.trace = fddtrace;
        const char *dn_[2] = { diskin, diskb };
        for (int d = 0; d < 2; d++) {
            if (!dn_[d]) continue;
            FILE *df = fopen(dn_[d], "rb");
            if (!df) { fprintf(stderr, "no disk %s\n", dn_[d]); return 1; }
            uint32_t dn = (uint32_t)fread(diskbuf[d], 1, sizeof diskbuf[d], df); fclose(df);
            size_t nl = strlen(dn_[d]);
            int d88 = nl > 4 && !strcmp(dn_[d] + nl - 4, ".d88");                         /* .d88 은 파일 그대로(섹터 크기 섞임 가능, 읽기 전용) */
            printf("disk %c insert: %d\n", 'A' + d, d88 ? spcfdd_insert_d88(&fdd, d, diskbuf[d], dn) : spcfdd_insert(&fdd, d, diskbuf[d], dn, 0));
        }
        s.fdd = &fdd;
    }
    if (tapein) {
        FILE *tf = fopen(tapein, "rb");
        if (!tf) { fprintf(stderr, "no tape %s\n", tapein); return 1; }
        tapelen = (uint32_t)fread(tapebuf, 1, sizeof tapebuf, tf); fclose(tf);
        spc15_tape_insert(&s, tapebuf, tapelen);
    } else if (tapeout) {                                /* 녹음용: 16바이트 머리만 있는 빈 테이프 */
        memcpy(tapebuf, "SPC-1000.CASfmt\0", 16); tapelen = 16;
    }
    if (mw_lo >= 0) s.on_mem_write = on_mem;

    if (watch >= 0) {                                    /* --watch ADDR: 그 주소에 처음 도달한 프레임들 (ADDR = FFFF 면 분기 기록만) */
        int hits = 0;
        for (int f = 0; f < frames; f++) {
            for (int k = 0; k < npress; k++) {
                if (f == press[k].frame) spc15_key(&s, press[k].row, press[k].bit, 1);
                if (f == press[k].frame + press[k].hold) spc15_key(&s, press[k].row, press[k].bit, 0);
            }
            for (int k = 0; k < njoy; k++) { if (f == joyp[k].frame) s.joy |= (uint8_t)joyp[k].mask; if (f == joyp[k].frame + joyp[k].hold) s.joy &= (uint8_t)~joyp[k].mask; }
            wrmap_now = f;
            uint64_t target = s.frame_count + 1;
            while (s.frame_count < target) {
                { static uint16_t prev; int d = (int)s.cpu.pc - (int)prev; if (d < 0 || d > 4) { br[br_n & 31][0] = prev; br[br_n & 31][1] = s.cpu.pc; br_n++; } prev = s.cpu.pc; }
                { static uint16_t pcs[8192]; static unsigned pn; static int hitc;      /* WATCHPCS=n: n 번째 도달 때, 직전 8192 개 명령 중 PCS_AT 주소(기본 0) 로 마지막에 들어간 곳 앞뒤의 PC 를 출력 */
                  if (s.cpu.pc == (uint16_t)watch && getenv("WATCHPCS")) { if (++hitc == atoi(getenv("WATCHPCS"))) {
                      unsigned at = getenv("PCS_AT") ? (unsigned)strtoul(getenv("PCS_AT"), 0, 16) : 0x10000; int found = -1;
                      for (int i = 8191; i >= 1; i--) if (pcs[(pn + i) & 8191] == at && pcs[(pn + i - 1) & 8191] != at) { found = i; break; }
                      int from = found >= 0 ? found - 40 : 8192 - 64; if (from < 0) from = 0;
                      printf("  PCs around %04X (idx %d):", at, found); for (int i = from; i < from + 90 && i < 8192; i++) printf(" %04X", pcs[(pn + i) & 8191]); printf("\n"); } }
                  pcs[pn++ & 8191] = s.cpu.pc; }
                if (s.cpu.pc == (uint16_t)watch) { if (hits == (getenv("WATCHHIST") ? atoi(getenv("WATCHHIST")) : 1)) { printf("  last control transfers (from -> to):"); for (unsigned i = br_n > 32 ? br_n - 32 : 0; i < br_n; i++) printf(" %04X>%04X", br[i & 31][0], br[i & 31][1]); printf("\n"); } if (hits >= (getenv("WATCHSKIP") ? atoi(getenv("WATCHSKIP")) : 0) && hits < (getenv("WATCHSKIP") ? atoi(getenv("WATCHSKIP")) : 0) + (getenv("WATCHN") ? atoi(getenv("WATCHN")) : 12)) printf("  watch %04X hit #%d at frame %d sp=%04X AF=%04X BC=%04X DE=%04X HL=%04X ret=%02X%02X ram_sel=%d cpu-sees@pc=%02X %02X %02X %02X\n", watch, hits + 1, f, s.cpu.sp.w, s.cpu.af.w, s.cpu.bc.w, s.cpu.de.w, s.cpu.hl.w, s.ram[(s.cpu.sp.w + 1) & 0xFFFF], s.ram[s.cpu.sp.w], s.ram_sel, s.cpu.mem_read(s.cpu.ctx, (uint16_t)watch), s.cpu.mem_read(s.cpu.ctx, (uint16_t)(watch + 1)), s.cpu.mem_read(s.cpu.ctx, (uint16_t)(watch + 2)), s.cpu.mem_read(s.cpu.ctx, (uint16_t)(watch + 3))); if (hits == 1) dump_ring(); hits++; }
                spc15_step(&s);
                if (getenv("WATCHRAM")) { static int pr = 1, n; if (s.ram_sel != pr && f >= atoi(getenv("WATCHRAM")) && n < 8) { printf("  ram_sel %d->%d at frame %d, pc now %04X sp=%04X BC=%04X DE=%04X HL=%04X AF=%04X\n", pr, s.ram_sel, f, s.cpu.pc, s.cpu.sp.w, s.cpu.bc.w, s.cpu.de.w, s.cpu.hl.w, s.cpu.af.w); if (n == 0) { printf("  last control transfers:"); for (unsigned i = br_n > 32 ? br_n - 32 : 0; i < br_n; i++) printf(" %04X>%04X", br[i & 31][0], br[i & 31][1]); printf("\n"); } n++; } pr = s.ram_sel; }
                if (getenv("WATCHIFF")) { static int pi, n; if (s.cpu.iff1 && !pi && f >= (getenv("WATCHIFF_FROM") ? atoi(getenv("WATCHIFF_FROM")) : 0) && n < atoi(getenv("WATCHIFF"))) { printf("  iff1 0->1 at frame %d, pc now %04X, previous instruction near %04X\n", f, s.cpu.pc, (unsigned)(s.cpu.pc - 1) & 0xFFFF); n++; } pi = s.cpu.iff1; }
            }
        }
        printf("watch %04X total hits: %d\n", watch, hits);
    } else {
        /* --type "글자들" @프레임: 그 프레임부터 글자를 하나씩(6프레임 누르고 6프레임 쉼). \n = Return. 끝난 뒤에도 frames 까지 계속 돌림 */
        int tpos = 0, tphase = 0, tlen = type_text ? (int)strlen(type_text) : 0, next_t = type_frame;
        S15Key cur; int down = 0;
        for (int f = 0; f < frames; f++) {
            for (int k = 0; k < npress; k++) {            /* --press 행:비트@프레임 : 그 프레임부터 6프레임 누름 */
                if (f == press[k].frame) spc15_key(&s, press[k].row, press[k].bit, 1);
                if (f == press[k].frame + press[k].hold) spc15_key(&s, press[k].row, press[k].bit, 0);
            }
            for (int k = 0; k < njoy; k++) { if (f == joyp[k].frame) s.joy |= (uint8_t)joyp[k].mask; if (f == joyp[k].frame + joyp[k].hold) s.joy &= (uint8_t)~joyp[k].mask; }
            if (type_text && f >= next_t) {
                if (!down && tpos < tlen) {
                    if (spc15_ascii_key((unsigned char)type_text[tpos], &cur)) {
                        if (cur.shift) spc15_key(&s, S15_SHIFT_ROW, S15_SHIFT_BIT, 1);
                        spc15_key(&s, cur.row, cur.bit, 1); down = 1; next_t = f + 6;
                    } else { tpos++; next_t = f; }
                } else if (down) {
                    spc15_key(&s, cur.row, cur.bit, 0);
                    if (cur.shift) spc15_key(&s, S15_SHIFT_ROW, S15_SHIFT_BIT, 0);
                    down = 0; tpos++; next_t = f + 6; (void)tphase;
                }
            }
            spc15_run_frame(&s);
            if (tapeout) { uint8_t tmp[256]; int k; while ((k = spc15_tape_take_rec(&s, tmp, (int)sizeof tmp)) > 0 && tapelen + (uint32_t)k <= sizeof tapebuf) { memcpy(tapebuf + tapelen, tmp, (size_t)k); tapelen += (uint32_t)k; } }
        }
        if (tapeout) {
            uint8_t tmp[256]; int k; s.motor = 0;
            while ((k = spc15_tape_take_rec(&s, tmp, (int)sizeof tmp)) > 0 && tapelen + (uint32_t)k <= sizeof tapebuf) { memcpy(tapebuf + tapelen, tmp, (size_t)k); tapelen += (uint32_t)k; }
            FILE *tf = fopen(tapeout, "wb"); if (tf) { fwrite(tapebuf, 1, tapelen, tf); fclose(tf); }
            printf("tape out: %u bytes -> %s\n", tapelen, tapeout);
        }
    }

    if (ppm || want_hash) {                              /* --ppm 파일: 640x400 화면 / --hash: 화면 FNV-1a 해시 */
        static uint32_t fb[S15_FB_W * S15_FB_H];
        spc15_render(&s, fb);
        if (want_hash) { uint32_t h = 2166136261u; for (int i = 0; i < S15_FB_W * S15_FB_H; i++) for (int k = 0; k < 4; k++) h = (h ^ ((fb[i] >> (8 * k)) & 0xFF)) * 16777619u; printf("fbhash=%08X\n", h); }
        if (ppm) {
        FILE *pf = fopen(ppm, "wb");
        if (pf) {
            fprintf(pf, "P6\n%d %d\n255\n", S15_FB_W, S15_FB_H);
            for (int i = 0; i < S15_FB_W * S15_FB_H; i++) { uint8_t px[3] = { (uint8_t)(fb[i] >> 16), (uint8_t)(fb[i] >> 8), (uint8_t)fb[i] }; fwrite(px, 1, 3, pf); }
            fclose(pf);
            printf("wrote %s\n", ppm);
        }
        }
    }
    printf("frame=%llu pc=%04X sp=%04X ram_sel=%d psgB=%02X im=%d iff1=%d halted=%d\n", (unsigned long long)s.frame_count, s.cpu.pc, s.cpu.sp.w,
           s.ram_sel, s.psg_reg[15], s.cpu.im, s.cpu.iff1, s.cpu.halted);
    if (tapein) printf("tape: bit %llu of %u (motor=%d)\n", (unsigned long long)s.tape_bit, tapelen, s.motor);
    printf("CRTC:"); for (int i = 0; i < 18; i++) printf(" R%d=%02X", i, s.crtc[i]);
    printf("\npal=%02X %02X %02X prio=%02X ppiC=%02X\n", s.pal[0], s.pal[1], s.pal[2], s.prio, s.ppi_c);
    printf("kbd reads:"); for (int i = 0; i < 10; i++) printf(" %u", s.kbd_reads[i]); printf("\n");
    if (tail) {
        dump_ring();
        if (br_n) { printf("  last control transfers:"); for (unsigned i = br_n > 24 ? br_n - 24 : 0; i < br_n; i++) printf(" %04X>%04X", br[i & 31][0], br[i & 31][1]); printf("\n"); }
    }
    if (wrmap_from >= 0 && getenv("WRMAPQ")) {           /* WRMAPQ=시작-끝(16진수): 그 구간에서 쓰인 주소 개수·첫 주소 */
        unsigned q0 = 0, q1 = 0; sscanf(getenv("WRMAPQ"), "%x-%x", &q0, &q1); int n = 0; int first = -1;
        for (unsigned a = q0; a <= q1 && a < 0x10000; a++) if (wrmap[a]) { n++; if (first < 0) first = (int)a; }
        printf("wrmapq %04X-%04X written %d first %04X\n", q0, q1, n, first < 0 ? 0 : first);
    }
    if (wrmap_from >= 0) {                               /* --wrmap 결과: 쓰이지 않았고 지금도 0 인 112 바이트 이상 구간 */
        int a = 0;
        while (a < 0x10000) {
            if (!wrmap[a] && s.ram[a] == 0) { int b = a; while (b < 0x10000 && !wrmap[b] && s.ram[b] == 0) b++; if (b - a >= 112) printf("wrmap free %04X..%04X (%d)\n", a, b - 1, b - a); a = b; } else a++;
        }
    }
    for (int k = 0; k < iow_n; k++) {                    /* --iowin 결과: pc 별 포트 쓰기 요약 */
        printf("iow pc=%04X ports %04X..%04X n=%u vals:", iow[k].pc, iow[k].lo, iow[k].hi, iow[k].n);
        for (int i = 0; i < iow[k].nv; i++) printf(" %02X", iow[k].vals[i]);
        printf("\n");
    }
    if (dump_len) {                                      /* --ramdump 주소:길이 (RAM 16진수) */
        printf("RAM %04X:", dump_addr);
        for (int i = 0; i < dump_len; i++) printf(" %02X", s.ram[(dump_addr + i) & 0xFFFF]);
        printf("\n");
    }

    int cols = s.crtc[1] ? s.crtc[1] : 80, rows = s.crtc[6] ? s.crtc[6] : 25;
    int start = ((s.crtc[12] << 8) | s.crtc[13]) & 0x7FF;
    if (getenv("GRPDUMP")) {                               /* 환경변수 GRPDUMP=1: 그래픽 3면(청 적 녹)에서 0 이 아닌 바이트를 줄 묶음(오프셋>>11)별로 개수·오프셋 범위 */
        const char *pn[3] = {"B", "R", "G"};
        for (int p = 0; p < 3; p++) {
            for (int g = 0; g < 8; g++) {
                int n = 0, lo = 0x4000, hi = -1;
                for (int o = g * 0x800; o < (g + 1) * 0x800; o++) if (s.vram[0x2000 + p * 0x4000 + o]) { n++; if (o < lo) lo = o; if (o > hi) hi = o; }
                if (n) printf("grp %s line%d: %d nonzero, offsets %04X..%04X\n", pn[p], g, n, lo, hi);
            }
        }
    }
    if (getenv("VRAMDUMP")) {                              /* 환경변수 VRAMDUMP=1: 글자 칸의 (코드/속성) 16진 덤프 — 비어 있지 않은 칸만 */
        printf("vram (code/attr) start %04X cols %d:\n", start, cols);
        for (int r = 0; r < rows && r < 50; r++) {
            int any = 0;
            for (int c = 0; c < cols; c++) { int p = (start + r * cols + c) & 0x7FF; if (s.vram[0x1000 + p] || s.vram[p]) any = 1; }
            if (!any) continue;
            printf("%2d:", r);
            for (int c = 0; c < cols && c < 48; c++) { int p = (start + r * cols + c) & 0x7FF; printf(" %02X/%02X", s.vram[0x1000 + p], s.vram[p]); }
            printf("\n");
        }
    }
    printf("fdc: ctl=%02X last_access_age=%llu T (busy for the frontend = ctl&3 and age < 1000000)\n", s.fdc_ctl, s.fdc_last ? (unsigned long long)(s.cpu.cycles - (s.fdc_last - 1)) : 0ULL);
    printf("text screen %d x %d (start %04X):\n", cols, rows, start);
    for (int r = 0; r < rows && r < 50; r++) {
        char line[260]; int k = 0;
        for (int c = 0; c < cols && k < 250; c++) {
            uint8_t ch = s.vram[0x1000 + ((start + r * cols + c) & 0x7FF)];
            line[k++] = (ch >= 0x20 && ch < 0x7F) ? (char)ch : (ch == 0 ? ' ' : '.');
        }
        line[k] = 0;
        while (k > 0 && line[k - 1] == ' ') line[--k] = 0;
        printf("|%s\n", line);
    }
    return 0;
}
