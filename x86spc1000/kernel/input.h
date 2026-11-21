/* 만든이: KimTaeWoo */
/* 도와준이: Lee.J.H */
/* x86spc - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/* input.h - PC 스캔 코드 바이트 → MSX 키 매트릭스 (플랫폼 독립, 호스트 시험 가능) */
#ifndef INPUT_H
#define INPUT_H
#include "keymap.h"
#include "../src/spcfront.h"

#define INPUT_OK      0
#define INPUT_DEFER   1     /* 이 바이트는 다음 프레임에 다시 넣을 것 */

typedef struct {
    KeyState ks;
    int e0, e1;
    uint64_t press_frame[256];
    uint64_t release_frame[256];
    uint64_t last_new_press;
    int8_t last_new_row;                /* 마지막으로 새로 누른 일반 키의 행 (-1 = 알 수 없음) */
    uint32_t last_new_reads;            /* 그 키를 누른 순간 그 행의 읽힌 횟수 */
    uint8_t release_pending[256];
    int8_t press_row[256];
    uint32_t press_reads[256];          /* 누른 순간 그 키 행의 읽힌 횟수 */
    uint32_t release_reads[256];        /* 뗀 순간 그 키 행의 읽힌 횟수 (다시 누르기 전에 뗀 상태가 한 번은 읽혔는지) */
    int spc;                            /* x86spc: 키 표를 만든 기계 종류 (m->spc_on 과 다르면 표를 다시 만듦) */
} Input;

void input_init(Input *in);
/* 스캔 코드 바이트 하나 처리 */
int  input_byte(Input *in, const SpcFront *m, uint8_t c);
/* 프레임 시작마다: 미뤄 둔 뗌 반영 후 키 매트릭스 갱신 */
void input_frame(Input *in, SpcFront *m);
#endif
