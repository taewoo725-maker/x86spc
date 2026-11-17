/* 만든이: KimTaeWoo */
/* x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/* spc1500_keytest.c - SPC-1500 키 표 일관성 시험 (ROM 불필요): 인쇄 가능한 ASCII 가 모두 키로 만들어지고,
 * 같은 (행, 비트, Shift) 에 두 글자가 겹치지 않으며, 이름이 있는 칸과 글자가 있는 칸이 어긋나지 않는지 */
#include "../src/spc1500key.h"
#include <stdio.h>
#include <string.h>

static int fails, checks;
#define CHECK(c, ...) do { checks++; if (!(c)) { fails++; printf("FAIL: " __VA_ARGS__); printf("\n"); } } while (0)

int main(void)
{
    int seen[10][8][2]; memset(seen, 0, sizeof seen);
    for (int ch = 0x20; ch < 0x7F; ch++) {
        S15Key k;
        int ok = spc15_ascii_key(ch, &k);
        CHECK(ok, "ASCII 0x%02X '%c' has a key", ch, ch);
        if (!ok) continue;
        CHECK(k.row < 10 && k.bit < 8, "key range for '%c'", ch);
        CHECK(!seen[k.row][k.bit][k.shift], "'%c' does not collide on %d:%d shift %d", ch, k.row, k.bit, k.shift);
        seen[k.row][k.bit][k.shift] = ch;
        CHECK(spc15_key_name(k.row, k.bit) != NULL, "key %d:%d has a name", k.row, k.bit);
    }
    S15Key k;
    CHECK(spc15_ascii_key('\n', &k) && k.row == 1 && k.bit == 3 && !k.shift, "Return = 1:3");
    CHECK(spc15_ascii_key(' ', &k) && k.row == 1 && k.bit == 2 && !k.shift, "Space = 1:2");
    CHECK(spc15_ascii_key('R', &k) && k.row == 4 && k.bit == 6 && k.shift, "R = 4:6 with shift (boot menu key 4:6 verified by ROM)");
    CHECK(spc15_ascii_key('r', &k) && k.row == 4 && k.bit == 6 && !k.shift, "r = 4:6");
    CHECK(spc15_ascii_key('+', &k) && k.row == 1 && k.bit == 0 && k.shift, "'+' = shift + 1:0 (verified on BASIC)");
    CHECK(spc15_ascii_key('"', &k) && k.row == 8 && k.bit == 3 && k.shift, "'\"' = shift + 8:3");
    CHECK(S15_SHIFT_ROW == 0 && S15_SHIFT_BIT == 1 && S15_HANGUL_ROW == 9 && S15_HANGUL_BIT == 0, "modifier constants");
    CHECK(!strcmp(spc15_key_name(0, 1), "Shift") && !strcmp(spc15_key_name(9, 0), "Hangul") && !strcmp(spc15_key_name(5, 1), "F1"), "key names");
    CHECK(spc15_key_name(0, 0) == NULL && spc15_key_name(10, 0) == NULL, "empty / out-of-range slot has no name");
    printf(fails ? "FAIL (%d)\n" : "PASS: SPC-1500 key table (%d checks)\n", fails ? fails : checks);
    return fails != 0;
}
