/* 만든이: KimTaeWoo */
/* x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/* spc1500vid.c - SPC-1500 화면 그리기. 설명은 spc1500vid.h 와 docs/08_SPC1500분석.md §5
 *
 * 근거: MAME spc1500.cpp(BSD-3)의 crtc_update_row 설명 + 폰트 ROM 극성은 ROM 으로 확인(0 = 잉크).
 *   - 글자 RAM = 속성(vram[0x0000+주소]) · 글자 코드(vram[0x1000+주소]), 주소 = (R12:R13 시작 + 행*열수 + 열) & 0x7FF
 *   - 문자 높이: CRTC R9 < 15 면 8줄(200줄, 줄 두 번 그림), 아니면 16줄(400줄)
 *   - 영문: 16줄 = ss150 의 0x1000 + 코드*16 + 줄, 8줄 = (속성 bit6 ? 0x800 : 0) + 코드*16 + 줄 (MAME 와 같게; 글자 8줄만 쓰고 간격 16)
 *   - 한글(16줄 모드): 코드 bit7 = 두 칸짜리 글자의 첫 바이트. h1 = (a>>2)&31, h2 = ((a<<3)|(b>>5))&31, h3 = b&31.
 *     초성 0x2000+h1*32+(cho[h2]+(h3!=0)-1)*1024, 중성 0x4000+h2*32+(h3!=0)*1024, 종성 0x6000+h3*32+(jong[h2]-1)*1024
 *     (+ 줄 n 의 16비트 = font[base+n]<<8 | font[base+n+16]), 셋을 AND (잉크 = 0 의 합집합). 코드 0xFA = 종성 ROM 직접(0x6000+b*32).
 *   - 그래픽: 청 0x4000·적 0x8000·녹 0xC000 (각 16 KB), 칸 주소 + (줄 & 7) * 0x800 의 한 바이트가 가로 8점. 색 = G<<2|R<<1|B
 *   - 팔레트 레지스터 3개 → 변환표(항목 j = 각 레지스터의 bit j 를 B·R·G 로), 전부 0 이면 안 씀
 *   - 우선순위: 그래픽 색 번호 g 에 대해 prio 의 bit g 가 서 있으면 그래픽이 글자 위, 아니면 글자(켜진 점)가 위
 *   - PCG: 속성 bit5 면 pcg 3면에서 코드*(8 또는 16줄) + 줄 로 8점 색(0 이면 꺼짐, 7 이면 글자색)
 */
#include "spc1500vid.h"

static const uint32_t kPen[8] = {
    0x000000, 0x0000FF, 0xFF0000, 0xFF00FF, 0x00FF00, 0x00FFFF, 0xFFFF00, 0xFFFFFF,   /* 0 검정 1 파랑 2 빨강 3 마젠타 4 초록 5 시안 6 노랑 7 흰색 */
};
static const uint8_t kCho[30] = { 1,1,1,1,1,1,1,1,0,0,1,1,1,3,5,5,0,0,5,3,3,5,5,5,0,0,3,3,5,1 };
static const uint8_t kJong[30] = { 0,0,0,1,1,1,1,1,0,0,1,1,1,2,2,2,0,0,2,2,2,2,2,2,0,0,2,2,1,1 };

static uint16_t hangul_row(const uint8_t *font, int a, int b, int n)
{
    int h1 = (a >> 2) & 0x1F, h2 = ((a << 3) | (b >> 5)) & 0x1F, h3 = b & 0x1F;
    int c = h2 < 30 ? kCho[h2] : 0, j = h2 < 30 ? kJong[h2] : 0;
    uint32_t oi = 0x2000u + (uint32_t)h1 * 32 + (uint32_t)(c + (h3 != 0) - 1) * 1024 + (uint32_t)n;
    uint32_t om = 0x4000u + (uint32_t)h2 * 32 + (uint32_t)(h3 != 0) * 1024 + (uint32_t)n;
    uint32_t of = 0x6000u + (uint32_t)h3 * 32 + (uint32_t)(j - 1) * 1024 + (uint32_t)n;     /* j == 0 이면 아래 범위 검사에서 비움 */
    uint16_t v = 0xFFFF;
    if (oi + 16 < 0x8000) v &= (uint16_t)((font[oi] << 8) | font[oi + 16]);
    if (om + 16 < 0x8000) v &= (uint16_t)((font[om] << 8) | font[om + 16]);
    if (j > 0 && of + 16 < 0x8000) v &= (uint16_t)((font[of] << 8) | font[of + 16]);
    return v;
}

void spc15_render_line(const Spc15 *s, int y, uint32_t *line)
{
    int cols = s->crtc[1] ? s->crtc[1] : 80;
    int rows = s->crtc[6] ? s->crtc[6] : 25;
    if (cols > 80) cols = 80;
    int ch = s->crtc[9] < 15 ? 8 : 16;                          /* 문자 높이(줄) */
    int start = ((s->crtc[12] << 8) | s->crtc[13]) & 0x7FF;
    int xscale = cols <= 40 ? 2 : 1;                            /* 40열이면 가로 두 배 */
    int pw = cols * 8 * xscale;                                 /* 표시 폭(점) */
    int ph = rows * ch;                                         /* 표시 높이(원래 줄) */
    int ydbl = ph <= 200 ? 2 : 1;                               /* 200줄이면 세로 두 배 */

    uint8_t pt[8];                                              /* 팔레트 변환표 */
    int ln400 = ch == 16 && s->crtc[4] > 20;                    /* 400줄 모드: 팔레트 우회 (MAME spc1500.cpp ln400 — R4>20) */
    int pal_on = !ln400 && (s->pal[0] | s->pal[1] | s->pal[2]) != 0;
    for (int j = 0; j < 8; j++)
        pt[j] = pal_on ? (uint8_t)(((s->pal[0] >> j) & 1) | (((s->pal[1] >> j) & 1) << 1) | (((s->pal[2] >> j) & 1) << 2)) : (uint8_t)j;

    const uint8_t *vattr = s->vram;                             /* 속성: I/O 0x2000~ */
    const uint8_t *vchar = s->vram + 0x1000;                    /* 글자: I/O 0x3000~ */
    const uint8_t *gb = s->vram + 0x2000, *gr = s->vram + 0x6000, *gg = s->vram + 0xA000;

    if (y < 0 || y >= S15_FB_H) return;
    {
        int sy = y / ydbl;                                      /* 원래 줄 */
        if (sy >= ph) { for (int x = 0; x < S15_FB_W; x++) line[x] = 0; return; }
        int row = sy / ch, ra = sy % ch;
        int gl = ra;                                            /* 그래픽 줄 (8줄 모드. 16줄 모드는 아래 goff 에서 따로) */
        int x = 0;
        for (int col = 0; col < cols; col++) {
            int pos = (start + row * cols + col) & 0x7FF;
            uint8_t attr = vattr[pos], code = vchar[pos];
            int fg = attr & 7, inv = (attr >> 3) & 1;
            uint16_t ink = 0; int width = 8;                    /* ink: 켜진 점 (위 비트가 왼쪽) */
            uint8_t pcgv[8]; int use_pcg = 0;
            if ((attr & 0x20)) {                                /* PCG */
                int pi = (code * ch + ra) & 0x7FF;                  /* PCG 주소 = 코드 × 줄 수(8·16) + 줄 (ROM YCGSET 이 줄 수만큼 오름차순으로 씀) */
                use_pcg = 1;
                for (int i = 0; i < 8; i++) {
                    int m = 0x80 >> i;
                    int v = ((s->pcg[2][pi] & m) ? 4 : 0) | ((s->pcg[1][pi] & m) ? 2 : 0) | ((s->pcg[0][pi] & m) ? 1 : 0);
                    pcgv[i] = (uint8_t)v;
                }
            } else if (ch == 16 && (code & 0x80)) {             /* 한글: 두 칸 */
                int b = vchar[(pos + 1) & 0x7FF];
                uint16_t v;
                if (code == 0xFA) v = (uint16_t)((s->font[0x6000 + b * 32 + ra] << 8) | s->font[0x6000 + b * 32 + ra + 16]);
                else v = hangul_row(s->font, code, b, ra);
                ink = (uint16_t)((~v) ^ (inv ? 0xFFFF : 0));
                width = 16;
            } else if (ch == 16) {
                uint8_t f = s->font[0x1000 + code * 16 + ra];
                ink = (uint16_t)(((uint8_t)(~f) ^ (inv ? 0xFF : 0)) << 8);
            } else {
                uint8_t f = s->font[(attr & 0x40 ? 0x800 : 0) + code * 16 + ra];
                ink = (uint16_t)(((uint8_t)(~f) ^ (inv ? 0xFF : 0)) << 8);
            }
            for (int cell = 0; cell < width / 8; cell++) {      /* 한글이면 두 칸을 이어서 */
                int p2 = (pos + cell) & 0x7FF;
                /* 그래픽 주소: 8줄 모드 = 칸 + 줄*0x800. 16줄 모드 = 칸 + (줄&7)*0x800 + (줄>>3)*0x400 — BASIC 이 LINE 으로 쓴 주소로 확인(y=0→0x4000, 8→0x4400, 16→0x4050) */
                int goff = ch == 16 ? p2 + (ra & 7) * 0x800 + (ra >> 3) * 0x400 : p2 + gl * 0x800;
                uint8_t bb = gb[goff & 0x3FFF], rr = gr[goff & 0x3FFF], ggn = gg[goff & 0x3FFF];
                for (int i = 0; i < 8; i++) {
                    int m = 0x80 >> i;
                    int g = ((ggn & m) ? 4 : 0) | ((rr & m) ? 2 : 0) | ((bb & m) ? 1 : 0);   /* 그래픽 색 번호 */
                    int tcol = fg, tlit;
                    if (use_pcg) { tlit = pcgv[i] != 0; tcol = pcgv[i] == 7 ? fg : pcgv[i]; }
                    else tlit = (ink >> (15 - (cell * 8 + i))) & 1;
                    int pen;
                    if (tlit && !((s->prio >> g) & 1)) pen = tcol; else pen = g;
                    uint32_t rgb = kPen[pt[pen & 7] & 7];
                    for (int k = 0; k < xscale; k++) if (x < S15_FB_W) line[x++] = rgb;
                }
            }
            if (width == 16) col++;                             /* 두 번째 칸은 이미 그림 */
        }
        for (; x < S15_FB_W; x++) line[x] = 0;
    }
    (void)pw;
}

void spc15_render(const Spc15 *s, uint32_t *fb)
{
    for (int y = 0; y < S15_FB_H; y++) spc15_render_line(s, y, fb + (size_t)y * S15_FB_W);
}
