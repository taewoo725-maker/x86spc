/* 만든이: KimTaeWoo */
/* x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/*
 * spc_joytest.c - 조이스틱 시험: PSG R14(포트 A) 읽기에서 조이스틱 비트가 눌림 = 0 으로 보이는지 (MAME spc1000 porta_r 와 같은 배치).
 * 비트 0 버튼 1, 1 오른쪽, 2 왼쪽, 3 위, 4 아래, 5 버튼 2. 비트 6·7 은 카세트 (모터 정지 = 1, 입력 레벨).
 */
#include "../src/spc.h"
#include <stdio.h>
#include <string.h>

static int fails;

static uint8_t porta(Spc *s)
{
    s->cpu.io_write(s, 0x4000, 14);                      /* AY 주소 = R14 */
    return s->cpu.io_read(s, 0x4001);
}
static void expect(const char *what, uint8_t got, uint8_t want)
{
    if (got != want) { printf("FAIL %s: got %02X want %02X\n", what, got, want); fails++; }
}

int main(void)
{
    static Spc s;
    spcm_init(&s, SPC_MODEL_1000);
    s.joy = 0;
    expect("idle", porta(&s) & 0x3F, 0x3F);
    s.joy = 0x01; expect("button1", porta(&s) & 0x3F, 0x3E);
    s.joy = 0x02; expect("right", porta(&s) & 0x3F, 0x3D);
    s.joy = 0x04; expect("left", porta(&s) & 0x3F, 0x3B);
    s.joy = 0x08; expect("up", porta(&s) & 0x3F, 0x37);
    s.joy = 0x10; expect("down", porta(&s) & 0x3F, 0x2F);
    s.joy = 0x20; expect("button2", porta(&s) & 0x3F, 0x1F);
    s.joy = 0x0A; expect("up+right", porta(&s) & 0x3F, 0x35);
    s.joy = 0x3F; expect("all", porta(&s) & 0x3F, 0x00);
    s.joy = 0xC0; expect("high bits ignored", porta(&s) & 0x3F, 0x3F);
    s.joy = 0x3F; expect("cassette bit6 kept (motor stopped)", porta(&s) & 0x40, 0x40);
    printf(fails ? "FAIL (%d)\n" : "PASS: joystick bits (11 checks)\n", fails);
    return fails ? 1 : 0;
}
