/* 만든이: KimTaeWoo */
/* 도와준이: Lee.J.H */
/* x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/*
 * spc_headless.c - SPC-1000 호스트 개발용 실행기 (화면 없이, 부팅 이벤트 기록)
 *
 * 사용법: spcrun --rom spcall.rom [--frames N] [--key-b] [--ipl-key] [--font MC6847.ROM] [--ppm out.ppm] [--keyscan]
 * 출력 형식은 docs/ 의 C++ 레퍼런스 구현(spc_headless.exe)과 같아서 두 구현을 diff 로 견줄 수 있다.
 */
#include "../src/mc6847.h"
#include "../src/spc.h"
#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static Spc g_spc;
static uint64_t g_vram_writes, g_ipl_toggles, g_io_total;

static int read_file(const char *path, uint8_t *buf, size_t cap, size_t *n)
{
    FILE *f = fopen(path, "rb");
    if (!f) return 0;
    *n = fread(buf, 1, cap, f);
    fclose(f);
    return 1;
}

static void note(Spc *s, const char *what, uint16_t pc)
{
    printf("[%10" PRIu64 " T | frame %3" PRIu64 "] PC=%04X  %s\n", s->cpu.cycles, s->frame_count, pc, what);
}

static void on_io(void *user, int w, uint16_t port, uint8_t v)
{
    Spc *s = (Spc *)user;
    g_io_total++;
    if (w && (port & 0xE000) == 0x0000) g_vram_writes++;
    if ((port & 0xE000) == 0xA000) {
        char b[64];
        g_ipl_toggles++;
        snprintf(b, sizeof b, "IPL toggle -> %s", s->ipl ? "ROM" : "RAM");
        note(s, b, s->cpu.pc);
    }
    if ((port & 0xE000) == 0x2000 && w) {
        char b[64];
        snprintf(b, sizeof b, "GMODE <- %02X", v);
        note(s, b, s->cpu.pc);
    }
}

/* 키 매트릭스 자동 탐색 (C++ 레퍼런스의 --keyscan 과 같은 방식) */
static int keyscan(const uint8_t *rom, size_t rom_n)
{
    static Spc s;
    for (int line = 0; line <= 9; line++) {
        for (int bit = 0; bit < 8; bit++) {
            spcm_init(&s, SPC_MODEL_1000);
            if (!spcm_load_rom(&s, rom, rom_n)) return 1;
            spcm_reset(&s);
            spcm_key(&s, 3, 4, 1);
            while (s.frame_count < 60) spcm_step(&s);
            spcm_key(&s, 3, 4, 0);
            while (s.frame_count < 90) spcm_step(&s);
            uint8_t before[512];
            memcpy(before, s.vram, 512);
            spcm_key(&s, line, bit, 1);
            uint64_t t = s.frame_count + 8;
            while (s.frame_count < t) spcm_step(&s);
            spcm_key(&s, line, bit, 0);
            t = s.frame_count + 8;
            while (s.frame_count < t) spcm_step(&s);
            char out[256] = "";
            for (int i = 0; i < 512; i++) {
                uint8_t v = s.vram[i];
                if (v != before[i] && v != 0x20 && v != 0x60) {
                    char b[16];
                    snprintf(b, sizeof b, "%02X@%d ", v, i);
                    if (strlen(out) + strlen(b) < sizeof out) strcat(out, b);
                }
            }
            if (out[0]) printf("line %d bit %d -> %s\n", line, bit, out);
        }
    }
    return 0;
}

int main(int argc, char **argv)
{
    const char *rom = 0, *font = 0, *ppm = 0;
    long frames = 120;
    int press_ipl = 0, key_b = 0, do_keyscan = 0;
    for (int i = 1; i < argc; i++) {
        if (!strcmp(argv[i], "--rom") && i + 1 < argc) rom = argv[++i];
        else if (!strcmp(argv[i], "--font") && i + 1 < argc) font = argv[++i];
        else if (!strcmp(argv[i], "--frames") && i + 1 < argc) frames = atol(argv[++i]);
        else if (!strcmp(argv[i], "--ppm") && i + 1 < argc) ppm = argv[++i];
        else if (!strcmp(argv[i], "--ipl-key")) press_ipl = 1;
        else if (!strcmp(argv[i], "--key-b")) key_b = 1;
        else if (!strcmp(argv[i], "--keyscan")) do_keyscan = 1;
        else {
            fprintf(stderr, "usage: spcrun --rom spcall.rom [--frames N] [--key-b] [--ipl-key] [--font MC6847.ROM] [--ppm out.ppm] [--keyscan]\n");
            return 2;
        }
    }
    if (!rom) { fprintf(stderr, "--rom required\n"); return 2; }

    static uint8_t rombuf[65536];
    size_t rom_n = 0;
    if (!read_file(rom, rombuf, sizeof rombuf, &rom_n)) { fprintf(stderr, "error: cannot open %s\n", rom); return 1; }
    if (do_keyscan) return keyscan(rombuf, rom_n);

    Spc *s = &g_spc;
    spcm_init(s, SPC_MODEL_1000);
    if (!spcm_load_rom(s, rombuf, rom_n)) { fprintf(stderr, "error: ROM must be exactly %u bytes (got %zu)\n", s->prof->rom_size, rom_n); return 1; }
    spcm_reset(s);
    s->on_io = on_io;
    s->on_io_user = s;
    if (press_ipl) spcm_key(s, 9, 0, 1);    /* LINE.9 bit0 = IPL 키 */
    if (key_b) spcm_key(s, 3, 4, 1);        /* LINE.3 bit4 = 'B' (BASIC 선택) */

    static const uint16_t marks[] = { 0x0000, 0xFB00, 0xFB2C, 0xFB23, 0xFF08, 0xFE9F, 0x0038, 0x004A, 0x0056, 0x1418 };
    uint8_t seen[sizeof marks / sizeof marks[0]] = { 0 };
    long n = 0;
    int irq_seen = 0;
    while (s->frame_count < (uint64_t)frames) {
        uint16_t pc = s->cpu.pc;
        for (size_t k = 0; k < sizeof marks / sizeof marks[0]; k++) {
            if (pc == marks[k] && !seen[k]) {
                char b[48];
                seen[k] = 1;
                snprintf(b, sizeof b, "reached %04X (IM=%d IFF1=%d)", marks[k], s->cpu.im, s->cpu.iff1);
                note(s, b, pc);
                if (marks[k] == 0x0038) irq_seen = 1;
            }
        }
        spcm_step(s);
        n++;
    }

    {   /* 텍스트 페이지(32x16) 덤프 */
        int page = ((s->gmode >> 4) & 3) * 0x200;
        printf("--- text page (gmode=%02X page=%04X) ---\n", s->gmode, page);
        for (int r = 0; r < 16; r++) {
            char line[33];
            for (int c = 0; c < 32; c++) {
                uint8_t ch = s->vram[(page + r * 32 + c) & 0x1FFF];
                line[c] = (ch >= 0x20 && ch < 0x7F) ? (char)ch : '.';
            }
            line[32] = 0;
            printf("|%s|\n", line);
        }
    }
    if (ppm) {
        static uint32_t fb[MC6847_W * MC6847_H];
        Mc6847 v;
        mc6847_init(&v);
        if (font) {
            uint8_t fbuf[1024];
            size_t fn = 0;
            if (!read_file(font, fbuf, sizeof fbuf, &fn) || !mc6847_load_font(&v, fbuf, fn))
                printf("warning: font %s not loaded (need exactly 512 bytes)\n", font);
        }
        mc6847_render(&v, s->vram, s->gmode, fb);
        FILE *f = fopen(ppm, "wb");
        if (f) {
            fprintf(f, "P6\n%d %d\n255\n", MC6847_W, MC6847_H);
            for (int i = 0; i < MC6847_W * MC6847_H; i++) {
                uint8_t rgb[3] = { (uint8_t)(fb[i] >> 16), (uint8_t)(fb[i] >> 8), (uint8_t)fb[i] };
                fwrite(rgb, 1, 3, f);
            }
            fclose(f);
            printf("wrote %s\n", ppm);
        }
    }
    printf("--- summary ---\n");
    printf("instructions=%ld cycles=%" PRIu64 " frames=%" PRIu64 "\n", n, s->cpu.cycles, s->frame_count);
    printf("final PC=%04X IM=%d IFF1=%d halted=%d IPL=%s\n", s->cpu.pc, s->cpu.im, s->cpu.iff1, s->cpu.halted, s->ipl ? "ROM" : "RAM");
    printf("vram_writes=%" PRIu64 " ipl_toggles=%" PRIu64 " io_accesses=%" PRIu64 " irq_seen=%d\n", g_vram_writes, g_ipl_toggles, g_io_total, irq_seen);
    return 0;
}
