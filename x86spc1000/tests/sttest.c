/* 만든이: KimTaeWoo */
/* x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/*
 * sttest.c - 상태 저장 시험 (src/spcstate.c, SPC-1000 판): 저장 → 기계를 바꿔 놓고 → 불러오기 → 같은 상태로 돌아오는지,
 * 모르는 덩이·빠진 덩이·판이 다른 덩이를 안전하게 다루는지, 필드 표가 구조체 안에 들어 있는지.
 */
#include "../src/spcstate.h"
#include "../src/spcbridge.h"
#include "../host/spc_host.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static int fails, checks;
#define CHECK(c, ...) do { checks++; if (!(c)) { fails++; printf("FAIL: " __VA_ARGS__); printf("\n"); } } while (0)

static SpcFront m;
static uint8_t buf[4u << 20], buf2[4u << 20];

static void frames(int n) { for (int i = 0; i < n; i++) spc_run_frame(&m); }

int main(void)
{
    char err[160];
    if (spc_host_init(&m, "machines/SPC-1000", err, sizeof err)) { printf("init: %s\n", err); return 1; }
    spc_reset(&m);
    frames(30);

    /* 필드 표 */
    for (int i = 0; i < spc_st_ncore; i++)
        CHECK(spc_st_core[i].off + spc_st_core[i].size <= sizeof(SpcFront), "core field %s inside MSX", spc_st_core[i].name);
    for (int i = 0; i < spc_st_ndevs; i++)
        CHECK(spc_st_devs[i].off + spc_st_devs[i].size <= sizeof(SpcFront), "dev %.4s inside MSX", spc_st_devs[i].tag);

    /* 저장 → 검사 */
    uint32_t n = spc_st_save(&m, buf, sizeof buf);
    CHECK(n > 0, "save");
    CHECK(spc_st_check(buf, n) == 0, "check");
    const void *sp; uint32_t sn;
    CHECK(spcbridge_st_get(&m, 0, &sp, &sn) && sn > 65536, "SPCM chunk available");
    static uint8_t snap[1u << 20];
    memcpy(snap, sp, sn);
    uint64_t fr = m.frame;

    /* 기계를 바꿔 놓고 불러오기 */
    spc_reset(&m);
    frames(80);
    char sk[96];
    CHECK(spc_st_load(&m, buf, n, sk, sizeof sk) == 0 && !sk[0], "load (skipped '%s')", sk);
    spcbridge_st_get(&m, 0, &sp, &sn);
    CHECK(!memcmp(snap, sp, sn), "SPCM identical after load");
    CHECK(m.frame == fr, "frame counter restored");
    CHECK(m.cpu.io_read != 0 && m.cpu.mem_read != 0, "Z80 callbacks kept");
    frames(5);                                              /* 불러온 뒤에도 돈다 */

    /* 모르는 덩이는 건너뜀 */
    uint32_t k = st_put(buf2, sizeof buf2, "ZZZZ", 1, "hello", 5);
    memcpy(buf2 + k, buf, n);
    CHECK(spc_st_load(&m, buf2, k + n, sk, sizeof sk) == 0 && !sk[0], "unknown chunk ignored (skipped '%s')", sk);

    /* 판이 다른 SPCM 은 그 덩이만 건너뜀 (켠 상태 그대로) */
    memcpy(buf2, buf, n);
    { uint32_t v, s2; const uint8_t *p = st_find(buf2, n, "SPCM", &v, &s2); uint32_t bad = v ^ 1u; memcpy((uint8_t *)p - 8, &bad, 4); }
    CHECK(spc_st_load(&m, buf2, n, sk, sizeof sk) == 0 && !strcmp(sk, "SPCM"), "SPCM version mismatch skipped ('%s')", sk);

    /* 빠진 PSG0 덩이 */
    { uint32_t v, s2; const uint8_t *p = st_find(buf, n, "PSG0", &v, &s2);
      memcpy(buf2, buf, n); memcpy((uint8_t *)buf2 + ((const uint8_t *)p - buf) - 12, "PSGX", 4); }
    CHECK(spc_st_load(&m, buf2, n, sk, sizeof sk) == 0 && !strcmp(sk, "PSG0"), "missing PSG0 skipped ('%s')", sk);

    /* 깨진 파일 */
    CHECK(spc_st_check(buf, 8) != 0, "truncated rejected");
    memcpy(buf2, buf, n); memcpy(buf2, "XXXX", 4);
    CHECK(spc_st_check(buf2, n) != 0, "COR2 missing rejected");

    printf("sttest: %d/%d passed\n", checks - fails, checks);
    return fails ? 1 : 0;
}
