/* 만든이: KimTaeWoo */
/* x86spc - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/*
 * x1_fmtest.c - X1 turbo FM 보드(YM2151 = Nuked OPM, I/O 0700·0701 + 두 번째 CTC 0704~0707) 시험.
 *  1. 접근하기 전에는 꺼져 있음(fm_on = 0, 렌더 0)  2. 레지스터로 소리를 내면 샘플에 에너지가 있고 음 높이가 4 MHz 클럭 기준(A4 = 440 x 4/3.579545 Hz)
 *  3. 옥타브를 올리면 두 배  4. 일반 X1 에는 FM 이 없음  5. FM 보드 CTC(0704~)가 세고, 인터럽트 비트(6)가 서며, 본체 CTC·키보드보다 먼저 수락됨
 */
#include "../src/x1.h"
#include <stdio.h>
#include <string.h>

static int bad;
#define CHECK(c, msg) do { if (!(c)) { printf("FAIL: %s\n", msg); bad = 1; } } while (0)
static X1 x;

static void opm_w(uint8_t reg, uint8_t val)
{
    x.cpu.io_write(x.cpu.ctx, 0x0700, reg); x1_run_cycles(&x, 400);
    x.cpu.io_write(x.cpu.ctx, 0x0701, val); x1_run_cycles(&x, 400);
}
/* 한 채널(0)에 사인 한 음: 알고리즘 7, 오퍼레이터 4(C2)만 소리 — 나머지는 TL 최대 */
static void tone(uint8_t kc)
{
    opm_w(0x08, 0x00);                                       /* 키 오프 */
    opm_w(0x20, 0xC7);                                       /* RL = 양쪽, FB 0, 알고리즘 7 */
    opm_w(0x28, kc); opm_w(0x30, 0x00);
    for (int op = 0; op < 4; op++) {
        uint8_t o = (uint8_t)(op * 8);
        opm_w((uint8_t)(0x40 + o), 0x01);                    /* DT1 0, MUL 1 */
        opm_w((uint8_t)(0x60 + o), op == 3 ? 0x00 : 0x7F);   /* TL: 마지막 것만 최대 음량 */
        opm_w((uint8_t)(0x80 + o), 0x1F);                    /* AR 최대 */
        opm_w((uint8_t)(0xA0 + o), 0x00); opm_w((uint8_t)(0xC0 + o), 0x00);
        opm_w((uint8_t)(0xE0 + o), 0x0F);
    }
    opm_w(0x08, 0x78);                                       /* 채널 0 키 온 (네 오퍼레이터) */
}
static double measure(int frames, int32_t *peak)             /* 프레임마다 가져와서 양의 방향 영점 통과 수로 주파수 */
{
    static int32_t l[800], r[800];
    long up = 0; int32_t prev = 0, pk = 0; long total = 0;
    for (int f = 0; f < frames; f++) {
        memset(l, 0, sizeof l); memset(r, 0, sizeof r);
        x1_run_cycles(&x, X1_FRAME_CYCLES);
        x1_fm_render(&x, 800, l, r, 256);
        for (int i = 0; i < 800; i++) {
            if (f >= 4) { if (prev <= 0 && l[i] > 0) up++; if (l[i] > pk) pk = l[i]; if (-l[i] > pk) pk = -l[i]; total++; }
            prev = l[i];
        }
    }
    *peak = pk;
    return (double)up * 48000.0 / (double)total;
}

int main(void)
{
    static uint8_t ipl[0x1000];
    memset(ipl, 0xFF, sizeof ipl); ipl[0] = 0x18; ipl[1] = 0xFE;                       /* JR $ */
    static int32_t l[800], r[800];

    x1_init(&x, X1_MODEL_TURBO);
    x1_load_rom(&x, 0, ipl, sizeof ipl);
    x1_reset(&x);
    CHECK(!x.fm_on, "접근하기 전에는 FM 이 꺼져 있어야 함");
    CHECK(x1_fm_render(&x, 800, l, r, 256) == 0, "꺼져 있으면 렌더가 0 이어야 함");
    uint8_t st = x.cpu.io_read(x.cpu.ctx, 0x0701);                                    /* 읽기만 해도 켜짐 (MAME: 칩이 늘 있음) */
    CHECK(x.fm_on && (st & 0x7F) == 0, "0701 읽기: 켜지고 상태 하위 7비트가 0 이어야 함");
    CHECK(x.cpu.io_read(x.cpu.ctx, 0x0700) == x.cpu.io_read(x.cpu.ctx, 0x0701), "0700 읽기도 상태 레지스터 (0.13.1: busy 를 0700 에서 기다리는 게임)");

    tone(0x3A);                                                                       /* A4: 옥타브 3, 음 A(0xA) — 3.579545 MHz 칩에서 440 Hz (0x4A 가 880 Hz 임을 재서 확인) */
    int32_t pk1 = 0; double f1 = measure(40, &pk1);
    double want = 440.0 * 4000000.0 / 3579545.0;
    printf("A4: %.1f Hz (기대 %.1f Hz), 최대 진폭 %d\n", f1, want, (int)pk1);
    CHECK(pk1 > 1000, "소리가 안 남(진폭이 너무 작음)");
    CHECK(f1 > want * 0.97 && f1 < want * 1.03, "음 높이가 4 MHz 기준 A4 와 3% 넘게 다름");

    tone(0x4A);                                                                       /* 한 옥타브 위 */
    int32_t pk2 = 0; double f2 = measure(40, &pk2);
    printf("A5: %.1f Hz (A4 의 %.2f 배)\n", f2, f2 / f1);
    CHECK(f2 > f1 * 1.9 && f2 < f1 * 2.1, "한 옥타브 올리면 두 배여야 함");

    /* 키 오프 → 조용해짐 (릴리스 후) */
    opm_w(0x08, 0x00);
    int32_t pk3 = 0; measure(80, &pk3);
    CHECK(pk3 < pk1 / 4, "키 오프 뒤에 소리가 안 줄어듦");

    /* FM 보드 CTC (0704~0707): 타이머 모드, 프리스케일 16, 시정수 FF → 읽으면 줄어 있음. 인터럽트 허용이면 원 6 이 섬 */
    x.cpu.io_write(x.cpu.ctx, 0x0704, 0x20);                                           /* 벡터 (bit0 = 0) */
    x.cpu.io_write(x.cpu.ctx, 0x0704, 0x85); x.cpu.io_write(x.cpu.ctx, 0x0704, 0x20);   /* 제어: 인터럽트 허용·타이머·시정수 뒤따름 → TC = 0x20 */
    uint8_t c0 = x.cpu.io_read(x.cpu.ctx, 0x0704);
    x1_run_cycles(&x, 700);                                                           /* 16 x 0x20 = 512 T-state → 한 번 0 에 닿음 */
    CHECK((x.irq_pend & 0x40) != 0 || x.irq_cur == 6, "FM 보드 CTC 채널 0 의 인터럽트 요청이 안 섬");
    printf("FM CTC: 읽은 카운트 %02X, 요청 비트 %03X\n", c0, (unsigned)x.irq_pend);
    /* 데이지 체인: FM 보드 CTC 가 본체 CTC 보다 먼저 (원 6 이 원 1 보다 앞) — 둘 다 서 있게 만들고 벡터를 본다 */
    x.irq_pend = 0; x.irq_cur = -1; z80_set_int(&x.cpu, 0);
    x.ctcy_vec = 0x20; x.ctc_vec = 0x10;
    x.irq_pend = 0x02 | 0x40; x.cpu.iff1 = 0;                                          /* 본체 CTC 0 + FM CTC 0 이 동시에 */
    x1_run_cycles(&x, 8);
    CHECK(x.cpu.int_line && x.irq_cur == 6 && x.cpu.int_vec == 0x20, "FM 보드 CTC 가 본체 CTC 보다 먼저 수락되어야 함");

    /* 보드를 뺌(x1_set_fm 0): 칩·CTC 가 지워지고 0700~0707 이 없는 장치처럼 — 읽기 0, 쓰기 무시. 다시 꽂으면 다시 동작 */
    x1_set_fm(&x, 0);
    CHECK(!x.fm_on && (x.irq_pend & 0x3C0) == 0, "보드를 빼면 꺼지고 FM CTC 인터럽트 요청이 지워져야 함");
    CHECK(x.cpu.io_read(x.cpu.ctx, 0x0701) == 0 && x.cpu.io_read(x.cpu.ctx, 0x0700) == 0 && x.cpu.io_read(x.cpu.ctx, 0x0704) == 0, "뺀 보드의 포트 읽기는 0");
    x.cpu.io_write(x.cpu.ctx, 0x0700, 0x08); x.cpu.io_write(x.cpu.ctx, 0x0704, 0x85);
    CHECK(!x.fm_on, "뺀 보드에 써도 켜지면 안 됨");
    x1_run_cycles(&x, 1000);
    CHECK(x1_fm_render(&x, 800, l, r, 256) == 0, "뺀 보드는 렌더가 0");
    x1_set_fm(&x, 1);
    x.cpu.io_write(x.cpu.ctx, 0x0700, 0x08);
    CHECK(x.fm_on, "다시 꽂으면 접근으로 켜져야 함");

    /* 일반 X1 에는 FM 이 없음 */
    x1_init(&x, X1_MODEL_X1);
    x1_load_rom(&x, 0, ipl, sizeof ipl);
    x1_reset(&x);
    x.cpu.io_write(x.cpu.ctx, 0x0700, 0x08);
    CHECK(!x.fm_on && x.cpu.io_read(x.cpu.ctx, 0x0701) == 0, "일반 X1 에는 FM 이 없어야 함");

    puts(bad ? "x1_fmtest: FAIL" : "x1_fmtest: ok");
    return bad;
}
