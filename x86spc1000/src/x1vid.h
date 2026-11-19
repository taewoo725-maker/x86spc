/* 만든이: KimTaeWoo */
/* x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/*
 * x1vid.h - X1 / X1 turbo 화면 (HD6845 텍스트 + 속성 + PCG + 그래픽 3면 + 팔레트 + 우선순위). docs/10_X1코어.md
 * 640 x 400 32비트(0x00RRGGBB) 프레임버퍼 (200줄 모드는 줄을 두 번 그림, 40열 모드는 가로 두 배).
 */
#ifndef X1_VID_H
#define X1_VID_H

#include <stdint.h>

#include "x1.h"

#define X1_FB_W 640
#define X1_FB_H 400

void x1_render(const X1 *x, uint32_t *fb);
void x1_render_line(const X1 *x, int y, uint32_t *line);       /* 화면 한 줄 (y = 0~399) */

#endif
