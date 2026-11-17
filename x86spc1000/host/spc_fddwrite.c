/* 만든이: KimTaeWoo */
/* x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/*
 * spc_fddwrite.c - FDD 쓰기·읽기 시험 (tests/fdd/fddtest.asm, tools/mkfddtest.py 로 만든 디스크)
 *   부팅 메뉴 C 로 부팅 → 시험 프로그램이 카드에 여러 섹터를 쓰고 되읽어 비교 → 끝난 뒤 이 프로그램이
 *   (1) 프로그램이 남긴 결과 글자(RAM CF40h+n)와 (2) 디스크 이미지 내용을 직접 검사한다.
 *   이미지 검사: 쓴 범위는 기대한 무늬여야 하고, 그 밖은 원래 이미지와 같아야 한다(쓰기가 번지지 않았는지).
 * 사용법: spcfddw --rom spcall.rom --fdd sd725a.bin --image fddtest.dsk [--frames N]
 */
#include "../src/spc.h"
#include "../src/spcfdd.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static uint8_t rombuf[65536], fddrom[8192];
static uint8_t disk[327680], orig[327680], mask[327680];
static uint8_t diskb[327680], origb[327680], maskb[327680];

static size_t load(const char *p, uint8_t *b, size_t cap)
{
    FILE *f = fopen(p, "rb");
    if (!f) return 0;
    size_t n = fread(b, 1, cap, f);
    fclose(f);
    return n;
}

/* fddtest.asm 의 tests 표와 같아야 한다: 섹터 수, 실린더*2+면, 시작 섹터, 씨앗 */
/* 다섯째 = 플래그: bit0 드라이브 B, bit1 쓰기 방지 시험(쓰기가 거부돼야 통과, 이미지 변화 없음) */
static const uint8_t tests[][5] = { { 1, 11, 3, 0x5A, 0 }, { 4, 20, 1, 0xA5, 0 }, { 16, 21, 1, 0xE5, 0 }, { 1, 79, 16, 0x3C, 0 },
                                    { 2, 7, 5, 0x69, 1 }, { 16, 40, 1, 0xC3, 1 }, { 1, 13, 2, 0xF0, 7 } };
#define NT ((int)(sizeof tests / sizeof tests[0]))

int main(int argc, char **argv)
{
    const char *rom = 0, *fdd = 0, *image = 0;
    int frames = 3000, trace = 0;
    for (int i = 1; i < argc; i++) {
        if (!strcmp(argv[i], "--trace")) trace = 1;
        else if (!strcmp(argv[i], "--rom") && i + 1 < argc) rom = argv[++i];
        else if (!strcmp(argv[i], "--fdd") && i + 1 < argc) fdd = argv[++i];
        else if (!strcmp(argv[i], "--image") && i + 1 < argc) image = argv[++i];
        else if (!strcmp(argv[i], "--frames") && i + 1 < argc) frames = atoi(argv[++i]);
        else { fprintf(stderr, "usage: spcfddw --rom spcall.rom --fdd sd725a.bin --image fddtest.dsk [--frames N]\n"); return 2; }
    }
    if (!rom || !fdd || !image) { fprintf(stderr, "--rom, --fdd, --image required\n"); return 2; }
    size_t rn = load(rom, rombuf, sizeof rombuf), fn = load(fdd, fddrom, sizeof fddrom);
    if (load(image, disk, sizeof disk) != sizeof disk) { fprintf(stderr, "image must be %zu bytes\n", sizeof disk); return 1; }
    memcpy(orig, disk, sizeof disk);

    static Spc s;
    static SpcFdd f;
    spcm_init(&s, SPC_MODEL_1000);
    if (!spcm_load_rom(&s, rombuf, rn)) { fprintf(stderr, "bad ROM\n"); return 1; }
    spcfdd_init(&f);
    if (!spcfdd_load_rom(&f, fddrom, fn)) { fprintf(stderr, "bad FDD ROM\n"); return 1; }
    f.trace = trace;
    memcpy(diskb, disk, sizeof diskb); memcpy(origb, disk, sizeof origb);
    spcfdd_insert(&f, 0, disk, sizeof disk, 0);
    spcfdd_insert(&f, 1, diskb, sizeof diskb, 0);
    spcm_reset(&s);
    spcm_attach_fdd(&s, &f);

    memset(&s.ram[0xCF40], 0, 0xC0);                        /* 결과 칸 비우기 */
    spcm_key(&s, 1, 4, 1);                                  /* 부팅 메뉴에서 C */
    uint64_t t = s.frame_count + 40;
    while (s.frame_count < t) spcm_step(&s);
    spcm_key(&s, 1, 4, 0);
    t = s.frame_count + (uint64_t)frames;
    int wp_done = 0;
    while (s.frame_count < t && s.ram[0xCFFF] != 0x55) {
        spcm_step(&s);
        if (!wp_done && s.ram[0xCF40 + 5] != 0) {           /* T6 까지 끝났다: B 를 쓰기 방지로 바꾸고 T7 을 풀어 준다 */
            f.drv[1].wp = 1; s.ram[0xCFFE] = 1; wp_done = 1;
        }
    }
    int done = s.ram[0xCFFF] == 0x55;
    printf("program %s at frame %llu\n", done ? "finished" : "DID NOT FINISH", (unsigned long long)s.frame_count);

    int fail = !done;
    printf("program results:");
    for (int i = 0; i < NT; i++) {
        char c = (char)s.ram[0xCF40 + i];
        printf(" T%d=%c", i + 1, (c >= 0x20 && c < 0x7F) ? c : '?');
        if (c != 'P') fail = 1;
    }
    printf("\n");

    /* 이미지 검사: 쓴 범위 */
    for (int i = 0; i < NT; i++) {
        int bad = 0, drvb = tests[i][4] & 1, wpt = (tests[i][4] & 2) != 0;
        uint8_t *img = drvb ? diskb : disk, *msk = drvb ? maskb : mask;
        size_t base = ((size_t)tests[i][1] * 16 + (size_t)(tests[i][2] - 1)) * 256;
        for (int k = 0; k < tests[i][0] * 256; k++) {
            uint8_t want = (uint8_t)((((k & 255) ^ tests[i][3]) + 0x80 + (k >> 8)) & 0xFF);
            msk[base + (size_t)k] = 1;
            if (wpt) { if (img[base + (size_t)k] != (drvb ? origb : orig)[base + (size_t)k]) bad++; }   /* 쓰기 방지: 원래대로여야 */
            else if (img[base + (size_t)k] != want) bad++;
        }
        printf("image T%d (drive %c%s): %d sector(s) at track-index %d sector %d: %s (%d bad bytes)\n", i + 1, drvb ? 'B' : 'A', wpt ? ", write-protected" : "", tests[i][0], tests[i][1], tests[i][2], bad ? "MISMATCH" : "ok", bad);
        if (bad) fail = 1;
    }
    /* 이미지 검사: 쓰지 않은 곳은 그대로 */
    int stray = 0; size_t first = 0;
    for (size_t k = 0; k < sizeof disk; k++)
        if (!mask[k] && disk[k] != orig[k]) { if (!stray) first = k; stray++; }
    printf("image A outside written ranges: %s (%d changed bytes%s)\n", stray ? "CHANGED" : "untouched", stray, stray ? ", first at offset " : "");
    if (stray) { printf("  offset %zu (track-index %zu sector %zu)\n", first, first / 256 / 16, first / 256 % 16 + 1); fail = 1; }
    int strayb = 0;
    for (size_t k = 0; k < sizeof diskb; k++) if (!maskb[k] && diskb[k] != origb[k]) strayb++;
    printf("image B outside written ranges: %s (%d changed bytes)\n", strayb ? "CHANGED" : "untouched", strayb);
    if (strayb) fail = 1;
    if (getenv("SPCFDDW_OUT")) { FILE *o = fopen(getenv("SPCFDDW_OUT"), "wb"); if (o) { fwrite(disk, 1, sizeof disk, o); fclose(o); } }
    printf(fail ? "FAIL\n" : "PASS: write/read-back works (%d tests)\n", NT);
    return fail;
}
