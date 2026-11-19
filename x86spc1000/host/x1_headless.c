/* 만든이: KimTaeWoo */
/* x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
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

static int io_limit, io_count, fdc_only, io_hlo = -1, io_hhi = -1;
static void on_io(void *u, int w, uint16_t port, uint8_t v)
{
    X1 *x = (X1 *)u;
    if (fdc_only && (port & 0xFFF8) != 0x0FF8) return;
    if (getenv("X1NZ") && w && v == 0) return;                  /* X1NZ=1: 0 쓰기는 건너뜀 */
    if (io_hlo >= 0 && ((int)(port >> 8) < io_hlo || (int)(port >> 8) > io_hhi)) return;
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
    const char *ipl = 0, *ank8 = 0, *da = 0, *db = 0, *ppm = 0, *tape = 0;
    int frames = 300, turbo = 0, tapeinv = 0; unsigned dump_a = 0, dump_n = 0;
    struct { int code, frame, hold; } keys[32]; int nkeys = 0;
    for (int i = 1; i < argc; i++) {
        if (!strcmp(argv[i], "--ipl") && i + 1 < argc) ipl = argv[++i];
        else if (!strcmp(argv[i], "--ank8") && i + 1 < argc) ank8 = argv[++i];
        else if (!strcmp(argv[i], "--disk") && i + 1 < argc) da = argv[++i];
        else if (!strcmp(argv[i], "--diskb") && i + 1 < argc) db = argv[++i];
        else if (!strcmp(argv[i], "--frames") && i + 1 < argc) frames = atoi(argv[++i]);
        else if (!strcmp(argv[i], "--io") && i + 1 < argc) io_limit = atoi(argv[++i]);
        else if (!strcmp(argv[i], "--fdc")) fdc_only = 1;
        else if (!strcmp(argv[i], "--iohi") && i + 1 < argc) { if (sscanf(argv[++i], "%x-%x", &io_hlo, &io_hhi) < 2) io_hhi = io_hlo; }
        else if (!strcmp(argv[i], "--turbo")) turbo = 1;
        else if (!strcmp(argv[i], "--tape") && i + 1 < argc) tape = argv[++i];
        else if (!strcmp(argv[i], "--tapeinv")) tapeinv = 1;
        else if (!strcmp(argv[i], "--dump") && i + 1 < argc) sscanf(argv[++i], "%x:%x", &dump_a, &dump_n);
        else if (!strcmp(argv[i], "--ppm") && i + 1 < argc) ppm = argv[++i];
        else if (!strcmp(argv[i], "--key") && i + 1 < argc && nkeys < 32) {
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
    if (da) { b = slurp(da, &n); if (!b) return 1; x1_disk_insert(&x, 0, b, (uint32_t)n, 0); }
    if (db) { b = slurp(db, &n); if (!b) return 1; x1_disk_insert(&x, 1, b, (uint32_t)n, 0); }
    if (tape) { b = slurp(tape, &n); if (b && tapeinv) for (size_t k = 0x28; k < n; k++) b[k] = (uint8_t)~b[k];   /* 파형 극성 반전 (시험용) */
        if (b && !getenv("X1NOREGEN")) n = x1_tape_regen(b, (uint32_t)n);
       if (b && getenv("X1DUMPTAPE")) { FILE *df = fopen(getenv("X1DUMPTAPE"), "wb"); if (df) { fwrite(b, 1, n, df); fclose(df); } }   /* 정규화된 테이프 저장 (시험용) */
       if (!b || !x1_tape_insert(&x, b, (uint32_t)n)) { fprintf(stderr, "tape 형식 오류\n"); return 1; } }
    x.on_io = on_io; x.on_io_user = &x;
    x1_reset(&x);
    for (int f = 0; f < frames; f++) {
        for (int k = 0; k < nkeys; k++) {
            if (f == keys[k].frame) x1_key(&x, keys[k].code, 1);
            if (f == keys[k].frame + keys[k].hold) x1_key(&x, keys[k].code, 0);
        }
        x1_run_frame(&x);
    }
    printf("frames=%d pc=%04X sp=%04X ram_bank=%02X iff1=%d im=%d key_vec=%02X ctc_vec=%02X pend=%02X\n", frames, x.cpu.pc, x.cpu.sp.w, x.ram_bank, x.cpu.iff1, x.cpu.im, x.key_vec, x.ctc_vec, x.irq_pend);
    printf("timing: hres320=%d io_sys=%02X cpl=%.2f frame_len=%u scrn=%02X\n", x.hres320 != 0, x.io_sys, x.cpl256 / 256.0, x.frame_len, x.scrn);
    printf("crtc:"); for (int i = 0; i < 16; i++) printf(" %02X", x.crtc[i]); printf("\n");
    printf("pal B/R/G=%02X/%02X/%02X pri=%02X fdc: cmd=%02X trk=%02X sec=%02X stat=%02X cyl0=%d\n", x.pal[0], x.pal[1], x.pal[2], x.pri, x.fdc_cmd, x.fdc_trk, x.fdc_sec, x.fdc_stat, x.fdc_cyl[0]);
    dump_text(&x);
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
