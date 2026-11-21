/* 만든이: KimTaeWoo */
/* x86spc - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/*
 * x1_cmttest.c - X1 데이터 레코더 버튼 시험: x1_cmt_cmd 로 재생·정지·빨리감기·되감기를 내렸을 때
 * 테이프 위치(tape_pos)·모터가 맞게 움직이는지 본다 (빈 루프를 도는 IPL 위에서).
 */
#include "../src/x1.h"
#include <stdio.h>
#include <string.h>

static int bad;
#define CHECK(c, msg) do { if (!(c)) { printf("FAIL: %s\n", msg); bad = 1; } } while (0)

int main(void)
{
    static X1 x;
    static uint8_t ipl[0x1000], tape[0x28 + 40000];
    memset(ipl, 0xFF, sizeof ipl); ipl[0] = 0x18; ipl[1] = 0xFE;                         /* JR $ */
    memset(tape, 0, sizeof tape); memcpy(tape, "TAPE", 4); tape[0x1C] = 8000 & 255; tape[0x1D] = 8000 >> 8;
    x1_init(&x, X1_MODEL_X1);
    x1_load_rom(&x, 0, ipl, sizeof ipl);
    x1_reset(&x);
    if (!x1_tape_insert(&x, tape, sizeof tape)) { puts("FAIL: 테이프를 꽂지 못함"); return 1; }
    x1_cmt_cmd(&x, 2);                                                                    /* 재생 */
    CHECK(x.cmt_motor == 1, "재생: 모터가 안 켜짐");
    x1_run_cycles(&x, 400000);
    uint64_t p_play = x.tape_pos;
    CHECK(p_play > 500 && p_play < 1500, "재생: 0.1 초에 약 800 샘플이어야 함");
    x1_cmt_cmd(&x, 1);                                                                    /* 정지 */
    CHECK(x.cmt_motor == 0, "정지: 모터가 안 꺼짐");
    x1_run_cycles(&x, 400000);
    CHECK(x.tape_pos == p_play, "정지: 위치가 움직임");
    x1_cmt_cmd(&x, 3);                                                                    /* 빨리감기 (16 배속) */
    CHECK(x.cmt_motor == 0 && x.cmt_cmd == 3, "빨리감기: 상태가 이상함");
    x1_run_cycles(&x, 400000);
    uint64_t p_ff = x.tape_pos;
    CHECK(p_ff - p_play > 8 * 500, "빨리감기: 재생보다 훨씬 빨라야 함");
    x1_cmt_cmd(&x, 4);                                                                    /* 되감기 */
    x1_run_cycles(&x, 400000);
    CHECK(x.tape_pos < p_ff, "되감기: 위치가 줄지 않음");
    x1_cmt_cmd(&x, 4);
    x1_run_cycles(&x, 4000000);
    CHECK(x.tape_pos == 0 && x.cmt_cmd == 1, "되감기: 처음에서 멈추지 않음");
    x1_cmt_cmd(&x, 3);
    x1_run_cycles(&x, 40000000);                                                          /* 끝까지 */
    CHECK(x.cmt_cmd == 1 && x.tape_pos >= 39000, "빨리감기: 끝에서 멈추지 않음");
    if (!bad) puts("PASS: X1 데이터 레코더 버튼 (재생·정지·빨리감기·되감기)");
    return bad;
}
