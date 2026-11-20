/* 만든이: KimTaeWoo */
/* x86spc - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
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

/* 같은 틀로 1초(60프레임) 동안 샘플을 모두 모음 (엔벨로프·노이즈 시험용: 앞부분도 필요해서 앞 프레임을 버리지 않음) */
static int capture(const uint8_t *regs, int nregs, int16_t *out, int max)
{
    static X1 x;
    static uint8_t ipl[0x1000];
    uint8_t prog[512]; int n = 0;
    for (int i = 0; i < nregs; i++) {
        uint8_t b[] = { 0x01, 0x00, 0x1C, 0x3E, (uint8_t)i, 0xED, 0x79, 0x01, 0x00, 0x1B, 0x3E, regs[i], 0xED, 0x79 };
        memcpy(prog + n, b, sizeof b); n += sizeof b;
    }
    prog[n++] = 0x18; prog[n++] = 0xFE;
    memset(ipl, 0xFF, sizeof ipl); memcpy(ipl, prog, (size_t)n);
    x1_init(&x, X1_MODEL_X1);
    x1_load_rom(&x, 0, ipl, sizeof ipl);
    x1_reset(&x);
    int total = 0;
    for (int f = 0; f < 60; f++) {
        x.psg.buf_n = 0;
        x1_run_cycles(&x, X1_FRAME_CYCLES);
        psg_sync(&x.psg, x.cpu.cycles);
        for (int i = 0; i < x.psg.buf_n && total < max; i++) out[total++] = x.psg.buf[i];
    }
    return total;
}

static int envtest(void)
{
    static int16_t sm[60 * 1000];
    int bad = 0;
    /* 믹서 0xFF(음·잡음 모두 끔)면 출력 = 음량 그대로(직류) — 엔벨로프 모양이 그대로 보임. 음량 레지스터 0x10 = 엔벨로프 사용 */
    uint8_t r[14] = { 0, 0, 0, 0, 0, 0, 0, 0xFF, 0x10, 0, 0, 0x2C, 0x01, 0 };   /* 엔벨로프 주기 0x012C = 300 → 램프 하나 약 38 ms */
    r[13] = 0x00;                                                         /* \___ : 한 번 내려가고 0 유지 */
    int n = capture(r, 14, sm, 60 * 1000), i, dec = 1;
    for (i = 40; i < n; i++) if (sm[i] > sm[i - 1] + 1) dec = 0;
    printf("엔벨로프 \___: 처음 %d, 끝 %d, 내려가기만 함 %d\n", sm[40], sm[n - 1], dec);
    if (sm[40] < 5000 || sm[n - 1] != 0 || !dec) { puts("FAIL: 엔벨로프 0x00(내려가고 0 유지)"); bad = 1; }
    r[13] = 0x0D;                                                         /* /‾‾‾ : 올라가고 최대 유지 */
    n = capture(r, 14, sm, 60 * 1000);
    int inc = 1;
    for (i = 40; i < n; i++) if (sm[i] + 1 < sm[i - 1]) inc = 0;
    printf("엔벨로프 /‾‾‾: 처음 %d, 끝 %d, 올라가기만 함 %d\n", sm[40], sm[n - 1], inc);
    if (sm[40] > 2000 || sm[n - 1] < 6900 || !inc) { puts("FAIL: 엔벨로프 0x0D(올라가고 최대 유지)"); bad = 1; }
    r[13] = 0x0E;                                                         /* /\/\ : 삼각파 반복 */
    n = capture(r, 14, sm, 60 * 1000);
    int turns = 0, dir = 0, mn = 99999, mx = 0;
    for (i = 40; i < n; i++) {
        if (sm[i] < mn) mn = sm[i];
        if (sm[i] > mx) mx = sm[i];
        int d = sm[i] > sm[i - 1] + 1 ? 1 : sm[i] + 1 < sm[i - 1] ? -1 : 0;
        if (d && dir && d != dir) turns++;
        if (d) dir = d;
    }
    printf("엔벨로프 삼각파: 방향 바뀜 %d회, 최소 %d, 최대 %d\n", turns, mn, mx);
    if (turns < 20 || mn > 500 || mx < 6500) { puts("FAIL: 엔벨로프 0x0E(삼각파 반복)"); bad = 1; }
    return bad;
}

static int noisetest(void)
{
    static int16_t sm[60 * 1000];
    /* 잡음만 A 채널(믹서 bit3 = 0, 음 꺼짐), 음량 15, 잡음 주기 31 → LFSR 이동 4032 회/초 */
    uint8_t r[9] = { 0, 0, 0, 0, 0, 0, 31, 0x37, 15 };
    int n = capture(r, 9, sm, 60 * 1000), i, hi = 0, cnt = 0, tr = 0, last = -1;
    for (i = 400; i < n; i++) {
        int s = sm[i] > 3500;
        hi += s; cnt++;
        if (last >= 0 && s != last) tr++;
        last = s;
    }
    int hz = (int)((long long)tr * 48000 / cnt);                           /* 초당 바뀜 */
    printf("잡음 주기 31: 높음 %d%%, 초당 바뀜 %d (기대 약 2016 = 이동 4032/2)\n", hi * 100 / cnt, hz);
    if (hi * 100 / cnt < 40 || hi * 100 / cnt > 60) { puts("FAIL: 잡음이 한쪽으로 치우침"); return 1; }
    if (hz < 1700 || hz > 2300) { puts("FAIL: 잡음 속도"); return 1; }
    return 0;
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
    bad |= envtest();
    bad |= noisetest();
    if (!bad) puts("PASS: X1 PSG 소리");
    return bad;
}
