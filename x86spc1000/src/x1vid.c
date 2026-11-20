/* 만든이: KimTaeWoo */
/* x86spc - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/* x1vid.c - X1 화면 그리기. 설명은 x1vid.h 와 docs/10_X1코어.md
 *
 *   - 글자 RAM: 속성 avram[주소], 글자 코드 tvram[주소], 주소 = (R12:R13 시작 + 행*열수 + 열) & 0x7FF
 *   - 속성: bit0 파랑 bit1 빨강 bit2 초록(글자색), bit3 반전, bit4 깜박임(frame_count bit4 가 서면 글자만 사라짐), bit5 PCG, bit6 세로 두 배(짝수 행 윗반·홀수 행 아랫반), bit7 가로 두 배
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
    int use16 = ch > 8 && (x->roms_loaded & 4);                  /* 400줄(문자 16줄)은 8x16 글꼴 ROM, 없으면 8줄 글꼴을 두 배로 */
    int blink_off = (x->frame_count >> 4) & 1;                   /* 깜박임(속성 bit4): 이 값이 1 인 동안 글자가 사라짐 */
    const uint8_t *gb = x->gram[(x->scrn >> 3) & 1][0], *gr = x->gram[(x->scrn >> 3) & 1][1], *gg = x->gram[(x->scrn >> 3) & 1][2];
    int gl = (ra * 8 / ch) & 7;                                  /* 그래픽은 200줄: 문자 높이가 16줄이면 그래픽 한 줄을 두 줄에 걸쳐 (전에는 0~7 을 두 번 반복해 빗살무늬가 됐음) */
    uint8_t pattr = 0, pcode = 0;                                /* 앞 칸(가로 두 배 글자의 둘째 칸이 이어받음) */
    int second = 0;
    for (int col = 0; col < cols; col++) {
        int pos = (start + row * cols + col) & 0x7FF;
        uint8_t attr = x->avram[pos], code = x->tvram[pos];
        if (second) { attr = pattr; code = pcode; }              /* 둘째 칸: 글자·속성은 첫 칸 것, 그래픽만 이 칸 것 */
        int fg = attr & 7, inv = (attr >> 3) & 1, wide = (attr >> 7) & 1;
        int goff = (pos + gl * 0x800) & 0x3FFF;                  /* 그래픽은 칸마다 따로 (가로 두 배 아님) */
        uint8_t bb = gb[goff], rr = gr[goff], gn = gg[goff];
        int use_pcg = (attr & 0x20) != 0;
        int hide = (attr & 0x10) && blink_off;
        int dh = (attr >> 6) & 1;                                /* 세로 두 배: 짝수 행 = 글자 윗반, 그 아래 홀수 행 = 아랫반 (각 줄을 두 번) */
        int cl = dh ? ((row & 1) * 4 + ra / 2) & 7 : fl;
        int pi = (code * 8 + cl) & 0x7FF;
        uint8_t glyph = 0;
        int kj = x->model == X1_MODEL_TURBO && (x->kvram[pos] & 0x80) && (x->roms_loaded & 0xF00) == 0xF00;   /* turbo 한자 칸: kvram bit7 = 한자, bit6 = 오른쪽 칸, 하위 4비트 + tvram = 12비트 글자 번호 */
        if (kj) {
            uint8_t kv = x->kvram[pos];
            glyph = x->kanji[(((code | (kv << 8)) & 0xFFF) * 32 + ((kv & 0x40) ? 16 : 0) + (ch >= 16 ? (ra & 15) : ((ra * 2) & 15))) & 0x1FFFF];
        } else
        if (!use_pcg) {
            if (use16 && !dh) glyph = x->ank16[(code * 16 + (ra & 15)) & 0xFFF];
            else if (use16) glyph = x->ank16[(code * 16 + ((row & 1) * 8 + ra / 2) % 16) & 0xFFF];
            else if (ch > 8) glyph = x->ank8[(code * 8 + (dh ? cl : (ra / 2) & 7)) & 0x7FF];
            else glyph = x->ank8[pi];
        }
        for (int i = 0; i < 8; i++) {
            int m = 0x80 >> i;
            int g = ((gn & m) ? 4 : 0) | ((rr & m) ? 2 : 0) | ((bb & m) ? 1 : 0);
            int gi = wide ? (second ? 4 : 0) + i / 2 : i;        /* 글자 쪽 가로 위치: 가로 두 배면 두 칸에 걸쳐 절반씩 */
            int tm = 0x80 >> gi;
            int tlit, tcol = fg;
            if (use_pcg && !kj) {
                int pv = ((x->pcg[2][pi] & tm) ? 4 : 0) | ((x->pcg[1][pi] & tm) ? 2 : 0) | ((x->pcg[0][pi] & tm) ? 1 : 0);
                tlit = pv != 0; tcol = pv;
                if (inv) tlit = 1;
            } else { tlit = (glyph & tm) != 0; if (inv) tlit = !tlit; }
            if (hide) tlit = 0;
            int pen = (tlit && !((x->pri >> g) & 1)) ? tcol : pt[g];
            uint32_t rgb = kPen[pen & 7];
            for (int k = 0; k < xscale; k++) if (px < X1_FB_W) line[px++] = rgb;
        }
        if (second) { second = 0; }
        else if (wide && col + 1 < cols) { second = 1; pattr = attr; pcode = code; }
    }
    for (; px < X1_FB_W; px++) line[px] = 0;
}

void x1_render(const X1 *x, uint32_t *fb)
{
    for (int y = 0; y < X1_FB_H; y++) x1_render_line(x, y, fb + (size_t)y * X1_FB_W);
}
