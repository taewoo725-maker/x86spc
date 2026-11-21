/* 만든이: KimTaeWoo */
/* x86spc - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/*
 * x1_fdctest.c - FDC 상태 레지스터의 NOT READY(bit 7) 가 드라이브의 준비 신호를 그대로 따르는지:
 *  디스크 없이 섹터 읽기 명령(80h)을 내려 둔 뒤 디스크를 꽂으면, 새 명령 없이도 상태가 NOT READY 에서 READY 로 바뀌어야 한다.
 *  (전에는 마지막 명령의 상태가 굳어 있어서 IPL 의 F 키 부팅이 늦게 꽂은 디스크를 못 봤음 — 1942 등)
 */
#include "../src/x1.h"
#include <stdio.h>
#include <string.h>

static int bad;
#define CHECK(c, msg) do { if (!(c)) { printf("FAIL: %s\n", msg); bad = 1; } } while (0)

int main(void)
{
    static X1 x;
    static uint8_t ipl[0x1000], dummy[0x400];
    static const uint8_t prog[] = {
        0x01, 0xF8, 0x0F,           /* 0000 LD BC,0FF8h  (FDC 명령·상태 레지스터) */
        0x3E, 0x80,                 /* 0003 LD A,80h     (섹터 읽기) */
        0xED, 0x79,                 /* 0005 OUT (C),A */
        0xED, 0x78,                 /* 0007 loop: IN A,(C) */
        0x32, 0x00, 0x90,           /* 0009 LD (9000h),A */
        0x18, 0xF9 };               /* 000C JR loop */
    memset(ipl, 0xFF, sizeof ipl); memcpy(ipl, prog, sizeof prog);
    memset(dummy, 0, sizeof dummy);
    x1_init(&x, X1_MODEL_X1);
    x1_load_rom(&x, 0, ipl, sizeof ipl);
    x1_reset(&x);
    x1_run_cycles(&x, 40000);
    CHECK((x.ram[0x9000] & 0x80) == 0x80, "디스크가 없는데 NOT READY 가 아님");
    x1_disk_insert(&x, 0, dummy, sizeof dummy, 0);      /* 새 명령 없이 디스크만 꽂음 */
    x1_run_cycles(&x, 40000);
    CHECK((x.ram[0x9000] & 0x80) == 0, "디스크를 꽂았는데 NOT READY 가 그대로 남음 (옛 상태가 굳음)");
    if (!bad) puts("PASS: X1 FDC NOT READY 가 디스크 유무를 그대로 따름");
    return bad;
}
