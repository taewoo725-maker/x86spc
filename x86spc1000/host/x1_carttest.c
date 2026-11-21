/* 만든이: KimTaeWoo */
/* x86spc - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/*
 * x1_carttest.c - X1 ROM 카드 시험 (MAME x1.cpp 와 같은 방식): I/O 0E00·0E01·0E02 에 24 비트 주소를 쓰고 0E03 을 읽는다.
 * 카드 없음 = 0, 범위 밖 = FF, 주소 상위·가운데·하위가 제 자리, X1 과 X1 turbo 둘 다, 한자 ROM 포트(0E80~)와 안 섞임.
 */
#include "../src/x1.h"
#include <stdio.h>
#include <string.h>

static int bad;
#define CHECK(c, msg) do { if (!(c)) { printf("FAIL: %s\n", msg); bad = 1; } } while (0)

static uint8_t rd(X1 *x, uint32_t addr)
{
    x->cpu.io_write(x->cpu.ctx, 0x0E00, (uint8_t)(addr >> 16));
    x->cpu.io_write(x->cpu.ctx, 0x0E01, (uint8_t)(addr >> 8));
    x->cpu.io_write(x->cpu.ctx, 0x0E02, (uint8_t)addr);
    return x->cpu.io_read(x->cpu.ctx, 0x0E03);
}

int main(void)
{
    static X1 x;
    static uint8_t ipl[0x1000];
    static uint8_t card[0x30000];                           /* 192 KB: 상위 바이트가 0 ~ 2 */
    memset(ipl, 0xFF, sizeof ipl); ipl[0] = 0x18; ipl[1] = 0xFE;
    for (uint32_t i = 0; i < sizeof card; i++) card[i] = (uint8_t)((i * 7 + (i >> 8) * 13 + (i >> 16) * 31) ^ 0x5A);
    for (int model = 0; model < 2; model++) {
        x1_init(&x, model ? X1_MODEL_TURBO : X1_MODEL_X1);
        x1_load_rom(&x, 0, ipl, sizeof ipl);
        x1_reset(&x);
        CHECK(rd(&x, 0x1234) == 0, "카드가 없으면 0 이어야 함");
        x1_cart_insert(&x, card, sizeof card);
        CHECK(rd(&x, 0) == card[0], "주소 0");
        CHECK(rd(&x, 0x0001) == card[1], "하위 바이트");
        CHECK(rd(&x, 0x0100) == card[0x100], "가운데 바이트");
        CHECK(rd(&x, 0x01FF) == card[0x1FF], "하위·가운데 경계");
        CHECK(rd(&x, 0x20000) == card[0x20000], "상위 바이트");
        CHECK(rd(&x, 0x2ABCD) == card[0x2ABCD], "상위·가운데·하위 모두");
        CHECK(rd(&x, 0x2FFFF) == card[0x2FFFF], "마지막 바이트");
        CHECK(rd(&x, 0x30000) == 0xFF, "범위 밖은 FF");
        CHECK(rd(&x, 0xFFFFFF) == 0xFF, "범위 밖(끝)은 FF");
        /* 읽기만으로는 주소가 안 바뀜 (MAME: 자동 증가 없음) */
        rd(&x, 0x100);
        CHECK(x.cpu.io_read(x.cpu.ctx, 0x0E03) == card[0x100] && x.cpu.io_read(x.cpu.ctx, 0x0E03) == card[0x100], "읽어도 주소가 늘면 안 됨");
        /* 한자 ROM 포트(0E80~0E83)·다른 포트에 영향 없음 */
        x.cpu.io_write(x.cpu.ctx, 0x0E80, 0x12);
        CHECK(x.cpu.io_read(x.cpu.ctx, 0x0E03) == card[0x100], "0E80 쓰기가 카드 주소를 바꿈");
        x1_cart_insert(&x, 0, 0);
        CHECK(rd(&x, 0x1234) == 0, "뺀 뒤에는 0");
    }
    puts(bad ? "x1_carttest: FAIL" : "x1_carttest: ok");
    return bad;
}
