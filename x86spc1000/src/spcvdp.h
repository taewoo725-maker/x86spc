/* 만든이: KimTaeWoo */
/* 도와준이: Lee.J.H */
/* x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/*
 * spcvdp.h - SPC-1000 VDP-UNIT (TMS9928A 확장 카드)
 *
 * 근거: MAME src/devices/bus/spc1000/vdp.cpp (BSD-3): TMS9928A, VRAM 16 KB, 확장 슬롯 주소 비트 11(0x800)이 켜졌을 때만 응답,
 *   홀수 오프셋 = 레지스터 포트(쓰기: 제어, 읽기: 상태), 짝수 오프셋 = VRAM 데이터 포트. VDP 인터럽트는 본체에 연결되지 않음(비어 있는 핸들러).
 * 칩은 x86MSX 의 VDP 코어(src/vdp.c, 종류 0 = TMS9918A)를 그대로 쓴다. 본체 줄 루프(spc.c)가 줄마다 vdp_tick 을 불러 그리고 F(수직 귀선) 플래그를 세운다.
 * 화면은 본체 MC6847 과 별개의 출력 — 어느 쪽을 프런트엔드로 보낼지는 spcbridge 가 정함.
 */
#ifndef SPC_VDP_H
#define SPC_VDP_H

#include "spc.h"
#include "vdp.h"

/* 카드를 꽂는다: VDP 를 TMS9918A 로 초기화하고 본체 확장 슬롯에 훅을 건다 */
void spcvdp_attach(Spc *s, VDP *v);
void spcvdp_reset(VDP *v);

#endif
