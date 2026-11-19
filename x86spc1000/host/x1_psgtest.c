/* 만든이: KimTaeWoo */
/* x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/*
 * x1_psgtest.c - X1 소리(AY-3-8910, 포트 1C00 번호·1B00 값) 시험: Z80 프로그램이 A 채널에 주기 124(2 MHz / 16 / 124 = 1008 Hz)를 켜 놓고,
 * 프런트엔드와 같이 프레임(66,667 T-state)마다 샘플을 모아 48 kHz 로 약 1008 Hz 가 나오는지, 음량 0 이면 조용한지 본다.
 */
#include "../src/x1.h"
#include <stdio.h>
#include <string.h>
#include <stdlib.h>

static int run(const uint8_t *regs, int nregs, int *peak)
{
    static X1 x;
    static uint8_t ipl[0x1000];
    uint8_t prog[256]; int n = 0;
    for (int i = 0; i < nregs; i++) {            /* LD BC,1C00; LD A,i; OUT (C),A; LD BC,1B00; LD A,v; OUT (C),A */
        uint8_t b[] = { 0x01, 0x00, 0x1C, 0x3E, (uint8_t)i, 0xED, 0x79, 0x01, 0x00, 0x1B, 0x3E, regs[i], 0xED, 0x79 };
        memcpy(prog + n, b, sizeof b); n += sizeof b;
    }
    prog[n++] = 0x18; prog[n++] = 0xFE;
    memset(ipl, 0xFF, sizeof ipl); memcpy(ipl, prog, (size_t)n);
    x1_init(&x, X1_MODEL_X1);
    x1_load_rom(&x, 0, ipl, sizeof ipl);
    x1_reset(&x);
    int crossings = 0, total = 0, last = 0; *peak = 0;
    for (int f = 0; f < 60; f++) {
        x.psg.buf_n = 0;
        x1_run_cycles(&x, X1_FRAME_CYCLES);
        psg_sync(&x.psg, x.cpu.cycles);
        if (f < 5) continue;                      /* 앞 몇 프레임은 설정 중 */
        for (int i = 0; i < x.psg.buf_n; i++) {
            int v = x.psg.buf[i];
            if (abs(v) > *peak) *peak = abs(v);
            int s = v > 2000 ? 1 : -1;
            if (last && s != last) crossings++;
            if (s) last = s;
        }
        total += x.psg.buf_n;
    }
    return total ? (int)((long long)crossings * 48000 / 2 / total) : 0;   /* 교차 / 2 = 주기 수 → Hz */
}

int main(void)
{
    int bad = 0, peak;
    const uint8_t on[] = { 124, 0, 0, 0, 0, 0, 0, 0x3E, 15 };      /* A 채널 음 켬 (믹서 bit0 = 0), 음량 15 */
    int hz = run(on, 9, &peak);
    printf("A 채널 주기 124: %d Hz (기대 1008), 최대 진폭 %d\n", hz, peak);
    if (hz < 990 || hz > 1030) { puts("FAIL: 주파수"); bad = 1; }
    if (peak < 500) { puts("FAIL: 소리가 너무 작음"); bad = 1; }
    const uint8_t off[] = { 124, 0, 0, 0, 0, 0, 0, 0x3E, 0 };      /* 음량 0 */
    run(off, 9, &peak);
    printf("음량 0: 최대 진폭 %d\n", peak);
    if (peak > 50) { puts("FAIL: 음량 0 인데 소리 남"); bad = 1; }
    const uint8_t hi[] = { 31, 0, 0, 0, 0, 0, 0, 0x3E, 15 };       /* 주기 31 → 4032 Hz */
    hz = run(hi, 9, &peak);
    printf("A 채널 주기 31: %d Hz (기대 4032)\n", hz);
    if (hz < 3950 || hz > 4120) { puts("FAIL: 높은 음 주파수"); bad = 1; }
    if (!bad) puts("PASS: X1 PSG 소리");
    return bad;
}
