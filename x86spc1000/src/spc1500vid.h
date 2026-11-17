/* 만든이: KimTaeWoo */
/* x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/*
 * spc1500vid.h - SPC-1500 화면 (MC6845 CRTC 텍스트 + 한글 합성 + 그래픽 3면 + PCG + 팔레트). docs/08_SPC1500분석.md §5
 * 640 x 400 32비트(0x00RRGGBB) 프레임버퍼를 한 번에 그린다 (줄 단위 갱신은 아직 없음 — 프레임 끝의 상태로 그림).
 */
#ifndef SPC1500_VID_H
#define SPC1500_VID_H

#include <stdint.h>

#include "spc1500.h"

#define S15_FB_W 640
#define S15_FB_H 400

void spc15_render(const Spc15 *s, uint32_t *fb);
/* 화면 한 줄(y = 0~399)만 그림: line 은 640 개. 프런트엔드가 출력 행마다 필요한 줄만 그릴 때 씀 (1 MB 프레임버퍼를 안 두려고) */
void spc15_render_line(const Spc15 *s, int y, uint32_t *line);

#endif
