/* 만든이: KimTaeWoo */
/* x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/*
 * d88.h - D88 디스크 이미지 → 원시 섹터 이미지 (SPC-1000 FDD 카드용, docs/04 §6.5)
 *   원시 섹터 이미지: 트랙(= 실린더*2 + 면) 순, 트랙 안은 섹터 R 순, 섹터 256 B × 16 (카드 이미지와 같은 모양)
 */
#ifndef SPC_D88_H
#define SPC_D88_H

#include <stdint.h>

/* 지원: 섹터 256 B(N=1), R 1~16. 없는 섹터는 0 으로 채움. 트랙 수가 40 넘으면 짝수로 올림(양면 모양이 정수 실린더가 되게).
 * in·out 은 겹치면 안 됨. 성공 1 과 *outn(바이트 수). 모양이 다르거나 깨졌으면 0 (out 은 못 믿음) */
int d88_to_raw(const uint8_t *in, uint32_t n, uint8_t *out, uint32_t cap, uint32_t *outn);

#endif
