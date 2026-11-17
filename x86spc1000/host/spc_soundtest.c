/* 만든이: KimTaeWoo */
/* 도와준이: Lee.J.H */
/* x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/*
 * spc_soundtest.c - 소리(AY-3-8910) 시험 (docs/03 X4)
 *   BASIC 에서 SOUND 명령으로 음을 내고, 프레임마다 만들어진 48 kHz 샘플에서 주파수를 잰다.
 *   기대: R0=254, R1=0 → 클럭 2 MHz / (16 x 254) = 492.1 Hz
 * 사용법: spcsound --rom spcall.rom [--wav out.wav]
 */
#include "../src/spc.h"
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static uint8_t rombuf[65536];
static size_t rom_n;

typedef struct { int line, bit; } KeyPos;
static int key_of(char c, KeyPos *k)
{
    static const struct { char ch; int line, bit; } tab[] = {
        {'1',1,7},{'2',2,7},{'3',3,7},{'4',4,7},{'5',5,7},{'6',6,7},{'7',7,7},{'8',8,7},{'9',9,7},{'0',9,3},
        {'Q',1,6},{'W',2,6},{'E',3,6},{'R',4,6},{'T',5,6},{'Y',6,6},{'U',7,6},{'I',8,6},{'O',9,6},{'P',7,3},
        {'A',1,5},{'S',2,5},{'D',3,5},{'F',4,5},{'G',5,5},{'H',6,5},{'J',7,5},{'K',8,5},{'L',9,5},
        {'Z',2,2},{'X',6,3},{'C',1,4},{'V',2,4},{'B',3,4},{'N',4,4},{'M',5,4},
        {' ',1,2},{'\n',1,3},{',',6,4},
    };
    if (c >= 'a' && c <= 'z') c = (char)(c - 32);
    for (size_t i = 0; i < sizeof tab / sizeof tab[0]; i++)
        if (tab[i].ch == c) { k->line = tab[i].line; k->bit = tab[i].bit; return 1; }
    return 0;
}

#define MAXS (48000 * 40)           /* 40초 분량 (입력에만 20초 가까이 걸림) */
static int16_t pcm[MAXS];
static int npcm;

/* 한 프레임 돌리고 그 프레임의 소리 샘플을 pcm 에 이어 붙임 */
static void frame(Spc *s)
{
    s->psg.buf_n = 0;
    spcm_run_frame(s);
    psg_sync(&s->psg, s->cpu.cycles);
    for (int i = 0; i < s->psg.buf_n && npcm < MAXS; i++) pcm[npcm++] = s->psg.buf[i];
}
static void frames(Spc *s, int n) { while (n-- > 0) frame(s); }

static void type_str(Spc *s, const char *str)
{
    for (; *str; str++) {
        KeyPos k;
        if (!key_of(*str, &k)) continue;
        spcm_key(s, k.line, k.bit, 1);
        frames(s, 6);
        spcm_key(s, k.line, k.bit, 0);
        frames(s, 6);
    }
}

static void write_wav(const char *path, const int16_t *d, int n)
{
    FILE *f = fopen(path, "wb");
    if (!f) return;
    uint32_t bytes = (uint32_t)n * 2, rate = 48000, br = rate * 2;
    uint16_t fmt = 1, ch = 1, align = 2, bits = 16;
    uint32_t sixteen = 16, riff = 36 + bytes;
    fwrite("RIFF", 1, 4, f); fwrite(&riff, 4, 1, f); fwrite("WAVEfmt ", 1, 8, f); fwrite(&sixteen, 4, 1, f);
    fwrite(&fmt, 2, 1, f); fwrite(&ch, 2, 1, f); fwrite(&rate, 4, 1, f); fwrite(&br, 4, 1, f);
    fwrite(&align, 2, 1, f); fwrite(&bits, 2, 1, f); fwrite("data", 1, 4, f); fwrite(&bytes, 4, 1, f);
    fwrite(d, 2, (size_t)n, f);
    fclose(f);
}

/* 부호 있는 샘플의 상승 영점 통과 수로 주파수 추정 */
static double measure_hz(const int16_t *d, int n, int *peak)
{
    int crossings = 0, first = -1, last = -1, pk = 0;
    double mean = 0;                                    /* PSG 출력은 0 이상(직류 성분 있음)이라 평균을 빼고 센다 */
    for (int i = 0; i < n; i++) mean += d[i];
    if (n) mean /= n;
    for (int i = 1; i < n; i++) {
        int a = abs(d[i]); if (a > pk) pk = a;
        if (d[i - 1] < mean && d[i] >= mean) { crossings++; if (first < 0) first = i; last = i; }
    }
    *peak = pk;
    if (crossings < 3) return 0;
    return (crossings - 1) * 48000.0 / (last - first);
}

int main(int argc, char **argv)
{
    const char *rom = 0, *wav = 0;
    for (int i = 1; i < argc; i++) {
        if (!strcmp(argv[i], "--rom") && i + 1 < argc) rom = argv[++i];
        else if (!strcmp(argv[i], "--wav") && i + 1 < argc) wav = argv[++i];
        else { fprintf(stderr, "usage: spcsound --rom spcall.rom [--wav out.wav]\n"); return 2; }
    }
    if (!rom) { fprintf(stderr, "--rom required\n"); return 2; }
    FILE *f = fopen(rom, "rb");
    if (!f) { fprintf(stderr, "cannot open %s\n", rom); return 1; }
    rom_n = fread(rombuf, 1, sizeof rombuf, f);
    fclose(f);

    static Spc s;
    spcm_init(&s, SPC_MODEL_1000);
    spcm_load_rom(&s, rombuf, rom_n);
    spcm_reset(&s);
    spcm_key(&s, 3, 4, 1); frames(&s, 60); spcm_key(&s, 3, 4, 0); frames(&s, 60);   /* 'B' = BASIC */

    int ok = 1;
    {   /* 0) 배관 확인: I/O 포트로 PSG 레지스터를 직접 씀 (0x4000 = 주소, 0x4001 = 데이터) */
        static const uint8_t regs[][2] = { {7, 62}, {8, 15}, {1, 0}, {0, 254} };
        for (size_t i = 0; i < sizeof regs / sizeof regs[0]; i++) {
            s.cpu.io_write(s.cpu.ctx, 0x4000, regs[i][0]);
            s.cpu.io_write(s.cpu.ctx, 0x4001, regs[i][1]);
        }
        frames(&s, 10);
        int st = npcm, pk = 0;
        frames(&s, 60);
        double h = measure_hz(pcm + st, npcm - st, &pk);
        printf("[direct] regs R0=254 -> %.1f Hz, peak=%d\n", h, pk);
        if (h < 480 || h > 505 || pk < 500) { printf("FAIL: direct PSG path\n"); ok = 0; }
        s.cpu.io_write(s.cpu.ctx, 0x4000, 8); s.cpu.io_write(s.cpu.ctx, 0x4001, 0);     /* 음량 0 */
        frames(&s, 20);
    }
    /* 1) 무음 확인 */
    int n0 = npcm; (void)n0;
    int peak0 = 0;
    measure_hz(pcm + (npcm > 4000 ? npcm - 4000 : 0), npcm > 4000 ? 4000 : npcm, &peak0);
    printf("[silence] peak=%d\n", peak0);
    if (peak0 != 0) { printf("FAIL: not silent before SOUND\n"); ok = 0; }

    /* 2) 톤 A: R7=62(톤 A만), R8=15, 주기 254 → 492.1 Hz */
    type_str(&s, "SOUND 7,62\n");
    type_str(&s, "SOUND 8,15\n");
    type_str(&s, "SOUND 1,0\n");
    type_str(&s, "SOUND 0,254\n");
    frames(&s, 30);
    {   /* 화면 확인 (오류 메시지가 있는지) */
        int page = ((s.gmode >> 4) & 3) * 0x200;
        for (int r = 3; r < 12; r++) {
            char line[33];
            for (int c = 0; c < 32; c++) { uint8_t ch = s.vram[(page + r * 32 + c) & 0x1FFF]; line[c] = (ch >= 0x20 && ch < 0x7F) ? (char)ch : '.'; }
            line[32] = 0;
            printf("|%s|\n", line);
        }
        printf("PSG regs R0..R13:");
        for (int i = 0; i < 14; i++) printf(" %02X", s.psg.reg[i]);
        printf("\n");
    }
    int start = npcm;
    frames(&s, 60);                                     /* 1초 */
    int peak = 0;
    double hz = measure_hz(pcm + start, npcm - start, &peak);
    printf("[tone] R0=254 R1=0 -> measured %.1f Hz (expected 492.1), peak=%d\n", hz, peak);
    if (hz < 480 || hz > 505) { printf("FAIL: frequency\n"); ok = 0; }
    if (peak < 500) { printf("FAIL: too quiet\n"); ok = 0; }

    /* 3) 주기 127 → 약 984 Hz (한 옥타브 위) */
    type_str(&s, "SOUND 0,127\n");
    frames(&s, 30);
    start = npcm;
    frames(&s, 60);
    double hz2 = measure_hz(pcm + start, npcm - start, &peak);
    printf("[tone] R0=127 -> measured %.1f Hz (expected 984.3)\n", hz2);
    if (hz2 < 960 || hz2 > 1010) { printf("FAIL: octave\n"); ok = 0; }

    if (wav) { write_wav(wav, pcm, npcm); printf("wrote %s (%d samples)\n", wav, npcm); }
    printf(ok ? "PASS\n" : "FAIL\n");
    return ok ? 0 : 1;
}
