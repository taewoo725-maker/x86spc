/* 만든이: KimTaeWoo */
/* 도와준이: Lee.J.H */
/* x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/* mc6847.c - MC6847 VDG 렌더러. 팔레트·모드 규칙은 MAME mc6847.cpp(BSD-3) 기준 (docs/02_설계서 §18) */
#include "mc6847.h"

#define RGB(r, g, b) (0xFF000000u | ((uint32_t)(r) << 16) | ((uint32_t)(g) << 8) | (uint32_t)(b))

enum {
    C_GREEN, C_YELLOW, C_BLUE, C_RED, C_BUFF, C_CYAN, C_MAGENTA, C_ORANGE, C_BLACK
};
static const uint32_t kPal[9] = {
    RGB(0x30, 0xD2, 0x00), RGB(0xC1, 0xE5, 0x00), RGB(0x4C, 0x3A, 0xB4), RGB(0x9A, 0x32, 0x36),
    RGB(0xBF, 0xC8, 0xAD), RGB(0x41, 0xAF, 0x71), RGB(0xC8, 0x4E, 0xF0), RGB(0xD4, 0x7F, 0x00),
    RGB(0x26, 0x30, 0x16),
};
static const uint32_t kTextBg[2] = { RGB(0x00, 0x7C, 0x00), RGB(0x6B, 0x27, 0x00) };   /* CSS 0 / 1 */
static const uint32_t kTextFg[2] = { RGB(0x30, 0xD2, 0x00), RGB(0xFF, 0xB7, 0x00) };
static const int kSetA[4] = { C_GREEN, C_YELLOW, C_BLUE, C_RED };      /* CSS=0 */
static const int kSetB[4] = { C_BUFF, C_CYAN, C_MAGENTA, C_ORANGE };   /* CSS=1 */

static inline void put(uint32_t *fb, int x, int y, uint32_t c)
{
    fb[(y + MC6847_BORDER_Y) * MC6847_W + (x + MC6847_BORDER_X)] = c;
}

void mc6847_init(Mc6847 *v)
{
    for (int i = 0; i < 512; i++) v->font[i] = 0;
    v->font_loaded = 0;
    v->first_row = 0;
}

int mc6847_load_font(Mc6847 *v, const uint8_t *data, size_t size)
{
    if (size != 512) return 0;
    for (size_t i = 0; i < 512; i++) v->font[i] = data[i];
    /* 'A'(인덱스 1)의 0행이 비고 7행에 글자가 있으면 MC6847.ROM 형식 (글자가 1행부터) */
    v->first_row = (v->font[8] == 0 && v->font[8 + 7] != 0) ? 1 : 0;
    v->font_loaded = 1;
    return 1;
}

static void render_text(const Mc6847 *v, const uint8_t *vram, uint8_t gmode, uint32_t *fb)
{
    const int page = ((gmode >> 4) & 3) * 0x200;
    for (int row = 0; row < 16; row++) {
        for (int col = 0; col < 32; col++) {
            const int off = row * 32 + col;
            const uint8_t ch = vram[(page + off) & 0x1FFF];
            const uint8_t attr = vram[(page + off + 0x800) & 0x1FFF];
            const int inv = attr & 1, css = (attr >> 1) & 1, as = (attr >> 2) & 1, intext = (attr >> 3) & 1;
            for (int line = 0; line < 12; line++) {
                for (int px = 0; px < 8; px++) {
                    uint32_t c;
                    if (!as) {
                        uint8_t bits = 0;
                        if (intext)
                            bits = vram[(0x1000 + (ch & 0x7F) * 16 + line) & 0x1FFF];   /* 외부 폰트 */
                        else if (v->font_loaded && line >= 3 && line < 10)
                            bits = v->font[(ch & 0x3F) * 8 + v->first_row + (line - 3)]; /* 내부 폰트: 12행 셀의 3~9행 */
                        int on = (bits >> (7 - px)) & 1;
                        if (inv) on = !on;
                        c = on ? kTextFg[css] : kTextBg[css];
                    } else if (!intext) {
                        /* 세미그래픽 4: 2x2 블록, 색 = 데이터 bit6-4 (CSS 무관) */
                        int top = line < 6, left = px < 4;
                        int bit = top ? (left ? 3 : 2) : (left ? 1 : 0);
                        c = ((ch >> bit) & 1) ? kPal[(ch >> 4) & 7] : kPal[C_BLACK];
                    } else {
                        /* 세미그래픽 6: 2x3 블록, 색 = base + 데이터 bit7-6 */
                        int slice = line / 4;     /* 0 위, 1 중간, 2 아래 */
                        int bit = (2 - slice) * 2 + (px < 4 ? 1 : 0);
                        const int *set = css ? kSetB : kSetA;
                        c = ((ch >> bit) & 1) ? kPal[set[(ch >> 6) & 3]] : kPal[C_BLACK];
                    }
                    put(fb, col * 8 + px, row * 12 + line, c);
                }
            }
        }
    }
}

static void render_graphics(const uint8_t *vram, uint8_t gmode, uint32_t *fb)
{
    /* GM2 고정 = 1, GM1 = gmode bit1, GM0 = gmode bit2 : 100 CG3 128x96x4, 101 RG3 128x192x2, 110 CG6 128x192x4, 111 RG6 256x192x2 */
    const int gm1 = (gmode >> 1) & 1, gm0 = (gmode >> 2) & 1;
    const int css = (gmode >> 7) & 1;
    const int *set = css ? kSetB : kSetA;
    const uint32_t fg2 = css ? kPal[C_BUFF] : kPal[C_GREEN];
    const int mode = (gm1 << 1) | gm0;
    int wpix, hpix, bpp;
    switch (mode) {
    case 0:  wpix = 128; hpix = 96;  bpp = 2; break;
    case 1:  wpix = 128; hpix = 192; bpp = 1; break;
    case 2:  wpix = 128; hpix = 192; bpp = 2; break;
    default: wpix = 256; hpix = 192; bpp = 1; break;
    }
    const int bytes_per_row = wpix * bpp / 8;
    for (int y = 0; y < MC6847_ACTIVE_H; y++) {
        int sy = y * hpix / MC6847_ACTIVE_H;
        for (int x = 0; x < MC6847_ACTIVE_W; x++) {
            int sx = x * wpix / MC6847_ACTIVE_W;
            uint8_t b = vram[(sy * bytes_per_row + (sx * bpp) / 8) & 0x1FFF];
            uint32_t c;
            if (bpp == 2) c = kPal[set[(b >> (6 - (sx & 3) * 2)) & 3]];
            else c = ((b >> (7 - (sx & 7))) & 1) ? fg2 : kPal[C_BLACK];
            put(fb, x, y, c);
        }
    }
}

void mc6847_render(const Mc6847 *v, const uint8_t *vram, uint8_t gmode, uint32_t *fb)
{
    const int ag = (gmode >> 3) & 1;
    /* 보더: 그래픽 = CSS 따라 Green/Buff, 텍스트 = Black (§18.2) */
    const uint32_t border = ag ? (((gmode >> 7) & 1) ? kPal[C_BUFF] : kPal[C_GREEN]) : kPal[C_BLACK];
    for (int i = 0; i < MC6847_W * MC6847_H; i++) fb[i] = border;
    if (ag) render_graphics(vram, gmode, fb);
    else render_text(v, vram, gmode, fb);
}
