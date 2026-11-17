/* 만든이: KimTaeWoo */
/* x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/*
 * spc1500key.h - SPC-1500 키보드 매트릭스 (docs/08_SPC1500분석.md §6.7)
 * 행 0~9 × 비트 0~7, 눌림 = 1. 글자·기호·F1~F5·Shift·한글은 BASIC 프롬프트에서 모든 키를 눌러 보고 확정했고,
 * Ctrl·Break·Graph·커서키·Esc·Tab·Caps 는 MAME 표의 순서(비트 오름차순)를 따른 추정이다.
 */
#ifndef SPC1500_KEY_H
#define SPC1500_KEY_H

#include <stdint.h>

#define S15_SHIFT_ROW 0
#define S15_SHIFT_BIT 1
#define S15_HANGUL_ROW 9
#define S15_HANGUL_BIT 0

typedef struct { uint8_t row, bit, shift; } S15Key;

/* ASCII 글자 하나를 누르는 키(와 Shift 필요 여부). '\n'·'\r' = Return, ' ' = Space, '\b' = Backspace. 못 만들면 0 */
int spc15_ascii_key(int ch, S15Key *k);

/* (행, 비트) 키의 이름 ("A", "F1", "Return", "Shift" ...). 키가 없는 자리는 0 */
const char *spc15_key_name(int row, int bit);

#endif
