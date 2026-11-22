/* 만든이: KimTaeWoo */
/* 도와준이: Lee.J.H */
/* x86spc - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/*
 * spc_tapetest.c - 카세트 왕복 시험 (docs/03 X4)
 *   1) BASIC 에서 프로그램을 입력하고 SAVE 로 녹음 -> .cas 이미지
 *   2) 새 기계에 그 이미지를 꽂고 LOAD -> LIST 로 프로그램이 되돌아왔는지 화면에서 확인
 * 사용법: spctape --rom spcall.rom [--out file.cas] [--in file.cas|.tap]
 *   --in 만 주면 녹음 없이 그 테이프를 LOAD 하고 LIST 한 화면을 보여 준다.
 */
#include "../src/mc6847.h"
#include "../src/spc.h"
#include "../src/spcvdp.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static unsigned watch_addr, watch_hi; static void (*watch_orig)(void *, uint16_t, uint8_t); static int watch_n;
static uint64_t watch_from;                                       /* WATCHFROM=프레임: 그 프레임부터만 기록 (테이프 읽기 뒤) */
static void watch_write(void *ctx, uint16_t a, uint8_t v)
{
    Spc *s = (Spc *)ctx;
    if (a >= watch_addr && a <= watch_hi && s->frame_count >= watch_from && watch_n < 200) { watch_n++; printf("WATCHW %04X <- %02X  pc=%04X frame=%llu\n", a, v, s->cpu.pc, (unsigned long long)s->frame_count); }
    watch_orig(ctx, a, v);
}
static uint8_t rombuf[65536];
static size_t rom_n;
static uint8_t tape_img[1 << 20];
static uint32_t tape_len;

/* 문자 -> 키 (SPC 매트릭스, docs/02_설계서 §19) */
typedef struct { int line, bit, shift; } KeyPos;
static int key_of(char c, KeyPos *k)
{
    static const struct { char ch; int line, bit; } tab[] = {
        {'1',1,7},{'2',2,7},{'3',3,7},{'4',4,7},{'5',5,7},{'6',6,7},{'7',7,7},{'8',8,7},{'9',9,7},{'0',9,3},
        {'Q',1,6},{'W',2,6},{'E',3,6},{'R',4,6},{'T',5,6},{'Y',6,6},{'U',7,6},{'I',8,6},{'O',9,6},{'P',7,3},
        {'A',1,5},{'S',2,5},{'D',3,5},{'F',4,5},{'G',5,5},{'H',6,5},{'J',7,5},{'K',8,5},{'L',9,5},
        {'Z',2,2},{'X',6,3},{'C',1,4},{'V',2,4},{'B',3,4},{'N',4,4},{'M',5,4},
        {' ',1,2},{'\n',1,3},{'-',9,2},{',',6,4},{'.',7,4},{'/',8,4},
    };
    if (c >= 'a' && c <= 'z') c = (char)(c - 32);
    if (c == '"') { k->line = 2; k->bit = 7; k->shift = 1; return 1; }
    for (size_t i = 0; i < sizeof tab / sizeof tab[0]; i++)
        if (tab[i].ch == c) { k->line = tab[i].line; k->bit = tab[i].bit; k->shift = 0; return 1; }
    return 0;
}

static void frames(Spc *s, int n)
{
    uint64_t t = s->frame_count + (uint64_t)n;
    while (s->frame_count < t) spcm_step(s);
}

static void type_str(Spc *s, const char *str)
{
    for (; *str; str++) {
        KeyPos k;
        if (!key_of(*str, &k)) continue;
        if (k.shift) spcm_key(s, 0, 1, 1);
        spcm_key(s, k.line, k.bit, 1);
        frames(s, 6);
        spcm_key(s, k.line, k.bit, 0);
        if (k.shift) spcm_key(s, 0, 1, 0);
        frames(s, 6);
    }
}

static void boot_basic(Spc *s)
{
    spcm_init(s, SPC_MODEL_1000);
    spcm_load_rom(s, rombuf, rom_n);
    spcm_reset(s);
    spcm_key(s, 3, 4, 1);       /* 'B' = BASIC */
    frames(s, 60);
    spcm_key(s, 3, 4, 0);
    frames(s, 60);
}

/* 화면(텍스트 페이지) 한 줄씩 */
static void dump_screen(const Spc *s, char lines[16][33])
{
    int page = ((s->gmode >> 4) & 3) * 0x200;
    for (int r = 0; r < 16; r++) {
        for (int c = 0; c < 32; c++) {
            uint8_t ch = s->vram[(page + r * 32 + c) & 0x1FFF];
            lines[r][c] = (ch >= 0x20 && ch < 0x7F) ? (char)ch : '.';
        }
        lines[r][32] = 0;
    }
}
static int screen_has(const Spc *s, const char *needle)
{
    char l[16][33];
    dump_screen(s, l);
    for (int r = 0; r < 16; r++) if (strstr(l[r], needle)) return 1;
    return 0;
}
static void print_screen(const Spc *s)
{
    char l[16][33];
    dump_screen(s, l);
    for (int r = 0; r < 16; r++) printf("|%s|\n", l[r]);
}

/* 모터가 한 번 켜졌다 꺼진 뒤 idle 프레임 동안 조용해질 때까지 (최대 max 프레임) */
static int run_tape_op(Spc *s, int max, int record)
{
    int started = 0, idle = 0;
    uint8_t tmp[256];
    for (int f = 0; f < max; f++) {
        frames(s, 1);
        if (record) {
            int n;
            while ((n = spcm_tape_take_rec(s, tmp, (int)sizeof tmp)) > 0) {
                if (tape_len == 0) { memset(tape_img, 0, SPC_CAS_HEADER); memcpy(tape_img, "SPC-1000.CASfmt", 15); tape_len = SPC_CAS_HEADER; }
                if (tape_len + (uint32_t)n <= sizeof tape_img) { memcpy(tape_img + tape_len, tmp, (size_t)n); tape_len += (uint32_t)n; }
            }
        }
        if (s->motor) { started = 1; idle = 0; }
        else if (started) { if (++idle > 120) return f; }
    }
    return -1;
}

int main(int argc, char **argv)
{
    const char *rom = 0, *out = 0, *in = 0, *cmd = 0, *ppm = 0, *font = 0;
    const char *cmd2 = 0, *cmd3 = 0;
    int extra = 600, extra2 = 900, maxf = 30000;
    for (int i = 1; i < argc; i++) {
        if (!strcmp(argv[i], "--cmd2") && i + 1 < argc) { cmd2 = argv[++i]; continue; }
        if (!strcmp(argv[i], "--cmd3") && i + 1 < argc) { cmd3 = argv[++i]; continue; }
        if (!strcmp(argv[i], "--extra2") && i + 1 < argc) { extra2 = atoi(argv[++i]); continue; }
        if (!strcmp(argv[i], "--cmd") && i + 1 < argc) cmd = argv[++i];            /* 입력할 명령 (\n 은 실제 줄바꿈으로 바꿔서 줄 것) */
        else if (!strcmp(argv[i], "--extra") && i + 1 < argc) extra = atoi(argv[++i]);
        else if (!strcmp(argv[i], "--max") && i + 1 < argc) maxf = atoi(argv[++i]);
        else if (!strcmp(argv[i], "--ppm") && i + 1 < argc) ppm = argv[++i];
        else if (!strcmp(argv[i], "--font") && i + 1 < argc) font = argv[++i];
        else if (!strcmp(argv[i], "--rom") && i + 1 < argc) rom = argv[++i];
        else if (!strcmp(argv[i], "--out") && i + 1 < argc) out = argv[++i];
        else if (!strcmp(argv[i], "--in") && i + 1 < argc) in = argv[++i];
        else { fprintf(stderr, "usage: spctape --rom spcall.rom [--out f.cas] [--in f.cas|f.tap]\n"); return 2; }
    }
    if (!rom) { fprintf(stderr, "--rom required\n"); return 2; }
    FILE *f = fopen(rom, "rb");
    if (!f) { fprintf(stderr, "cannot open %s\n", rom); return 1; }
    rom_n = fread(rombuf, 1, sizeof rombuf, f);
    fclose(f);

    static Spc a, b;
    int pass = 1;

    if (!in) {
        /* 1) 녹음 */
        boot_basic(&a);
        type_str(&a, "10 PRINT 5\n");
        type_str(&a, "SAVE \"A\"\n");
        int r = run_tape_op(&a, 4000, 1);
        printf("[record] finished at frame %d, bits=%u, bytes=%u (image %u)\n", r, a.rec_bits, tape_len > SPC_CAS_HEADER ? tape_len - SPC_CAS_HEADER : 0, tape_len);
        if (r < 0 || tape_len <= SPC_CAS_HEADER) { printf("FAIL: nothing recorded\n"); pass = 0; }
        if (out && tape_len) { FILE *o = fopen(out, "wb"); if (o) { fwrite(tape_img, 1, tape_len, o); fclose(o); printf("wrote %s\n", out); } }
    } else {
        FILE *t = fopen(in, "rb");
        if (!t) { fprintf(stderr, "cannot open %s\n", in); return 1; }
        tape_len = (uint32_t)fread(tape_img, 1, sizeof tape_img, t);
        fclose(t);
    }

    /* 2) 읽기 */
    boot_basic(&b);
    if (getenv("WATCHW")) { const char *w = getenv("WATCHW"); char *e; watch_addr = (unsigned)strtoul(w, &e, 16); watch_hi = *e == '-' ? (unsigned)strtoul(e + 1, 0, 16) : watch_addr; watch_from = getenv("WATCHFROM") ? (uint64_t)strtoull(getenv("WATCHFROM"), 0, 10) : 0; watch_orig = b.cpu.mem_write; b.cpu.mem_write = watch_write; }   /* 0.13.7: WATCHW=번지 — 그 번지에 쓰는 PC·값을 처음 12번 출력 */
    static VDP vdp_card;
    if (getenv("VDPCARD")) spcvdp_attach(&b, &vdp_card);                  /* 0.13.7: VDP-UNIT 을 꽂고 (MSX 이식판 시험) */
    spcm_tape_insert(&b, tape_img, tape_len);
    printf("[load] tape format=%s len=%u\n", b.tape_fmt == SPC_TAPE_TAP ? "tap" : "cas", tape_len);
    if (cmd) {      /* 자유 명령 모드: 명령을 입력하고 테이프가 멈출 때까지 돌린 뒤 extra 프레임 더 */
        type_str(&b, cmd);
        int rr = run_tape_op(&b, maxf, 0);
        printf("[cmd] tape op finished at frame %d, tape bit %llu / motor=%d pc=%04X\n", rr, (unsigned long long)b.tape_bit, b.motor, b.cpu.pc);
        frames(&b, extra);
        if (getenv("JOY")) { b.joy = (uint8_t)atoi(getenv("JOY")); frames(&b, 30); b.joy = 0; }   /* 0.13.9: 조이스틱 버튼을 30 프레임 누름 (이식판 시험) */
        if (getenv("KEYLB")) { int kl = atoi(getenv("KEYLB")) / 8, kb = atoi(getenv("KEYLB")) % 8; b.kbd[kl] &= (uint8_t)~(1u << kb); frames(&b, 40); if (!getenv("KEYHOLD")) b.kbd[kl] |= (uint8_t)(1u << kb); }   /* 0.13.9: SPC 키보드 키(라인*8+비트)를 40 프레임 누름 */
        if (cmd2) {         /* 로드가 끝난 뒤 이어서 입력할 명령 (예: RUN) */
            type_str(&b, cmd2);
            if (getenv("MEMWATCH")) { unsigned wa = (unsigned)strtoul(getenv("MEMWATCH"), 0, 16); int step = getenv("MEMSTEP") ? atoi(getenv("MEMSTEP")) : 10; for (int f = 0; f < extra2; f += step) { frames(&b, step); printf("f%d m[%04X..+7]=%02X %02X %02X %02X %02X %02X %02X %02X\n", f, wa, b.ram[wa], b.ram[wa+1], b.ram[wa+2], b.ram[wa+3], b.ram[wa+4], b.ram[wa+5], b.ram[wa+6], b.ram[wa+7]); } }   /* 0.13.7: 메모리 몇 바이트를 일정 프레임마다 출력 */
            else if (getenv("PCTRACE")) { for (int f = 0; f < extra2; f += 100) { frames(&b, 100); printf("f%d HL=%04X DE=%04X BC=%04X pc=%04X bit=%llu motor=%d gmode=%02X cyc=%llu fc=%llu\n", f, b.cpu.hl.w, b.cpu.de.w, b.cpu.bc.w, b.cpu.pc, (unsigned long long)b.tape_bit, b.motor, b.gmode, (unsigned long long)b.cpu.cycles, (unsigned long long)b.frame_count); } }
            else frames(&b, extra2);
            printf("[cmd2] tape bit %llu motor=%d\n", (unsigned long long)b.tape_bit, b.motor);
            if (getenv("DUMP")) { unsigned a0 = (unsigned)strtoul(getenv("DUMP"), 0, 16); for (unsigned a = a0; a < a0 + 256; a += 16) { printf("%04X:", a); for (int k = 0; k < 16; k++) printf(" %02X", b.ram[(a + k) & 0xFFFF]); printf("\n"); }
                printf("PC=%04X SP=%04X\n", b.cpu.pc, b.cpu.sp); }
        }
        if (getenv("STEPRING")) {   /* 0.13.7: STEPRING=PC — 그 PC 에 닿기 직전 48 개 명령(PC·SP·A·HL)을 출력 */
            unsigned from = (unsigned)strtoul(getenv("STEPRING"), 0, 16); struct { uint16_t pc, sp, hl; uint8_t a, op; } ring[48]; unsigned rn = 0;
            for (long k = 0; k < 40000000; k++) {
                if (b.cpu.pc == from && k > 100) {
                    for (unsigned j = 0; j < 48; j++) { unsigned q = (rn + j) % 48; printf("RING %04X op=%02X SP=%04X HL=%04X A=%02X\n", ring[q].pc, ring[q].op, ring[q].sp, ring[q].hl, ring[q].a); }
                    printf("RING -> %04X SP=%04X\n", b.cpu.pc, b.cpu.sp.w);
                    break;
                }
                unsigned q = rn++ % 48; ring[q].pc = b.cpu.pc; ring[q].sp = b.cpu.sp.w; ring[q].hl = b.cpu.hl.w; ring[q].a = b.cpu.af.b.h; ring[q].op = b.ram[b.cpu.pc];
                spcm_step(&b);
            }
        }
        if (getenv("STEPTRACE")) { int skip = getenv("STEPSKIP") ? atoi(getenv("STEPSKIP")) : 0, nst = getenv("STEPN") ? atoi(getenv("STEPN")) : 40;   /* 0.13.7: STEPSKIP 개는 조용히 건너뛰고 STEPN 개를 출력 */
            if (getenv("STEPFROM")) { unsigned from = (unsigned)strtoul(getenv("STEPFROM"), 0, 16); for (long k = 0; k < 20000000 && b.cpu.pc != from; k++) spcm_step(&b); }   /* 그 PC 에 닿을 때까지 조용히 진행 */
            for (int k = 0; k < skip; k++) spcm_step(&b);
            for (int k = 0; k < nst; k++) { printf("%04X op=%02X HL=%04X DE=%04X BC=%04X A=%02X cyc=%llu\n", b.cpu.pc, b.ram[b.cpu.pc], b.cpu.hl.w, b.cpu.de.w, b.cpu.bc.w, b.cpu.af.b.h, (unsigned long long)b.cpu.cycles); spcm_step(&b); } }
        if (getenv("PCHIST")) { static unsigned hist[256]; for (long k = 0; k < 30000000; k++) { hist[b.cpu.pc >> 8]++; spcm_step(&b); } for (int i = 0; i < 256; i++) if (hist[i]) printf("page %02X: %u\n", i, hist[i]); }
        if (getenv("RAMOUT")) { FILE *q = fopen(getenv("RAMOUT"), "wb"); if (q) { fwrite(b.ram, 1, 65536, q); fclose(q); } }   /* 0.13.9: RAM 64K 덤프 */
        if (getenv("PCTOP")) { static unsigned h2[65536]; for (long k = 0; k < 30000000; k++) { h2[b.cpu.pc]++; spcm_step(&b); } for (int n = 0; n < (getenv("PCTOPN") ? atoi(getenv("PCTOPN")) : 24); n++) { unsigned bi = 0, bc = 0; for (unsigned a = 0; a < 65536; a++) if (h2[a] > bc) { bc = h2[a]; bi = a; } if (!bc) break; printf("top %04X: %u\n", bi, bc); h2[bi] = 0; } }   /* 0.13.9: 가장 많이 실행된 번지 24 개 */
        if (getenv("VRAMOUT")) { FILE *q = fopen(getenv("VRAMOUT"), "wb"); if (q) { fwrite(vdp_card.vram, 1, 16384, q); fclose(q); } }   /* 0.13.9: VDP-UNIT VRAM 덤프 */
        if (cmd3) { type_str(&b, cmd3); frames(&b, 3000); }
        print_screen(&b);
        printf("[cmd] pc=%04X gmode=%02X ipl=%d frame=%llu\n", b.cpu.pc, b.gmode, b.ipl, (unsigned long long)b.frame_count);
        if (ppm) {
            static uint32_t fb[MC6847_W * MC6847_H];
            Mc6847 v;
            mc6847_init(&v);
            if (font) { uint8_t fbuf[1024]; FILE *ff = fopen(font, "rb"); size_t fn = ff ? fread(fbuf, 1, sizeof fbuf, ff) : 0; if (ff) fclose(ff); mc6847_load_font(&v, fbuf, fn); }
            mc6847_render(&v, b.vram, b.gmode, fb);
            FILE *o = fopen(ppm, "wb");
            if (o) { fprintf(o, "P6\n%d %d\n255\n", MC6847_W, MC6847_H); for (int i = 0; i < MC6847_W * MC6847_H; i++) { uint8_t rgb[3] = { (uint8_t)(fb[i] >> 16), (uint8_t)(fb[i] >> 8), (uint8_t)fb[i] }; fwrite(rgb, 1, 3, o); } fclose(o); printf("wrote %s\n", ppm); }
        }
        return 0;
    }
    type_str(&b, "LOAD \"A\"\n");
    int r = run_tape_op(&b, 4000, 0);
    printf("[load] finished at frame %d, tape bit %llu\n", r, (unsigned long long)b.tape_bit);
    frames(&b, 30);
    type_str(&b, "LIST\n");
    frames(&b, 40);
    print_screen(&b);
    if (!in) {
        if (!screen_has(&b, "10 PRINT 5") && !screen_has(&b, "10 PRINT  5")) { printf("FAIL: program not restored\n"); pass = 0; }
    }
    printf(pass ? "PASS\n" : "FAIL\n");
    return pass ? 0 : 1;
}
