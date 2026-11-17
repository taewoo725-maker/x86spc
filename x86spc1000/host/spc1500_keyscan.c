/* 만든이: KimTaeWoo */
/* x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/*
 * spc1500_keyscan.c - SPC-1500 키 매트릭스 스캔: BASIC 프롬프트까지 부팅한 뒤 모든 (행, 비트)를 하나씩 눌러
 *   글자 RAM 이 어떻게 바뀌는지 본다 (SPC-1000 때 키스캔으로 매트릭스를 확정한 것과 같은 방법).
 * 사용법: spc15key --dir machines/SPC-1500 [--hold 행:비트 ...]   (--hold: 변환키를 누른 채 스캔)
 */
#include "../src/spc1500.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static size_t load(const char *dir, const char *name, uint8_t *b, size_t cap)
{
    char p[512]; snprintf(p, sizeof p, "%s/%s", dir, name);
    FILE *f = fopen(p, "rb"); if (!f) return 0;
    size_t n = fread(b, 1, cap, f); fclose(f); return n;
}

static Spc15 base, t;

static void frames(Spc15 *s, int n) { for (int i = 0; i < n; i++) spc15_run_frame(s); }
static char show(uint8_t c) { return (c >= 0x20 && c < 0x7F) ? (char)c : '?'; }

int main(int argc, char **argv)
{
    const char *dir = "machines/SPC-1500";
    int hold[4][2], nhold = 0;
    for (int i = 1; i < argc; i++) {
        if (!strcmp(argv[i], "--dir") && i + 1 < argc) dir = argv[++i];
        else if (!strcmp(argv[i], "--hold") && i + 1 < argc && nhold < 4) { int r, b; if (sscanf(argv[++i], "%d:%d", &r, &b) == 2) { hold[nhold][0] = r; hold[nhold][1] = b; nhold++; } }
    }
    static uint8_t buf[65536], font[32768];
    spc15_init(&base, S15_DIP_COL80 | S15_DIP_KOREAN | S15_DIP_VRES400);
    size_t n = load(dir, "ipl.rom", buf, sizeof buf); if (!spc15_load_rom(&base, 0, buf, n)) { fprintf(stderr, "bad ipl.rom\n"); return 1; }
    n = load(dir, "basic.rom", buf, sizeof buf); if (!spc15_load_rom(&base, 1, buf, n)) { fprintf(stderr, "bad basic.rom\n"); return 1; }
    const char *fn[4] = { "ss150fnt.bin", "ss151fnt.bin", "ss152fnt.bin", "ss153fnt.bin" };
    for (int i = 0; i < 4; i++) if (load(dir, fn[i], font + 0x2000 * i, 0x2000) != 0x2000) { fprintf(stderr, "bad %s\n", fn[i]); return 1; }
    spc15_load_rom(&base, 2, font, sizeof font);
    spc15_reset(&base);
    for (int f = 0; f < 900; f++) {
        if (f == 400) spc15_key(&base, 4, 6, 1);
        if (f == 406) spc15_key(&base, 4, 6, 0);
        spc15_run_frame(&base);
    }
    frames(&base, 60);

    printf("scan (held:"); for (int i = 0; i < nhold; i++) printf(" %d:%d", hold[i][0], hold[i][1]); printf(")\n");
    for (int row = 0; row < 10; row++) {
        for (int bit = 0; bit < 8; bit++) {
            int skip = 0; for (int i = 0; i < nhold; i++) if (hold[i][0] == row && hold[i][1] == bit) skip = 1;
            if (skip) continue;
            t = base; t.cpu.ctx = &t;
            for (int i = 0; i < nhold; i++) spc15_key(&t, hold[i][0], hold[i][1], 1);
            frames(&t, 4);
            spc15_key(&t, row, bit, 1);
            frames(&t, 10);
            spc15_key(&t, row, bit, 0);
            frames(&t, 20);
            printf("%d:%d ->", row, bit);
            int shown = 0, changed = 0;
            for (int p = 0; p < 0x800; p++) {
                uint8_t a = base.vram[0x1000 + p], b = t.vram[0x1000 + p];
                if (a != b) { changed++; if (shown < 4) { printf(" [%d,%d]=%02X'%c'", p / 80, p % 80, b, show(b)); shown++; } }
            }
            if (!changed) printf(" (no change)"); else if (changed > shown) printf(" ... %d cells", changed);
            printf("\n");
        }
    }
    return 0;
}
