/* 만든이: KimTaeWoo */
/* x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/* spc15_kanjitest.c - SPC-1500 의 선택 장치 "X1 한자 ROM"(포트 0E80~0E82) 시험: 주소 래치·0→1 래치·줄 진행·장치 없음 */
#include "spc1500.h"
#include <stdio.h>
#include <string.h>

static uint8_t rom[131072];
static int fails;
#define CHECK(c, m) do { if (c) printf("ok   %s\n", m); else { printf("FAIL %s\n", m); fails++; } } while (0)

static uint8_t rd(Spc15 *s, uint16_t p) { return s->cpu.io_read(s->cpu.ctx, p); }
static void wr(Spc15 *s, uint16_t p, uint8_t v) { s->cpu.io_write(s->cpu.ctx, p, v); }

int main(void)
{
    static Spc15 s;
    for (uint32_t i = 0; i < sizeof rom; i++) rom[i] = (uint8_t)(i * 7 + 3);
    spc15_init(&s, 0);
    CHECK(rd(&s, 0x0E80) == 0xFF, "no device: open bus");
    CHECK(!spc15_set_kanji(&s, rom, 1000), "wrong size rejected");
    CHECK(spc15_set_kanji(&s, rom, sizeof rom), "128 KB accepted");
    wr(&s, 0x0E80, 0x34); wr(&s, 0x0E81, 0x12);
    CHECK(rd(&s, 0x0E80) == rom[0], "address not latched until 0E82 bit0 rises");
    wr(&s, 0x0E82, 1);
    uint32_t g = 0x123, row = 4;
    CHECK(rd(&s, 0x0E80) == rom[g * 32 + row], "left byte of row 4");
    CHECK(rd(&s, 0x0E81) == rom[g * 32 + 16 + row], "right byte of row 4");
    wr(&s, 0x0E82, 0); wr(&s, 0x0E82, 1);
    CHECK(rd(&s, 0x0E80) == rom[g * 32 + row + 1], "next row after reading 0E81 and re-latching");
    wr(&s, 0x0E82, 1);
    CHECK(rd(&s, 0x0E80) == rom[g * 32 + row + 1], "no 0->1 edge: address unchanged");
    wr(&s, 0x0E80, 0xFF); wr(&s, 0x0E81, 0xFF); wr(&s, 0x0E82, 0); wr(&s, 0x0E82, 1);
    CHECK(rd(&s, 0x0E80) == rom[(0xFFFu >> 0) * 32 + 15], "top of ROM (glyph 4095 row 15)");
    printf(fails ? "FAIL: %d\n" : "PASS: X1 kanji ROM device\n", fails);
    return fails ? 1 : 0;
}
