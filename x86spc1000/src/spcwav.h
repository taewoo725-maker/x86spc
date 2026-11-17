/* 만든이: KimTaeWoo */
/* x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/*
 * spcwav.h - 카세트 녹음(WAV) → 테이프 비트열(.tap 꼴: 바이트 하나 = 비트 하나 '0'/'1') 변환
 *   SPC-1000 카세트는 비트마다 "낮음+높음" 한 주기: 0 = 약 462 µs, 1 = 약 882 µs, 높음은 그 절반쯤 (docs 02 §16).
 *   WAV 는 PCM 8·16비트, 모노·스테레오(왼쪽만 씀), 아무 표본 속도. 높음 구간 폭으로 0/1 을 가름 (0 약 226 µs, 1 약 436 µs, 경계 330 µs).
 *   120 µs 보다 짧거나 800 µs 보다 긴 펄스(잡음·무음)는 비트로 세지 않음.
 */
#ifndef SPCWAV_H
#define SPCWAV_H
#include <stdint.h>

int      spcwav_is(const uint8_t *d, uint32_t n);                                    /* RIFF/WAVE 머리가 있고 PCM 8/16비트면 1 */
/* 변환해서 out 에 '0'/'1' 을 씀. 돌려줌: 비트 수 (0 = 못 읽음) */
uint32_t spcwav_to_tap(const uint8_t *wav, uint32_t n, uint8_t *out, uint32_t max);
#endif
