/* 만든이: KimTaeWoo */
/* x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/* x1vid.c - X1 화면 그리기. 설명은 x1vid.h 와 docs/10_X1코어.md
 *
 *   - 글자 RAM: 속성 avram[주소], 글자 코드 tvram[주소], 주소 = (R12:R13 시작 + 행*열수 + 열) & 0x7FF
 *   - 속성: bit0 파랑 bit1 빨강 bit2 초록(글자색), bit3 반전, bit4 깜박임(아직 항상 보임), bit5 PCG, bit6 세로 두 배(짝수 행 윗반·홀수 행 아랫반), bit7 가로 두 배
 *   - ANK 글꼴: ank8.rom 256 x 8줄 (1 = 잉크). PCG: 3면(B,R,G)의 색 번호 = G<<2|R<<1|B, 0 이면 투명
 *   - 그래픽: 청 0x4000·적 0x8000·녹 0xC000 (각 16 KB), 한 칸(글자 위치) 주소 + (줄 & 7) * 0x800 의 한 바이트가 가로 8점
 *     색 번호 g = G<<2|R<<1|B → 팔레트 레지스터(B 1000, R 1100, G 1200)의 bit g 가 그 색의 B·R·G 켜짐
 *   - 우선순위 레지스터(1300): 그래픽 색 번호 g 의 bit 가 서 있으면 그래픽이 글자 위
 */
#include "x1vid.h"

static const uint32_t kPen[8] = {
    0x000000, 0x0000FF, 0xFF0000, 0xFF00FF, 0x00FF00, 0x00FFFF, 0xFFFF00, 0xFFFFFF,   /* 0 검정 1 파랑 2 빨강 3 마젠타 4 초록 5 시안 6 노랑 7 흰색 */
};

void x1_render_line(const X1 *x, int y, uint32_t *line)
{
    int cols = x->crtc[1] ? x->crtc[1] : 80;
    int rows = x->crtc[6] ? x->crtc[6] : 25;
    if (cols > 80) cols = 80;
    int ch = x->crtc[9] + 1; if (ch < 1) ch = 8;                 /* 문자 높이(줄) */
    int start = ((x->crtc[12] << 8) | x->crtc[13]) & 0x7FF;
    int xscale = cols <= 40 ? 2 : 1;                             /* 40열이면 가로 두 배 */
    int ph = rows * ch;                                          /* 표시 높이(원래 줄) */
    int ydbl = ph <= 200 ? 2 : 1;                                /* 200줄이면 세로 두 배 */
    uint8_t pt[8];                                               /* 그래픽 색 번호 → 색(0~7, B bit0 R bit1 G bit2) */
    int pal_on = (x->pal[0] | x->pal[1] | x->pal[2]) != 0;
    for (int j = 0; j < 8; j++)
        pt[j] = pal_on ? (uint8_t)(((x->pal[0] >> j) & 1) | (((x->pal[1] >> j) & 1) << 1) | (((x->pal[2] >> j) & 1) << 2)) : (uint8_t)j;

    if (y < 0 || y >= X1_FB_H) return;
    int sy = y / ydbl;
    if (sy >= ph) { for (int i = 0; i < X1_FB_W; i++) line[i] = 0; return; }
    int row = sy / ch, ra = sy % ch;
    int fl = ra < 8 ? ra : 7;                                    /* 글꼴 줄 (8줄 글꼴) */
    int px = 0;
    int skip = 0;                                                /* 가로 두 배 글자의 둘째 칸 */
    const uint8_t *gb = x->gram[(x->scrn >> 3) & 1][0], *gr = x->gram[(x->scrn >> 3) & 1][1], *gg = x->gram[(x->scrn >> 3) & 1][2];
    for (int col = 0; col < cols; col++) {
        int pos = (start + row * cols + col) & 0x7FF;
        uint8_t attr = x->avram[pos], code = x->tvram[pos];
        int fg = attr & 7, inv = (attr >> 3) & 1, wide = (attr >> 7) & 1;
        int goff = (pos + (ra & 7) * 0x800) & 0x3FFF;
        uint8_t bb = gb[goff], rr = gr[goff], gn = gg[goff];
        int use_pcg = (attr & 0x20) != 0;
        uint8_t pcgv[8] = { 0 };
        uint8_t glyph = 0;
        int dh = (attr >> 6) & 1;                                /* 세로 두 배: 짝수 행 = 글자 윗반, 그 아래 홀수 행 = 아랫반 (각 줄을 두 번) */
        int cl = dh ? ((row & 1) * 4 + ra / 2) & 7 : fl;
        int pi = (code * 8 + cl) & 0x7FF;
        if (use_pcg) {
            for (int i = 0; i < 8; i++) {
                int m = 0x80 >> i;
                pcgv[i] = (uint8_t)(((x->pcg[2][pi] & m) ? 4 : 0) | ((x->pcg[1][pi] & m) ? 2 : 0) | ((x->pcg[0][pi] & m) ? 1 : 0));
            }
        } else glyph = x->ank8[pi];
        if (skip) { skip = 0; continue; }                        /* 가로 두 배 글자가 이 칸까지 차지함 */
        for (int i = 0; i < 8; i++) {
            int m = 0x80 >> i;
            int g = ((gn & m) ? 4 : 0) | ((rr & m) ? 2 : 0) | ((bb & m) ? 1 : 0);
            int tlit, tcol = fg;
            if (use_pcg) { tlit = pcgv[i] != 0; tcol = pcgv[i]; }
            else { tlit = (glyph & m) != 0; if (inv) tlit = !tlit; }
            if (inv && use_pcg) tlit = 1;
            int pen = (tlit && !((x->pri >> g) & 1)) ? tcol : pt[g];
            uint32_t rgb = kPen[pen & 7];
            int rep = xscale * (wide ? 2 : 1);
            for (int k = 0; k < rep; k++) if (px < X1_FB_W) line[px++] = rgb;
        }
        if (wide && col + 1 < cols) {                            /* 둘째 칸의 그래픽은 따로 그림 (글자 쪽은 첫 칸의 확대) */
            int pos2 = (pos + 1) & 0x7FF, goff2 = (pos2 + (ra & 7) * 0x800) & 0x3FFF;
            (void)goff2;
            skip = 1;
        }
    }
    for (; px < X1_FB_W; px++) line[px] = 0;
}

void x1_render(const X1 *x, uint32_t *fb)
{
    for (int y = 0; y < X1_FB_H; y++) x1_render_line(x, y, fb + (size_t)y * X1_FB_W);
}
