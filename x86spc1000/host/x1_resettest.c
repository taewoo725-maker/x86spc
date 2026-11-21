/* 만든이: KimTaeWoo */
/* x86spc - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/*
 * x1_resettest.c - X1 앞면 패널 리셋 시험:
 *  1) NMI 리셋: 0066h 로 점프하고 RETN 으로 돌아와 원래 흐름을 이어가는지, 스택·iff 가 맞는지
 *  2) IPL 리셋: RAM 은 그대로이고 CPU 는 0000h 에서 다시 시작하는지 (전체 리셋은 RAM 을 지움)
 */
#include "../src/x1.h"
#include <stdio.h>
#include <string.h>

static int bad;
#define CHECK(c, msg) do { if (!(c)) { printf("FAIL: %s\n", msg); bad = 1; } } while (0)

int main(void)
{
    static X1 x;
    static uint8_t ipl[0x1000];
    /* 0000: LD SP,9FFF / EI-없음 / LD A,(9000) / CP 5A / JR Z,done / LD A,5A / LD (9000),A / loop: INC B / JR loop / done: LD A,77 / LD (9001),A / JR $
     * 0066: LD A,A5 / LD (9002),A / RETN */
    static const uint8_t main_prog[] = {
        0x31, 0xFF, 0x9F,           /* 0000 LD SP,9FFF */
        0x3A, 0x00, 0x90,           /* 0003 LD A,(9000) */
        0xFE, 0x5A,                 /* 0006 CP 5A */
        0x28, 0x08,                 /* 0008 JR Z,done(0012) */
        0x3E, 0x5A,                 /* 000A LD A,5A */
        0x32, 0x00, 0x90,           /* 000C LD (9000),A */
        0x04,                       /* 000F loop: INC B */
        0x18, 0xFD,                 /* 0010 JR loop */
        0x3E, 0x77,                 /* 0012 done: LD A,77 */
        0x32, 0x01, 0x90,           /* 0014 LD (9001),A */
        0x18, 0xFE };               /* 0017 JR $ */
    static const uint8_t nmi_prog[] = { 0x3E, 0xA5, 0x32, 0x02, 0x90, 0xED, 0x45 };   /* LD A,A5 / LD (9002),A / RETN */
    memset(ipl, 0xFF, sizeof ipl);
    memcpy(ipl, main_prog, sizeof main_prog);
    memcpy(ipl + 0x66, nmi_prog, sizeof nmi_prog);
    x1_init(&x, X1_MODEL_TURBO);
    x1_load_rom(&x, 0, ipl, sizeof ipl);
    x1_reset(&x);
    x1_run_cycles(&x, 2000);
    CHECK(x.ram[0x9000] == 0x5A, "준비: 첫 실행이 표식을 못 씀");
    CHECK(x.ram[0x9002] == 0, "준비: NMI 가 아직 없는데 처리기가 돎");
    uint16_t sp0 = x.cpu.sp.w;
    x.cpu.iff1 = 1; x.cpu.iff2 = 1;
    /* ---- NMI 리셋 */
    x1_nmi_reset(&x);
    x1_run_cycles(&x, 2000);
    CHECK(x.ram[0x9002] == 0xA5, "NMI: 0066h 처리기가 실행되지 않음");
    CHECK(x.cpu.sp.w == sp0, "NMI: RETN 뒤 SP 가 돌아오지 않음");
    CHECK(x.cpu.iff1 == 1, "NMI: RETN 뒤 iff1 이 복원되지 않음 (iff2 → iff1)");
    CHECK(x.cpu.pc >= 0x000F && x.cpu.pc <= 0x0011, "NMI: 원래 루프로 돌아오지 않음");
    CHECK(x.ram[0x9000] == 0x5A, "NMI: RAM 이 변함");
    /* ---- NMI 는 iff1 = 0 (DI) 이어도 받음 */
    x.ram[0x9002] = 0; x.cpu.iff1 = 0; x.cpu.iff2 = 0;
    x1_nmi_reset(&x);
    x1_run_cycles(&x, 2000);
    CHECK(x.ram[0x9002] == 0xA5, "NMI: DI 상태에서 받지 못함");
    CHECK(x.cpu.iff1 == 0, "NMI: DI 상태가 바뀜");
    /* ---- IPL 리셋: RAM 유지, 0000h 에서 다시 시작 → 표식이 있으니 done 쪽으로 가서 9001h 에 77 을 씀 */
    CHECK(x.ram[0x9001] == 0, "준비: 9001h 가 이미 차 있음");
    x1_ipl_reset(&x);
    CHECK(x.cpu.pc == 0x0000, "IPL 리셋: PC 가 0 이 아님");
    CHECK(x.ram[0x9000] == 0x5A, "IPL 리셋: RAM 이 지워짐");
    x1_run_cycles(&x, 2000);
    CHECK(x.ram[0x9001] == 0x77, "IPL 리셋: 다시 시작한 프로그램이 표식을 보지 못함");
    /* ---- 전체 리셋은 RAM 을 지움 (비교용) */
    x1_reset(&x);
    CHECK(x.ram[0x9000] == 0, "전체 리셋: RAM 이 안 지워짐 (비교 기준)");
    if (!bad) puts("PASS: X1 NMI 리셋·IPL 리셋");
    return bad;
}
