/* 만든이: KimTaeWoo */
/* x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/* spc1500key.c - SPC-1500 키 매트릭스 표. 설명은 spc1500key.h */
#include "spc1500key.h"

#include <stddef.h>

/* 칸마다: 이름, Shift 없이 나오는 글자, Shift 와 함께 나오는 글자 (0 = 글자 없음) */
typedef struct { const char *name; char plain, shifted; } Cell;
#define N(n) { n, 0, 0 }
#define C(n, p, s) { n, p, s }
static const Cell kM[10][8] = {
    /* 0 */ { {0,0,0}, N("Shift"), N("Ctrl"), {0,0,0}, N("Break"), C("\\", '\\', '|'), N("Graph"), {0,0,0} },
    /* 1 */ { C("=", '=', '+'), N("Right"), C("Space", ' ', ' '), C("Return", '\r', '\r'), C("C", 'c', 'C'), C("A", 'a', 'A'), C("Q", 'q', 'Q'), C("1", '1', '!') },
    /* 2 */ { N("Caps"), N("Left"), C("Z", 'z', 'Z'), C("]", ']', '}'), C("V", 'v', 'V'), C("S", 's', 'S'), C("W", 'w', 'W'), C("2", '2', '@') },
    /* 3 */ { C("BS", '\b', '\b'), N("Up"), N("Esc"), C("`", '`', '~'), C("B", 'b', 'B'), C("D", 'd', 'D'), C("E", 'e', 'E'), C("3", '3', '#') },
    /* 4 */ { N("Del"), N("Down"), N("Tab"), N("Home"), C("N", 'n', 'N'), C("F", 'f', 'F'), C("R", 'r', 'R'), C("4", '4', '$') },
    /* 5 */ { {0,0,0}, N("F1"), {0,0,0}, {0,0,0}, C("M", 'm', 'M'), C("G", 'g', 'G'), C("T", 't', 'T'), C("5", '5', '%') },
    /* 6 */ { {0,0,0}, N("F2"), C("[", '[', '{'), C("X", 'x', 'X'), C(",", ',', '<'), C("H", 'h', 'H'), C("Y", 'y', 'Y'), C("6", '6', '^') },
    /* 7 */ { {0,0,0}, N("F3"), {0,0,0}, C("P", 'p', 'P'), C(".", '.', '>'), C("J", 'j', 'J'), C("U", 'u', 'U'), C("7", '7', '&') },
    /* 8 */ { {0,0,0}, N("F4"), {0,0,0}, C("'", '\'', '"'), C("/", '/', '?'), C("K", 'k', 'K'), C("I", 'i', 'I'), C("8", '8', '*') },
    /* 9 */ { N("Hangul"), N("F5"), C("-", '-', '_'), C("0", '0', ')'), C(";", ';', ':'), C("L", 'l', 'L'), C("O", 'o', 'O'), C("9", '9', '(') },
};

int spc15_ascii_key(int ch, S15Key *k)
{
    if (ch == '\n') ch = '\r';
    for (int r = 0; r < 10; r++)
        for (int b = 0; b < 8; b++) {
            const Cell *c = &kM[r][b];
            if (!c->plain && !c->shifted) continue;
            if (c->plain == ch) { k->row = (uint8_t)r; k->bit = (uint8_t)b; k->shift = 0; return 1; }
        }
    for (int r = 0; r < 10; r++)
        for (int b = 0; b < 8; b++) {
            const Cell *c = &kM[r][b];
            if (c->shifted == ch && c->shifted != c->plain) { k->row = (uint8_t)r; k->bit = (uint8_t)b; k->shift = 1; return 1; }
        }
    return 0;
}

const char *spc15_key_name(int row, int bit)
{
    if (row < 0 || row > 9 || bit < 0 || bit > 7) return NULL;
    return kM[row][bit].name;
}
