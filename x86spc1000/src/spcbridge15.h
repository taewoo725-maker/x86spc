/* 만든이: KimTaeWoo */
/* x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/*
 * spcbridge15.h - SPC-1500 머신(src/spc1500.c)을 프런트엔드(SpcFront)에 붙이는 다리 (docs/08_SPC1500분석.md).
 * SPC-1000 다리(spcbridge.c)가 기계 종류에 따라 이쪽으로 넘긴다. 화면은 256x212 팔레트 틀(VDP)에 안 들어가므로
 * 프런트엔드가 줄 단위로 640x400 RGB 를 가져가 그린다 (s15b_row).
 */
#ifndef SPC_BRIDGE15_H
#define SPC_BRIDGE15_H

#include "spcfront.h"

/* DIP 스위치 (s15b_setup 전에 부름): 80열(0 = 40열), 한국어(0 = 영어), 세로 400줄(0 = 200줄 — BASIC 그래픽은 200줄에서 씀) */
void s15b_dip(int col80, int korean, int vres400);
int  s15b_dip_set(int col80, int korean, int vres400);   /* 프런트엔드 스위치가 바뀌었으면 DIP 갱신 후 1 (SPC-1500 이 켜져 있을 때) */

/* ROM(IPL 32 KB, BASIC 32 KB, 글꼴 32 KB = ss150~153 이어 붙임)으로 SPC-1500 을 켠다. 성공 1 */
int  s15b_setup(SpcFront *m, const uint8_t *ipl, const uint8_t *basic, const uint8_t *font);
void s15b_off(void);                          /* SPC-1000 으로 바뀔 때 */
int  s15b_on(void);                           /* 지금 기계가 SPC-1500 */
void s15b_reset(SpcFront *m);
void s15b_tape_insert(SpcFront *m);              /* 프런트엔드가 테이프를 꽂았거나 뺌 (m->tape·tape_size 를 읽음) */
void s15b_run_frame(SpcFront *m);
void s15b_row(int y, uint32_t *line640);      /* 화면 줄 하나(0~399, 0x00RRGGBB 640개) */
uint32_t s15b_frame_id(void);                 /* 프레임이 돌 때마다 늘어남 (화면 다시 그릴지 판단) */

/* SD-1500A 디스크 카드 (프로필 DiskCard=1). 드라이브 d = 0 A, 1 B */
void s15b_kanji(const uint8_t *data);        /* X1 한자 ROM 장치 (선택, 128 KB 이미지. 0 = 없음) */
void s15b_fdd_setup(void);
int  s15b_fdd_present(void);
int  s15b_disk_insert(int d, uint8_t *data, uint32_t size, int wp);
int  s15b_disk_insert_d88(int d, uint8_t *data, uint32_t size);
void s15b_disk_eject(int d);
int  s15b_disk_dirty(int d);
void s15b_disk_clean(int d);
int  s15b_fdd_busy(void);
int  s15b_fdd_st_get(const void **p, uint32_t *n);
int  s15b_fdd_st_put(const uint8_t *p, uint32_t n);
void s15b_fdd_missing(void);

/* 상태 저장 (which 0 = 본체, 1 = 디스크 카드) */
int  s15b_st_get(const void **p, uint32_t *n);
int  s15b_st_put(SpcFront *m, const uint8_t *p, uint32_t n);
uint32_t s15b_st_ver(void);

#endif
