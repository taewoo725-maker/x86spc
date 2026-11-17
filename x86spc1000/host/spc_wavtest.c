/* 만든이: KimTaeWoo */
/* x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/*
 * spc_wavtest.c - WAV 카세트 변환 시험: 알려진 비트열을 SPC-1000 카세트 펄스(0 = 462 µs, 1 = 882 µs 주기)로 WAV 에 합성하고
 * 8·16비트, 모노·스테레오, 여러 표본 속도, 잡음·직류 성분·덩이 사이 무음을 바꿔 가며 spcwav_to_tap 이 같은 비트열을 내는지 본다.
 */
#include "../src/spcwav.h"
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static uint8_t wav[8 << 20], tap[1 << 20], want[1 << 20];
static int fails;

static void put32(uint8_t *p, uint32_t v) { for (int i = 0; i < 4; i++) p[i] = (uint8_t)(v >> (8 * i)); }
static void put16(uint8_t *p, uint32_t v) { p[0] = (uint8_t)v; p[1] = (uint8_t)(v >> 8); }

/* 비트열 → WAV. 높음/낮음 길이는 spc.c 와 같음(4 MHz T-state). gap_after = 덩이 길이(비트 수), 사이에 무음 gap_ms */
static uint32_t synth(const uint8_t *bits, uint32_t nb, uint32_t rate, int bps, int ch, int amp, int dc, int noise, uint32_t block, int gap_ms)
{
    uint32_t fr = ch * (bps / 8), pos = 44;
    double t = 0.002;                                                   /* 앞 무음 2 ms */
    uint32_t total = 0;
    int lvl = 0;
    double sr = rate;
    (void)total;
    /* 표본 하나씩 만들 파형 이벤트 목록 대신, 사건 시각을 계산해 구간 채움 */
    double *ev = malloc(sizeof(double) * (nb * 2 + 8)); int ne = 0;     /* 오름·내림 시각(초) */
    for (uint32_t i = 0; i < nb; i++) {
        double low = bits[i] == '1' ? 1785 : 945, high = bits[i] == '1' ? 1743 : 903;
        ev[ne++] = t + low / 4e6; ev[ne++] = t + (low + high) / 4e6;
        t += (low + high) / 4e6;
        if (block && (i + 1) % block == 0) t += gap_ms / 1000.0;
    }
    uint32_t nsamp = (uint32_t)((t + 0.004) * sr);
    int e = 0; srand(7);
    for (uint32_t i = 0; i < nsamp; i++) {
        double ts = i / sr;
        while (e < ne && ev[e] <= ts) { lvl = !lvl; e++; }              /* 짝수 사건 = 올라감 */
        int v = (lvl ? amp : -amp) + dc + (noise ? rand() % (2 * noise + 1) - noise : 0);
        for (int c = 0; c < ch; c++) {
            if (bps == 8) wav[pos] = (uint8_t)(128 + v / 256);
            else put16(wav + pos, (uint32_t)(int16_t)v);
            pos += bps / 8;
        }
    }
    free(ev);
    memcpy(wav, "RIFF", 4); put32(wav + 4, pos - 8); memcpy(wav + 8, "WAVEfmt ", 8); put32(wav + 16, 16);
    put16(wav + 20, 1); put16(wav + 22, (uint32_t)ch); put32(wav + 24, rate); put32(wav + 28, rate * fr); put16(wav + 32, fr); put16(wav + 34, (uint32_t)bps);
    memcpy(wav + 36, "data", 4); put32(wav + 40, pos - 44);
    return pos;
}

static void run(const char *name, uint32_t nb, uint32_t rate, int bps, int ch, int amp, int dc, int noise, uint32_t block, int gap_ms)
{
    for (uint32_t i = 0; i < nb; i++) want[i] = (uint8_t)('0' + ((i * 7 + (i >> 3) + (i % 5 == 0)) & 1));
    uint32_t n = synth(want, nb, rate, bps, ch, amp, dc, noise, block, gap_ms);
    uint32_t got = spcwav_to_tap(wav, n, tap, sizeof tap);
    int bad = 0;
    for (uint32_t i = 0; i < got && i < nb; i++) if (tap[i] != want[i]) bad++;
    int ok = got == nb && !bad;
    if (!ok) fails++;
    printf("%s: %s (비트 %u/%u, 틀린 %d) — %s\n", ok ? "ok" : "FAIL", name, got, nb, bad, "");
}

int main(void)
{
    run("44.1 kHz 8비트 모노", 4000, 44100, 8, 1, 20000, 0, 0, 0, 0);
    run("44.1 kHz 16비트 모노", 4000, 44100, 16, 1, 20000, 0, 0, 0, 0);
    run("48 kHz 16비트 스테레오", 4000, 48000, 16, 2, 15000, 0, 0, 0, 0);
    run("22.05 kHz 8비트 모노", 4000, 22050, 8, 1, 20000, 0, 0, 0, 0);
    run("11.025 kHz 8비트 모노(거친 표본)", 3000, 11025, 8, 1, 24000, 0, 0, 0, 0);
    run("직류 치우침 + 잡음", 4000, 44100, 16, 1, 12000, 4000, 1500, 0, 0);
    run("덩이 사이 무음 (256비트마다 20 ms)", 4096, 44100, 16, 1, 20000, 0, 0, 256, 20);
    run("작은 신호 (진폭 1500)", 4000, 44100, 16, 1, 1500, 0, 200, 0, 0);
    uint8_t junk[64] = "not a wav file";
    printf("%s: WAV 가 아닌 것은 거부\n", spcwav_is(junk, sizeof junk) || spcwav_to_tap(junk, sizeof junk, tap, sizeof tap) ? (fails++, "FAIL") : "ok");
    printf(fails ? "FAIL (%d)\n" : "PASS\n", fails);
    return fails ? 1 : 0;
}
