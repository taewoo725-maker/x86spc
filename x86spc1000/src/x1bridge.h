/* 만든이: KimTaeWoo */
/* x86spc - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/*
 * x1bridge.h - X1 / X1 turbo 머신(src/x1.c)을 프런트엔드(SpcFront)에 붙이는 다리 (docs/10_X1코어.md).
 * SPC-1500 다리(spcbridge15.c)와 같은 모양. 화면은 640x400 RGB 를 줄 단위로(x1b_row), 키는 SPC-1500 과 같은 가상 매트릭스
 * (행 0~9)에 숫자패드용 행 10·11 을 더한 것을 매 프레임 읽어 X1 키 코드로 바꾼다. 디스크 드라이브는 4 대 중 A·B 두 대만 연결.
 */
#ifndef X1_BRIDGE_H
#define X1_BRIDGE_H

#include "spcfront.h"

/* ROM(ipl.rom 4 KB 또는 32 KB, ank8.rom 2 KB, ank16.rom 4 KB)으로 X1(model 0) 또는 X1 turbo(model 1)를 켠다. 성공 1. ank 가 0 이면 비워 둠 */
int  x1b_kanji(int which, const uint8_t *d, uint32_t n);                 /* turbo 한자 ROM: which 3 = kanji1 … 6 = kanji4 (각 32768 바이트), x1b_setup 뒤에 */
int  x1b_setup(SpcFront *m, int model, const uint8_t *ipl, uint32_t ipl_n, const uint8_t *ank8, uint32_t a8_n, const uint8_t *ank16, uint32_t a16_n);
void x1b_off(void);
int  x1b_on(void);
int  x1b_model(void);
void x1b_reset(SpcFront *m);
void x1b_tape_insert(SpcFront *m);
/* WAV(PCM 8·16비트, 아무 표본 속도) → X1 .tap('TAPE' 머리 + 8000 Hz 1비트 파형)을 out 에 만듦. 돌려줌: 바이트 수 (0 = 못 읽음) */
uint32_t x1b_wav_to_tap(const uint8_t *wav, uint32_t n, uint8_t *out, uint32_t max);
void x1b_run_frame(SpcFront *m);
void x1b_row(int y, uint32_t *line640);
uint32_t x1b_frame_id(void);

int  x1b_fdd_present(void);
/* 디스크: raw = 256 B x 16 섹터 2D/2DD 원시 이미지(읽기 전용으로 D88 로 바꿔 넣음), d88 = 파일 그대로(쓰면 같은 버퍼가 바뀜) */
int  x1b_disk_insert(int d, uint8_t *data, uint32_t size, int wp);
int  x1b_disk_insert_d88(int d, uint8_t *data, uint32_t size);
int  x1b_is_d88(const uint8_t *data, uint32_t size);      /* D88 머리의 디스크 크기가 파일 크기와 같은가 */
void x1b_disk_eject(int d);
int  x1b_disk_dirty(int d);
void x1b_disk_clean(int d);
int  x1b_fdd_busy(void);

int  x1b_st_get(const void **p, uint32_t *n);
int  x1b_st_put(SpcFront *m, const uint8_t *p, uint32_t n);
uint32_t x1b_st_ver(void);

#endif
