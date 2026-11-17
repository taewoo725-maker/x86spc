/* 만든이: KimTaeWoo */
/* 도와준이: Lee.J.H */
/* x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/*
 * mc6847.h - Motorola MC6847 VDG 렌더러 (SPC-1000, 문서 docs/02_설계서 §5.5·§18)
 *
 * 프레임 단위 렌더. 입력은 VRAM(8 KB)과 GMODE 레지스터, 출력은 320x240 0xAARRGGBB.
 *  - 텍스트 INTEXT=0: VDG 내부 폰트(64자 x 8행), 글리프 = 문자코드 & 0x3F
 *  - 텍스트 INTEXT=1: VRAM+0x1000 외부 폰트(문자코드 하위 7비트 x 16행)
 *  - 속성(VRAM+0x800): bit0 INV, bit1 CSS, bit2 AS, bit3 INTEXT
 *  - GMODE: bit7 CSS, bit5-4 페이지, bit3 A/G, bit2 GM0, bit1 GM1 (GM2 고정 = 1)
 * 칩 변종(MC6847 / S68047 / SPC-1500의 것)은 폰트·팔레트 데이터로 구분한다(구조체 필드).
 */
#ifndef SPC_MC6847_H
#define SPC_MC6847_H

#include <stddef.h>
#include <stdint.h>

#define MC6847_W 320            /* 256 + 좌우 보더 32 */
#define MC6847_H 240            /* 192 + 상하 보더 24 */
#define MC6847_ACTIVE_W 256
#define MC6847_ACTIVE_H 192
#define MC6847_BORDER_X ((MC6847_W - MC6847_ACTIVE_W) / 2)
#define MC6847_BORDER_Y ((MC6847_H - MC6847_ACTIVE_H) / 2)

typedef struct {
    uint8_t font[512];          /* 내부 문자 ROM 덤프 (64자 x 8행) */
    int font_loaded;
    int first_row;              /* 8행 글리프 중 글자가 시작하는 행 (MC6847.ROM = 1, S68047.ROM = 0) */
} Mc6847;

void mc6847_init(Mc6847 *v);
/* 512바이트 문자 ROM 읽기. 크기가 다르면 0, 성공 1 */
int mc6847_load_font(Mc6847 *v, const uint8_t *data, size_t size);
/* vram: 8192바이트. fb: MC6847_W * MC6847_H 개 */
void mc6847_render(const Mc6847 *v, const uint8_t *vram, uint8_t gmode, uint32_t *fb);

#endif
