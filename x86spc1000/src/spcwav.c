/* 만든이: KimTaeWoo */
/* x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/* spcwav.c - WAV → 테이프 비트열. 설명은 spcwav.h */
#include "spcwav.h"

static uint32_t le32(const uint8_t *p) { return (uint32_t)p[0] | (uint32_t)p[1] << 8 | (uint32_t)p[2] << 16 | (uint32_t)p[3] << 24; }
static uint32_t le16(const uint8_t *p) { return (uint32_t)p[0] | (uint32_t)p[1] << 8; }

typedef struct { uint32_t rate, ch, bits, off, len; } WavInfo;

static int wav_parse(const uint8_t *d, uint32_t n, WavInfo *w)
{
    if (n < 44 || d[0] != 'R' || d[1] != 'I' || d[2] != 'F' || d[3] != 'F' || d[8] != 'W' || d[9] != 'A' || d[10] != 'V' || d[11] != 'E') return 0;
    int have_fmt = 0;
    uint32_t p = 12;
    w->len = 0;
    while (p + 8 <= n) {
        uint32_t sz = le32(d + p + 4);
        if (d[p] == 'f' && d[p + 1] == 'm' && d[p + 2] == 't' && d[p + 3] == ' ' && sz >= 16 && p + 8 + 16 <= n) {
            if (le16(d + p + 8) != 1) return 0;                          /* PCM 만 */
            w->ch = le16(d + p + 10); w->rate = le32(d + p + 12); w->bits = le16(d + p + 22);
            have_fmt = 1;
        } else if (d[p] == 'd' && d[p + 1] == 'a' && d[p + 2] == 't' && d[p + 3] == 'a') {
            w->off = p + 8;
            w->len = sz > n - w->off ? n - w->off : sz;
            break;
        }
        p += 8 + sz + (sz & 1);
    }
    if (!have_fmt || !w->len || w->ch < 1 || w->ch > 2 || (w->bits != 8 && w->bits != 16) || w->rate < 8000 || w->rate > 192000) return 0;
    return 1;
}

int spcwav_is(const uint8_t *d, uint32_t n) { WavInfo w; return wav_parse(d, n, &w); }

static int sample_at(const uint8_t *d, const WavInfo *w, uint32_t i)      /* 첫 채널, 부호 있는 값 (16비트 눈금) */
{
    uint32_t fr = w->ch * (w->bits / 8);
    const uint8_t *p = d + w->off + (uint64_t)i * fr;
    if (w->bits == 8) return ((int)p[0] - 128) * 256;
    return (int16_t)le16(p);
}

uint32_t spcwav_to_tap(const uint8_t *d, uint32_t n, uint8_t *out, uint32_t max)
{
    WavInfo w;
    if (!wav_parse(d, n, &w)) return 0;
    uint32_t frames = w.len / (w.ch * (w.bits / 8));
    if (frames < 16) return 0;
    /* 직류 성분과 진폭 */
    int64_t sum = 0; int mn = 32767, mx = -32768;
    for (uint32_t i = 0; i < frames; i++) { int v = sample_at(d, &w, i); sum += v; if (v < mn) mn = v; if (v > mx) mx = v; }
    int mean = (int)(sum / (int64_t)frames);
    int amp = (mx - mn) / 2;
    if (amp < 400) return 0;                                              /* 거의 무음 */
    int hi = mean + amp * 20 / 100, lo = mean - amp * 20 / 100;           /* 슈미트 트리거 */
    uint32_t cnt = 0;
    int state = sample_at(d, &w, 0) > mean;
    int64_t rise = -1;
    for (uint32_t i = 1; i < frames && cnt < max; i++) {
        int v = sample_at(d, &w, i);
        if (!state && v > hi) { state = 1; rise = i; }
        else if (state && v < lo) {                                       /* 높음 폭 = 이 비트: 0 약 226 µs, 1 약 436 µs (낮음 폭도 같은 비율) */
            state = 0;
            if (rise >= 0) {
                int64_t us = (int64_t)(i - rise) * 1000000 / (int64_t)w.rate;
                if (us >= 120 && us < 800) out[cnt++] = us > 330 ? '1' : '0';   /* 그 밖은 잡음·무음 */
            }
            rise = -1;
        }
    }
    return cnt;
}
