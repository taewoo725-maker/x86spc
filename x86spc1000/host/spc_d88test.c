/* 만든이: KimTaeWoo */
/* x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/*
 * spc_d88test.c - D88 → 원시 섹터 이미지 변환 시험 (src/d88.c)
 *   1) 합성 D88 를 만들어 변환 결과를 기대값과 비교 (순서가 뒤섞인 섹터, 빠진 트랙·섹터, 홀수 트랙 수)
 *   2) 모양이 안 맞는 D88(섹터 512 B, 잘림)은 거절하는지
 *   3) 사용법: spcd88 [file.d88 out.raw] — 실제 파일을 변환해 저장 (tools/d88toraw.py 결과와 cmp 로 비교)
 */
#include "../src/d88.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static int fails;
#define CHECK(c, msg) do { if (!(c)) { printf("FAIL: %s\n", msg); fails++; } } while (0)

static void put32(uint8_t *p, uint32_t v) { p[0] = (uint8_t)v; p[1] = (uint8_t)(v >> 8); p[2] = (uint8_t)(v >> 16); p[3] = (uint8_t)(v >> 24); }

/* 트랙 t 에 섹터를 order[] 순서로 넣음 (R 값), 데이터 = (t, r) 에서 정해진 무늬 */
static uint32_t add_track(uint8_t *d, uint32_t pos, int t, const int *order, int nsec, int ssz)
{
    put32(d + 0x20 + 4 * t, pos);
    for (int k = 0; k < nsec; k++) {
        uint8_t *h = d + pos;
        memset(h, 0, 16);
        h[0] = (uint8_t)(t / 2); h[1] = (uint8_t)(t & 1); h[2] = (uint8_t)order[k]; h[3] = (uint8_t)(ssz == 256 ? 1 : 2);
        h[4] = (uint8_t)nsec; h[14] = (uint8_t)ssz; h[15] = (uint8_t)(ssz >> 8);
        for (int i = 0; i < ssz; i++) d[pos + 16 + (uint32_t)i] = (uint8_t)(t * 31 + order[k] * 7 + i);
        pos += 16 + (uint32_t)ssz;
    }
    return pos;
}

int main(int argc, char **argv)
{
    if (argc == 3) {                                        /* 실제 파일 변환 */
        static uint8_t in[1 << 21], out[1 << 21];
        FILE *f = fopen(argv[1], "rb"); if (!f) { perror(argv[1]); return 2; }
        uint32_t n = (uint32_t)fread(in, 1, sizeof in, f); fclose(f);
        uint32_t on = 0;
        if (!d88_to_raw(in, n, out, sizeof out, &on)) { printf("not convertible\n"); return 1; }
        f = fopen(argv[2], "wb"); fwrite(out, 1, on, f); fclose(f);
        printf("converted %u -> %u bytes\n", n, on);
        return 0;
    }
    static uint8_t d[1 << 20], out[1 << 20];
    uint32_t on = 0;
    static const int seq[16] = { 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16 };
    static const int mix[16] = { 1, 9, 2, 10, 3, 11, 4, 12, 5, 13, 6, 14, 7, 15, 8, 16 };

    /* 1) 40 실린더 x 2 면 = 80 트랙, 홀수 트랙은 섞인 순서 */
    memset(d, 0, sizeof d);
    uint32_t pos = 0x2B0;
    for (int t = 0; t < 80; t++) pos = add_track(d, pos, t, (t & 1) ? mix : seq, 16, 256);
    CHECK(d88_to_raw(d, pos, out, sizeof out, &on), "80 track convert");
    CHECK(on == 80u * 4096u, "80 track size");
    int bad = 0;
    for (int t = 0; t < 80; t++) for (int r = 1; r <= 16; r++) for (int i = 0; i < 256; i++)
        if (out[((size_t)t * 16 + (size_t)(r - 1)) * 256 + (size_t)i] != (uint8_t)(t * 31 + r * 7 + i)) bad++;
    CHECK(bad == 0, "80 track contents (sector order by R)");

    /* 2) 단면 40 트랙 → 160 KB */
    memset(d, 0, sizeof d); pos = 0x2B0;
    for (int t = 0; t < 40; t++) pos = add_track(d, pos, t, seq, 16, 256);
    CHECK(d88_to_raw(d, pos, out, sizeof out, &on) && on == 163840u, "40 track = 160 KB");

    /* 3) 마지막 트랙이 홀수 개(41 트랙) → 42 로 올림, 빠진 섹터는 0 */
    memset(d, 0, sizeof d); pos = 0x2B0;
    static const int part[3] = { 1, 2, 5 };
    for (int t = 0; t < 40; t++) pos = add_track(d, pos, t, seq, 16, 256);
    pos = add_track(d, pos, 40, part, 3, 256);
    CHECK(d88_to_raw(d, pos, out, sizeof out, &on) && on == 42u * 4096u, "41 tracks rounded up to 42");
    CHECK(out[(size_t)40 * 4096 + 2 * 256] == 0 && out[(size_t)40 * 4096 + 3 * 256 - 1] == 0, "missing sector 3 is zero");
    CHECK(out[(size_t)40 * 4096 + 4 * 256] == (uint8_t)(40 * 31 + 5 * 7), "present sector 5 lands in slot 5");

    /* 4) 거절: 섹터 512 B, 잘린 파일, 머리만 */
    memset(d, 0, sizeof d); pos = 0x2B0;
    static const int one[1] = { 1 };
    pos = add_track(d, pos, 0, one, 1, 512);
    CHECK(!d88_to_raw(d, pos, out, sizeof out, &on), "512-byte sector rejected");
    memset(d, 0, sizeof d); pos = 0x2B0;
    for (int t = 0; t < 4; t++) pos = add_track(d, pos, t, seq, 16, 256);
    CHECK(!d88_to_raw(d, pos - 100, out, sizeof out, &on), "truncated file rejected");
    CHECK(!d88_to_raw(d, 100, out, sizeof out, &on), "short header rejected");
    CHECK(!d88_to_raw(d, 0x2B0, out, sizeof out, &on), "no tracks rejected");
    memset(d, 0, sizeof d); pos = 0x2B0;
    for (int t = 0; t < 80; t++) pos = add_track(d, pos, t, seq, 16, 256);
    CHECK(!d88_to_raw(d, pos, out, 80u * 4096u - 1, &on), "too small output rejected");

    printf(fails ? "FAIL (%d)\n" : "PASS: d88 conversion\n", fails);
    return fails != 0;
}
