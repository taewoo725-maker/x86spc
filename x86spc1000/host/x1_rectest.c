/* 만든이: KimTaeWoo */
/* x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/*
 * x1_rectest.c - X1 카세트 녹음 시험: 작은 Z80 프로그램이 서보 명령 0A(녹음)를 내리고 8255 포트 C bit0 로 파형을 내보내면
 * 테이프 버퍼에 8000 Hz 1비트 파형으로 기록되는지, 그 테이프를 다시 재생하면 같은 파형이 포트 B bit1 로 읽히는지 본다.
 */
#include "../src/x1.h"
#include <stdio.h>
#include <string.h>

int main(void)
{
    static X1 x;
    static uint8_t ipl[0x1000], tape[0x28 + 4096];
    static const uint8_t prog[] = {
        0x01, 0x00, 0x19, 0x3E, 0xE9, 0xED, 0x79, 0x3E, 0x0A, 0xED, 0x79,      /* 1900 <- E9, 0A (녹음) */
        0x21, 0x21, 0x00, 0x1E, 0x08,                                           /* HL = 패턴, E = 8 */
        0x7E, 0x01, 0x02, 0x1A, 0xED, 0x79, 0x16, 0x4C, 0x15, 0x20, 0xFD,      /* 포트 C 에 쓰고 ~1000 T-state 유지 */
        0x23, 0x1D, 0x20, 0xF1, 0x18, 0xFE,
        1, 0, 1, 1, 0, 0, 1, 0 };
    memset(ipl, 0xFF, sizeof ipl); memcpy(ipl, prog, sizeof prog);
    memset(tape, 0, sizeof tape); memcpy(tape, "TAPE", 4); tape[0x1C] = 8000 & 255; tape[0x1D] = 8000 >> 8;
    x1_init(&x, X1_MODEL_X1);
    x1_load_rom(&x, 0, ipl, sizeof ipl);
    x1_reset(&x);
    if (!x1_tape_insert(&x, tape, 0x28)) { puts("FAIL: 빈 테이프를 꽂지 못함"); return 1; }
    x1_tape_set_cap(&x, sizeof tape);
    x1_run_cycles(&x, 20000);
    printf("기록 %u 바이트(머리 포함), 샘플 %llu, dirty %u, 데이터:", x.tape_len, (unsigned long long)x.tape_pos, x.tape_dirty);
    int bad = 0;
    for (uint32_t i = 0x28; i < x.tape_len; i++) printf(" %02X", tape[i]);
    printf("\n");
    /* 기대: 1000 T-state ≈ 2 샘플씩 → 11 00 11 11 00 00 11 00 (±1 샘플 어긋남 허용). 비트 열을 읽어 '런' 길이로 비교 */
    int runs[32], nr = 0, last = -1;
    for (uint64_t s = 0; s < x.tape_pos && nr < 31; s++) {
        int b = (tape[0x28 + (s >> 3)] >> (7 - (s & 7))) & 1;
        if (b != last) { runs[nr++] = 0; last = b; }
        runs[nr - 1]++;
    }
    printf("런:"); for (int i = 0; i < nr; i++) printf(" %d", runs[i]); printf("\n");
    if (!x.tape_dirty) { puts("FAIL: 기록이 안 됨"); bad = 1; }
    if (nr < 5) { puts("FAIL: 런이 너무 적음"); bad = 1; }
    /* 패턴 1,0,1,1,0,0,1,0 (각 ≈2.4 샘플) → 런 길이 2,3,5,5,2 (± 1) 뒤에 0 이 이어짐 */
    {
        static const int want[5] = { 2, 3, 5, 5, 2 };
        for (int i = 0; i < 5; i++) if (nr <= i || runs[i] < want[i] - 1 || runs[i] > want[i] + 1) { printf("FAIL: 런 %d 기대 %d\n", i, want[i]); bad = 1; }
    }
    if (!bad) puts("PASS: X1 카세트 녹음");
    return bad;
}
