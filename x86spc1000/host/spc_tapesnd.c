/* 만든이: KimTaeWoo */
/* x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/*
 * spc_tapesnd.c - 카세트 소리 시험: 모터를 켜고 테이프(.tap 비트열)를 재생하는 동안 PSG 소리 줄에 신호음이 실리고(믹서 KEY=CAS 음량),
 * 모터를 끄면 조용해지며, 음량 0 이면 소리가 없는지 본다. 신호 주파수는 비트 1 (주기 882 µs ≈ 1134 Hz) 이어야 함.
 */
#include "../src/spc.h"
#include <stdio.h>
#include <string.h>

static Spc s;
static int fails;
#define CHECK(c, ...) do { if (!(c)) { fails++; printf("FAIL: " __VA_ARGS__); printf("\n"); } else { printf("ok: " __VA_ARGS__); printf("\n"); } } while (0)

static void out(uint16_t port, uint8_t v) { s.cpu.io_write(s.cpu.ctx, port, v); }
static void motor_toggle(void) { out(0x6000, 0x02); out(0x6000, 0x00); }   /* bit1 하강 에지 = 토글 */

/* 한 프레임 돌려 PSG 버퍼의 (진폭 최대, 부호 바뀐 횟수) */
static void frame(int *peak, int *cross)
{
    s.psg.buf_n = 0;
    spcm_run_frame(&s);
    psg_sync(&s.psg, s.cpu.cycles);
    int pk = 0, cr = 0, prev = 0;
    for (int i = 0; i < s.psg.buf_n; i++) {
        int v = s.psg.buf[i], a = v < 0 ? -v : v;
        if (a > pk) pk = a;
        int sg = v > 0;
        if (i && sg != prev) cr++;
        prev = sg;
    }
    *peak = pk; *cross = cr;
}

int main(void)
{
    static uint8_t rom[32768], tap[4000];
    memset(tap, '1', sizeof tap);
    spcm_init(&s, SPC_MODEL_1000);
    spcm_load_rom(&s, rom, sizeof rom);
    spcm_reset(&s);
    spcm_tape_insert(&s, tap, sizeof tap);
    int pk, cr;

    s.psg.vol_tone = 100; s.psg.vol_click = 100;
    frame(&pk, &cr);
    CHECK(pk == 0, "모터 꺼짐: 무음 (최대 %d)", pk);

    motor_toggle();
    frame(&pk, &cr);                                   /* 첫 프레임은 건너뜀(시작 지연) */
    frame(&pk, &cr);
    /* 비트 1 한 주기 = 3528 T → 프레임(약 4M/60=66.7k T)에 약 19 주기 → 부호 바뀜 약 38 (표본 간격 때문에 ±) */
    CHECK(pk > 500, "모터 켬 + 재생: 신호음이 실림 (최대 %d)", pk);
    CHECK(cr >= 30 && cr <= 46, "신호 주파수 = 비트 1 (≈1134 Hz): 프레임당 부호 바뀜 %d", cr);

    s.psg.vol_click = 0;
    frame(&pk, &cr);                                   /* 바뀌는 순간의 필터 꼬리는 건너뜀 */
    frame(&pk, &cr);
    CHECK(pk == 0, "믹서 음량 0: 무음 (최대 %d)", pk);

    s.psg.vol_click = 60;
    motor_toggle();                                    /* 모터 끔 */
    frame(&pk, &cr);
    frame(&pk, &cr);
    CHECK(pk == 0, "모터 끔: 다시 무음 (최대 %d)", pk);

    printf(fails ? "FAIL (%d)\n" : "PASS\n", fails);
    return fails ? 1 : 0;
}
