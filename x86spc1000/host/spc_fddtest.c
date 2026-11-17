/* 만든이: KimTaeWoo */
/* 도와준이: Lee.J.H */
/* x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/*
 * spc_fddtest.c - FDD 카드 시험 (docs/04_FDD분석)
 *   본체 ROM 의 "CP/M 부팅" 경로(부팅 메뉴에서 C)로 카드의 실제 펌웨어(sd725a.bin)를 돌려
 *   디스크 이미지의 부트 섹터(트랙 0, 헤드 0, 섹터 1, 256바이트)를 읽어 CB00h 에서 실행하는지 확인한다.
 *   시험용 부트 섹터는 VRAM 에 "OK" 를 쓰고 멈춘다.
 * 사용법: spcfdd --rom spcall.rom --fdd sd725a.bin [--image disk.dsk] [--trace] [--frames N]
 */
#include "../src/spc.h"
#include "../src/spcfdd.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static uint8_t rombuf[65536], fddrom[8192];
static uint8_t disk[327680];

static size_t load(const char *p, uint8_t *b, size_t cap)
{
    FILE *f = fopen(p, "rb");
    if (!f) return 0;
    size_t n = fread(b, 1, cap, f);
    fclose(f);
    return n;
}

int main(int argc, char **argv)
{
    const char *rom = 0, *fdd = 0, *image = 0;
    int trace = 0, frames = 900, ipl = 0;
    for (int i = 1; i < argc; i++) {
        if (!strcmp(argv[i], "--rom") && i + 1 < argc) rom = argv[++i];
        else if (!strcmp(argv[i], "--fdd") && i + 1 < argc) fdd = argv[++i];
        else if (!strcmp(argv[i], "--image") && i + 1 < argc) image = argv[++i];
        else if (!strcmp(argv[i], "--trace")) trace = 1;
        else if (!strcmp(argv[i], "--ipl")) ipl = 1;
        else if (!strcmp(argv[i], "--frames") && i + 1 < argc) frames = atoi(argv[++i]);
        else { fprintf(stderr, "usage: spcfdd --rom spcall.rom --fdd sd725a.bin [--image disk] [--trace] [--frames N]\n"); return 2; }
    }
    if (!rom || !fdd) { fprintf(stderr, "--rom and --fdd required\n"); return 2; }
    size_t rn = load(rom, rombuf, sizeof rombuf), fn = load(fdd, fddrom, sizeof fddrom);

    /* 시험 디스크: 320 KB, 부트 섹터에 "OK" 를 VRAM 에 쓰는 코드 */
    memset(disk, 0xE5, sizeof disk);
    static const uint8_t boot[] = { 0x01, 0x00, 0x00, 0x3E, 0x4F, 0xED, 0x79, 0x03, 0x3E, 0x4B, 0xED, 0x79, 0x76 };
    memset(disk, 0, 256);
    memcpy(disk, boot, sizeof boot);
    if (image) { memset(disk, 0xE5, sizeof disk); load(image, disk, sizeof disk); }

    static Spc s;
    static SpcFdd f;
    spcm_init(&s, SPC_MODEL_1000);
    if (!spcm_load_rom(&s, rombuf, rn)) { fprintf(stderr, "bad ROM\n"); return 1; }
    spcfdd_init(&f);
    if (!spcfdd_load_rom(&f, fddrom, fn)) { fprintf(stderr, "bad FDD ROM (need 4096 bytes, got %zu)\n", fn); return 1; }
    f.trace = trace;
    printf("insert: %d\n", spcfdd_insert(&f, 0, disk, sizeof disk, 0));
    spcm_reset(&s);
    spcm_attach_fdd(&s, &f);

    /* 부팅 메뉴에서 'C' (LINE.1 bit4) = CP/M(FDD) 부팅. --ipl: 메뉴가 없는 판은 IPL 키(LINE.9 bit0)를 켜기 전부터 누름 */
    if (ipl) { spcm_reset(&s); spcm_attach_fdd(&s, &f); spcm_key(&s, 9, 0, 1); }   /* 리셋(키보드도 초기화됨) 뒤에 IPL 키를 누른 채 시작 → 메뉴 */
    spcm_key(&s, 1, 4, 1);
    uint64_t t = s.frame_count + 40;
    while (s.frame_count < t) spcm_step(&s);
    spcm_key(&s, 1, 4, 0);
    if (ipl) spcm_key(&s, 9, 0, 0);
    t = s.frame_count + (uint64_t)frames;
    int ok = 0;
    static const uint16_t marks[] = { 0xFB2C, 0xFB49, 0xFB5A, 0xFBB8, 0xFBF2, 0xFBFA, 0xFC29, 0xFBD6, 0xFBEF, 0xCB00, 0xFF08, 0x0056 };
    int seen[sizeof marks / sizeof marks[0]] = { 0 };
    while (s.frame_count < t) {
        uint16_t pc = s.cpu.pc;
        for (size_t k = 0; k < sizeof marks / sizeof marks[0]; k++)
            if (pc == marks[k] && !seen[k]) { seen[k] = 1; printf("[host] reached %04X at frame %llu (card pc=%04X)\n", pc, (unsigned long long)s.frame_count, f.cpu.pc); }
        spcm_step(&s);
        if (s.vram[0] == 0x4F && s.vram[1] == 0x4B) { ok = 1; break; }
    }
    int page = ((s.gmode >> 4) & 3) * 0x200;
    for (int r = 0; r < (image ? 16 : 6); r++) {      /* 실제 이미지는 화면 전체를 보여 줌 */
        char line[33];
        for (int c = 0; c < 32; c++) { uint8_t ch = s.vram[(page + r * 32 + c) & 0x1FFF]; line[c] = (ch >= 0x20 && ch < 0x7F) ? (char)ch : '.'; }
        line[32] = 0;
        printf("|%s|\n", line);
    }
    printf("host pc=%04X frame=%llu  card pc=%04X ph=%d msr=%02X cmd_n=%d irq=%d iff1=%d halted=%d\n", s.cpu.pc, (unsigned long long)s.frame_count, f.cpu.pc, f.phase,
           f.phase == 0 ? (f.cmd_n ? 0x90 : 0x80) : f.phase == 1 ? (f.buf_write ? 0xB0 : 0xF0) : 0xD0, f.cmd_n, f.irq, f.cpu.iff1, f.cpu.halted);
    if (trace) {
        uint16_t sp = f.cpu.sp.w;
        printf("card SP=%04X stack:", sp);
        for (int i = 0; i < 10; i++) { uint16_t a = (uint16_t)(sp + i * 2); if (a >= 0x4000 && a < 0x7FFF) printf(" %02X%02X", f.ram[a - 0x4000 + 1], f.ram[a - 0x4000]); }
        printf("\n");
    }
    if (image && getenv("SPCRAM")) { FILE *df = fopen(getenv("SPCRAM"), "wb"); if (df) { fwrite(s.ram, 1, sizeof s.ram, df); fclose(df); } }   /* 분석용: 끝난 시점의 RAM */
    printf(ok ? "PASS: boot sector executed (OK on screen)\n" : "FAIL: boot sector did not run\n");
    return ok ? 0 : 1;
}
