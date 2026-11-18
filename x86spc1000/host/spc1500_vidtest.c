/* 만든이: KimTaeWoo */
/* x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/*
 * spc1500_vidtest.c - SPC-1500 화면 렌더러 시험 (src/spc1500vid.c). ROM 없이 합성 폰트·상태로 돌린다.
 *   글자(8줄·16줄, 반전, 색), 그래픽 3면, 팔레트 변환, 우선순위, PCG, 한글 두 칸 합성의 위치·극성을 확인.
 *   ROM 의 극성(잉크 = 0)은 실제 ROM 으로 확인한 것이고, 이 시험은 렌더러가 그 규칙대로 그리는지 고정한다.
 */
#include "../src/spc1500vid.h"
#include <stdio.h>
#include <string.h>

static int fails, checks;
#define CHECK(c, ...) do { checks++; if (!(c)) { fails++; printf("FAIL: " __VA_ARGS__); printf("\n"); } } while (0)
static uint32_t fb[S15_FB_W * S15_FB_H];
#define PX(x, y) fb[(y) * S15_FB_W + (x)]
enum { BLK = 0x000000, BLUE = 0x0000FF, RED = 0xFF0000, GREEN = 0x00FF00, WHITE = 0xFFFFFF, YEL = 0xFFFF00 };

static void setup(Spc15 *s, int rows, int ch_r9)
{
    spc15_init(s, S15_DIP_COL80 | S15_DIP_KOREAN | S15_DIP_VRES400);
    memset(s->font, 0xFF, sizeof s->font);                       /* 잉크 없음 (0 = 잉크) */
    s->crtc[1] = 80; s->crtc[6] = (uint8_t)rows; s->crtc[9] = (uint8_t)ch_r9;
    memset(s->vram, 0, sizeof s->vram);
    for (int i = 0; i < 0x800; i++) s->vram[i] = 7;              /* 속성: 흰색 */
}

int main(void)
{
    static Spc15 s;

    /* 1) 16줄 글자: 'A'(0x41) 0줄 = 0x7F → 왼쪽 첫 점만 잉크, 색 = 속성 */
    setup(&s, 25, 15);
    s.font[0x1000 + 0x41 * 16 + 0] = 0x7F;
    s.vram[0x1000] = 0x41; s.vram[0] = 4;                        /* 초록 */
    spc15_render(&s, fb);
    CHECK(PX(0, 0) == GREEN, "16-line glyph pixel is green (got %06X)", PX(0, 0));
    CHECK(PX(1, 0) == BLK && PX(0, 1) == BLK, "other pixels background");
    CHECK(PX(8, 0) == BLK, "next cell blank");

    /* 2) 반전(속성 bit3): 잉크 점이 꺼지고 나머지가 켜짐 */
    s.vram[0] = 4 | 8;
    spc15_render(&s, fb);
    CHECK(PX(0, 0) == BLK && PX(1, 0) == GREEN && PX(7, 15) == GREEN, "inverse swaps ink and background");

    /* 3) 8줄 모드(R9=7): 글꼴 0x000 + 코드*8, 줄이 두 번 그려짐 (세로 두 배), 속성 bit6 = 0x800 뱅크 */
    setup(&s, 25, 7);
    s.font[0x41 * 16 + 0] = 0x7F; s.font[0x800 + 0x41 * 16 + 1] = 0x7F;      /* 8줄 모드도 코드*16 + 줄 (렌더러·MAME 와 같게) */
    s.vram[0x1000] = 0x41; s.vram[0] = 7;
    spc15_render(&s, fb);
    CHECK(PX(0, 0) == WHITE && PX(0, 1) == WHITE && PX(0, 2) == BLK, "8-line glyph doubled vertically");
    s.vram[0] = 7 | 0x40;
    spc15_render(&s, fb);
    CHECK(PX(0, 0) == BLK && PX(0, 2) == WHITE, "attr bit6 selects 0x800 font bank");

    /* 4) 그래픽 3면: 청 0x4000·적 0x8000·녹 0xC000 → 색 = G<<2|R<<1|B (글자 없는 자리) */
    setup(&s, 25, 15);
    s.vram[0x2000 + 0] = 0x80;                                   /* 청 */
    s.vram[0x6000 + 0] = 0x40;                                   /* 적 */
    s.vram[0xA000 + 0] = 0x20; s.vram[0x2000 + 0] |= 0x20;       /* 녹 + 청 = 시안 */
    spc15_render(&s, fb);
    CHECK(PX(0, 0) == BLUE, "blue plane pixel (got %06X)", PX(0, 0));
    CHECK(PX(1, 0) == RED, "red plane pixel (got %06X)", PX(1, 0));
    CHECK(PX(2, 0) == 0x00FFFF, "green+blue = cyan (got %06X)", PX(2, 0));
    /* 16줄 모드 그래픽 주소 = 칸 + (줄&7)*0x800 + (줄>>3)*0x400 (BASIC 의 LINE 이 쓴 주소로 확인): 줄 하나가 한 줄 */
    CHECK(PX(0, 0) == BLUE && PX(0, 1) == BLK, "graphics line 0 is a single line in 16-line mode");
    s.vram[0x2000 + 0x800] = 0x80;                               /* 줄 1 */
    s.vram[0x2000 + 0x400] = 0x40;                               /* 줄 8 */
    spc15_render(&s, fb);
    CHECK(PX(0, 1) == BLUE && PX(0, 2) == BLK, "graphics line 1 at +0x800");
    CHECK(PX(1, 8) == BLUE && PX(1, 7) == BLK && PX(1, 9) == BLK, "graphics line 8 at +0x400");

    /* 5) 팔레트: 레지스터 3개 → 변환표(항목 j = 각 레지스터의 bit j 를 B·R·G 로). 전부 0 이면 우회 */
    setup(&s, 25, 15);
    s.vram[0x2000] = 0x80;                                       /* 청(펜 1) */
    s.pal[1] = 0x02;                                             /* 펜 1 → 2(빨강) 로 */
    spc15_render(&s, fb);
    CHECK(PX(0, 0) == RED, "palette remaps pen 1 to red (got %06X)", PX(0, 0));
    s.pal[0] = s.pal[1] = s.pal[2] = 0;
    spc15_render(&s, fb);
    CHECK(PX(0, 0) == BLUE, "all-zero palette is bypassed");

    /* 6) 우선순위: 글자가 켜진 점에서 그래픽 색 g 의 prio bit 가 서 있으면 그래픽이 위 */
    setup(&s, 25, 15);
    s.font[0x1000 + 0x41 * 16 + 0] = 0x7F;
    s.vram[0x1000] = 0x41; s.vram[0] = 4;                        /* 글자 초록 */
    s.vram[0x2000] = 0x80;                                       /* 같은 점에 그래픽 청(펜 1) */
    s.prio = 0;
    spc15_render(&s, fb);
    CHECK(PX(0, 0) == GREEN, "prio clear: text over graphics (got %06X)", PX(0, 0));
    s.prio = 0x02;                                               /* 펜 1 은 그래픽이 위 */
    spc15_render(&s, fb);
    CHECK(PX(0, 0) == BLUE, "prio bit set: graphics over text (got %06X)", PX(0, 0));

    /* 7) PCG(속성 bit5): 3면 색, 0 = 꺼짐, 7 = 글자색 */
    setup(&s, 25, 15);
    s.vram[0x1000] = 3; s.vram[0] = 7 | 0x20 | 0x00;
    s.vram[0] = 0x20 | 4;                                        /* 글자색 초록 */
    /* 16줄 모드: PCG 주소 = 코드 × 16 + 줄 (ROM YCGSET 이 한글 모드에서 16바이트를 오름차순으로 씀) */
    s.pcg[0][3 * 16 + 0] = 0x80;                                 /* 첫 점: 청만 → 펜 1 */
    s.pcg[0][3 * 16 + 0] |= 0x40; s.pcg[1][3 * 16 + 0] |= 0x40; s.pcg[2][3 * 16 + 0] |= 0x40;   /* 둘째 점: 펜 7 → 글자색 */
    s.pcg[0][3 * 16 + 9] = 0x80;                                 /* 9번째 줄 */
    spc15_render(&s, fb);
    CHECK(PX(0, 0) == BLUE, "PCG pen 1 (got %06X)", PX(0, 0));
    CHECK(PX(1, 0) == GREEN, "PCG pen 7 falls back to text color (got %06X)", PX(1, 0));
    CHECK(PX(2, 0) == BLK, "PCG pen 0 off");
    CHECK(PX(0, 1) == BLK && PX(0, 9) == BLUE, "PCG 16 rows per glyph in 16-line mode (row 1 empty, row 9 set)");
    /* 8줄 모드(R9=7): 코드 × 8 + 줄 */
    setup(&s, 25, 7);
    s.vram[0x1000] = 3; s.vram[0] = 0x20 | 4;
    s.pcg[0][3 * 8 + 1] = 0x80;
    spc15_render(&s, fb);
    CHECK(PX(0, 2) == BLUE && PX(0, 0) == BLK, "PCG 8 rows per glyph in 8-line mode (200-line: rows doubled)");
    /* 포트 쓰기·읽기: 같은 주소 모델 (YCGSET 이 base+0..15 를 쓰고 YCGREAD 가 읽음), PCG 칸이 아니면 글꼴 ROM */
    spc15_init(&s, 0); s.crtc[9] = 15;
    s.vram[0x3FF] = 0x20; s.vram[0x1000 + 0x3FF] = 5;           /* 후보 칸 0x3FF 가 PCG, 글자 5 */
    for (int r = 0; r < 16; r++) s.cpu.io_write(s.cpu.ctx, (uint16_t)(0x1500 + r), (uint8_t)(0xA0 + r));
    int okp = 1; for (int r = 0; r < 16; r++) if (s.pcg[0][5 * 16 + r] != 0xA0 + r) okp = 0;
    CHECK(okp, "PCG port writes base+0..15 land at code*16+row");
    CHECK(s.cpu.io_read(s.cpu.ctx, 0x1503) == 0xA3, "PCG port read returns what was written");
    s.vram[0x3FF] = 0;                                           /* PCG 칸 아님 → 글꼴 ROM */
    s.font[0x1000 + 5 * 16 + 2] = 0x77;
    CHECK(s.cpu.io_read(s.cpu.ctx, 0x1402) == 0x77, "non-PCG cell: port 0x14xx reads the font ROM");

    /* 8) 한글: 코드 bit7 의 두 바이트가 두 칸(16점)을 차지하고 둘째 칸의 글자는 무시됨.
     *    a=0x80(h1=0, h2 상위 0), b=0x23 → h1=0, h2=(0<<3|1)&31=1, h3=3 — 폰트는 전부 잉크 없음에서 초성 오프셋 한 곳만 잉크로 */
    setup(&s, 25, 15);
    {
        int a = 0x84, b = 0x25;                                  /* h1 = 1, h2 = ((0x84<<3)|(0x25>>5)) & 31 = (0x420|1)&31 = 1, h3 = 5 */
        int h1 = (a >> 2) & 0x1F, h2 = ((a << 3) | (b >> 5)) & 0x1F, h3 = b & 0x1F;
        int cho = h2 == 1 ? 1 : 0;
        uint32_t base = 0x2000u + (uint32_t)h1 * 32 + (uint32_t)(cho + (h3 != 0) - 1) * 1024;
        s.font[base + 0] = 0xFF; s.font[base + 16] = 0xF7;       /* 0줄: 오른쪽 바이트의 bit3 → 가로 12번째 점(0 기준) 잉크 */
        s.vram[0x1000] = (uint8_t)a; s.vram[0x1001] = (uint8_t)b; s.vram[0] = 2;   /* 빨강 */
        s.vram[0x1002] = 0x41; s.font[0x1000 + 0x41 * 16] = 0x7F;                    /* 다음 칸 글자: 한글 뒤 두 칸째가 아니라 셋째 칸 */
    }
    spc15_render(&s, fb);
    CHECK(PX(12, 0) == RED, "Hangul initial glyph pixel at x=12 (got %06X)", PX(12, 0));
    CHECK(PX(0, 0) == BLK, "Hangul left half blank here");
    CHECK(PX(16, 0) == WHITE || PX(16, 0) == BLK, "cell after the pair is drawn normally");
    CHECK(PX(16, 0) == WHITE, "third cell shows its own character (got %06X)", PX(16, 0));

    printf(fails ? "FAIL (%d)\n" : "PASS: SPC-1500 video renderer (%d checks)\n", fails ? fails : checks);
    return fails != 0;
}
