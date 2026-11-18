/* 만든이: KimTaeWoo */
/* x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/*
 * spc_fddmixed.c - FDC 의 D88 직접 모드(섹터 크기·번호가 섞인 디스크) 시험.
 *   합성 D88: 트랙0·면0 = R1(128B) R2(1024B) R5(256B), 트랙0·면1 = R1(512B), 트랙1·면0 = R1(1024B).
 *   uPD765 를 CPU 없이 직접 두드린다 (READ DATA / READ ID / SEEK).
 */
#include "../src/spcfdd.h"
#include <stdio.h>
#include <string.h>

static int fails;
#define CHECK(c, m) do { if (c) printf("ok   %s\n", m); else { printf("FAIL %s\n", m); fails++; } } while (0)

static uint8_t d88[0x2B0 + 8192];
static uint32_t pos;

static void add_track(int t, int cyl, int head, int ns, const int *r, const int *n, int fill)
{
    uint32_t p = pos;
    d88[0x20 + 4 * t] = (uint8_t)p; d88[0x21 + 4 * t] = (uint8_t)(p >> 8); d88[0x22 + 4 * t] = (uint8_t)(p >> 16);
    for (int k = 0; k < ns; k++) {
        int len = 128 << n[k];
        d88[pos] = (uint8_t)cyl; d88[pos + 1] = (uint8_t)head; d88[pos + 2] = (uint8_t)r[k]; d88[pos + 3] = (uint8_t)n[k];
        d88[pos + 4] = (uint8_t)ns; d88[pos + 14] = (uint8_t)len; d88[pos + 15] = (uint8_t)(len >> 8);
        memset(d88 + pos + 16, fill + k, (size_t)len);
        pos += 16 + (uint32_t)len;
    }
}

static void cmd(SpcFdd *f, const uint8_t *b, int n) { for (int i = 0; i < n; i++) spcfdd_fdc_write(f, 1, b[i]); }

/* 한 섹터 읽기: 받은 바이트 수를 돌려줌. out 이 바로 데이터, res 는 결과 7바이트 */
static int read_sector(SpcFdd *f, int hd, int c, int r, int n, uint8_t *out, uint8_t *res)
{
    uint8_t b[9] = { 0x06, (uint8_t)(hd << 2), (uint8_t)c, 0, (uint8_t)r, (uint8_t)n, (uint8_t)r, 0x1B, 0xFF };
    cmd(f, b, 9);
    int got = 0;
    while ((spcfdd_fdc_read(f, 0) & 0xE0) == 0xE0 && !f->eot_wait && got < 1100) out[got++] = spcfdd_fdc_read(f, 1);   /* RQM=1, DIO=1, 실행 단계 */
    spcfdd_fdc_tc(f);
    for (int i = 0; i < 7; i++) res[i] = spcfdd_fdc_read(f, 1);
    return got;
}

int main(void)
{
    static SpcFdd f;
    spcfdd_init(&f);
    f.us_off = 0;
    pos = 0x2B0;
    const int r0[] = { 1, 2, 5 }, n0[] = { 0, 3, 1 }, r1[] = { 1 }, n1[] = { 2 }, n3[] = { 3 };
    add_track(0, 0, 0, 3, r0, n0, 0x10);
    add_track(1, 0, 1, 1, r1, n1, 0x20);
    add_track(2, 1, 0, 1, r1, n3, 0x30);
    CHECK(spcfdd_insert_d88(&f, 0, d88, pos), "mixed D88 accepted");

    uint8_t out[1100], res[7];
    int g = read_sector(&f, 0, 0, 1, 0, out, res);
    CHECK(g == 128 && out[0] == 0x10 && out[127] == 0x10 && res[0] == 0 && res[1] == 0, "128-byte sector (N=0)");
    g = read_sector(&f, 0, 0, 2, 3, out, res);
    CHECK(g == 1024 && out[0] == 0x11 && out[1023] == 0x11 && res[0] == 0, "1024-byte sector (N=3)");
    g = read_sector(&f, 0, 0, 5, 1, out, res);
    CHECK(g == 256 && out[0] == 0x12 && res[0] == 0, "non-sequential R=5, 256 bytes");
    g = read_sector(&f, 1, 0, 1, 2, out, res);
    CHECK(g == 512 && out[0] == 0x20 && (res[0] & 0xC0) == 0, "512-byte sector on head 1");
    g = read_sector(&f, 0, 0, 3, 1, out, res);
    CHECK(g == 0 && (res[0] & 0x40) && (res[1] & 0x04), "missing sector -> ND error");
    g = read_sector(&f, 0, 0, 1, 1, out, res);
    CHECK(g == 0 && (res[1] & 0x04), "wrong N -> ND error");

    uint8_t seek[3] = { 0x0F, 0x00, 0x01 };                         /* 실린더 1 로 */
    cmd(&f, seek, 3);
    uint8_t sis = 0x08; cmd(&f, &sis, 1); spcfdd_fdc_read(&f, 1); spcfdd_fdc_read(&f, 1);
    g = read_sector(&f, 0, 1, 1, 3, out, res);
    CHECK(g == 1024 && out[0] == 0x30 && res[0] == 0, "cylinder 1 1024-byte sector");

    uint8_t rid[2] = { 0x0A, 0x00 };                                /* READ ID: 트랙 1 의 유일한 섹터 */
    cmd(&f, rid, 2);
    for (int i = 0; i < 7; i++) res[i] = spcfdd_fdc_read(&f, 1);
    CHECK(res[0] == 0 && res[3] == 1 && res[5] == 1 && res[6] == 3, "READ ID reports C=1 R=1 N=3");

    uint8_t wr[9] = { 0x05, 0x00, 1, 0, 1, 3, 1, 0x1B, 0xFF };     /* 쓰기: 읽기 전용이라 NW */
    cmd(&f, wr, 9);
    for (int i = 0; i < 7; i++) res[i] = spcfdd_fdc_read(&f, 1);
    CHECK((res[0] & 0x40) && (res[1] & 0x02), "write refused (read-only, NW)");

    uint8_t bad[0x2B0 + 32]; memset(bad, 0, sizeof bad);
    CHECK(!spcfdd_insert_d88(&f, 1, bad, sizeof bad), "empty D88 rejected");
    CHECK(!spcfdd_insert_d88(&f, 1, d88, 100), "short D88 rejected");

    printf(fails ? "FAIL: %d\n" : "PASS: all checks\n", fails);
    return fails ? 1 : 0;
}
