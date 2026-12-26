/* 비교 실행기 (C 판 = 정답지). x86spc1000/src 를 그대로 링크한다. 시나리오를 읽고 프레임마다 한 줄 */
#include "mc6847.h"
#include "spc.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static uint8_t tape[4 << 20];
static Spc s;
static uint32_t fb[MC6847_W * MC6847_H];

static void fnv(uint64_t *h, const void *d, size_t n)
{
    const uint8_t *p = d;
    for (size_t i = 0; i < n; i++) *h = (*h ^ p[i]) * 0x00000100000001B3ull;
}
static size_t load(const char *path, uint8_t *to, size_t cap)
{
    FILE *f = fopen(path, "rb");
    if (!f) { fprintf(stderr, "cannot open %s\n", path); exit(1); }
    size_t n = fread(to, 1, cap, f);
    fclose(f);
    return n;
}

int main(int argc, char **argv)
{
    static struct { unsigned f; int line, bit, down; } keys[4000];
    static uint8_t rom[32768], fontb[512];
    int nk = 0; unsigned end = 0; size_t tn = 0;
    Mc6847 v;
    char line[1024], a[900];
    FILE *sc = fopen(argc > 1 ? argv[1] : "", "r");
    if (!sc) return 1;
    mc6847_init(&v);
    spcm_init(&s, SPC_MODEL_1000);
    while (fgets(line, sizeof line, sc)) {
        if (sscanf(line, "rom %899s", a) == 1) spcm_load_rom(&s, rom, load(a, rom, sizeof rom));
        else if (sscanf(line, "font %899s", a) == 1) mc6847_load_font(&v, fontb, load(a, fontb, sizeof fontb));
        else if (sscanf(line, "tape %899s", a) == 1) tn = load(a, tape, sizeof tape);
        else if (sscanf(line, "end %u", &end) == 1) {}
        else if (nk < 4000 && sscanf(line, "key %u %d %d %d", &keys[nk].f, &keys[nk].line, &keys[nk].bit, &keys[nk].down) == 4) nk++;
    }
    spcm_reset(&s);
    if (tn) spcm_tape_insert(&s, tape, (uint32_t)tn);
    uint64_t rh = 0xCBF29CE484222325ull, recorded = 0;
    int k = 0;
    for (unsigned f = 0; f < end; f++) {
        for (; k < nk && keys[k].f <= f; k++) spcm_key(&s, keys[k].line, keys[k].bit, keys[k].down);
        s.psg.buf_n = 0;
        spcm_run_frame(&s);
        psg_sync(&s.psg, s.cpu.cycles);
        uint64_t vh = 0xCBF29CE484222325ull, ah = 0xCBF29CE484222325ull;
        mc6847_render(&v, s.vram, s.gmode, fb);
        fnv(&vh, fb, sizeof fb);
        fnv(&ah, s.psg.buf, (size_t)s.psg.buf_n * 2);
        uint8_t tmp[256];
        int n;
        while ((n = spcm_tape_take_rec(&s, tmp, sizeof tmp)) > 0) { recorded += (uint64_t)n; fnv(&rh, tmp, (size_t)n); }
        printf("%u pc=%04X t=%llu v=%016llX a=%016llX n=%d tape=%llu rec=%llu:%016llX\n", f, s.cpu.pc, (unsigned long long)s.cpu.cycles,
               (unsigned long long)vh, (unsigned long long)ah, s.psg.buf_n, (unsigned long long)s.tape_bit, (unsigned long long)recorded, (unsigned long long)rh);
    }
    return 0;
}
