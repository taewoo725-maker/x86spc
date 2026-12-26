/* 비교 실행기 (C 판 = 정답지). x86spc1000/src 를 그대로 링크한다. 시나리오를 읽고 프레임마다 한 줄 */
#include "mc6847.h"
#include "spc.h"
#include "spcfdd.h"
#include "spcvdp.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static uint8_t tape[4 << 20];
static Spc s;
static uint32_t fb[MC6847_W * MC6847_H];
static VDP card;
static SpcFdd fdd;
static uint8_t fddrom[4096], disk[1 << 20];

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
    static struct { unsigned f; int line, bit, down; } keys[4000], joys[4000];
    int nj = 0, has_vdp = 0, has_fdd = 0, d88 = 0; size_t dn = 0;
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
        else if (!strncmp(line, "vdp", 3)) has_vdp = 1;
        else if (sscanf(line, "fdd %899s", a) == 1) { spcfdd_init(&fdd); spcfdd_load_rom(&fdd, fddrom, load(a, fddrom, sizeof fddrom)); has_fdd = 1; }
        else if (sscanf(line, "disk %899s", a) == 1) { dn = load(a, disk, sizeof disk); d88 = strstr(a, ".d88") != 0; }
        else if (nj < 4000 && sscanf(line, "joy %u %d", &joys[nj].f, &joys[nj].down) == 2) nj++;
        else if (nk < 4000 && sscanf(line, "key %u %d %d %d", &keys[nk].f, &keys[nk].line, &keys[nk].bit, &keys[nk].down) == 4) nk++;
    }
    if (has_vdp) spcvdp_attach(&s, &card);
    if (has_fdd) spcm_attach_fdd(&s, &fdd);
    spcm_reset(&s);
    if (dn) { if (d88) spcfdd_insert_d88(&fdd, 0, disk, (uint32_t)dn); else spcfdd_insert(&fdd, 0, disk, (uint32_t)dn, 0); }
    int j = 0;
    if (tn) spcm_tape_insert(&s, tape, (uint32_t)tn);
    uint64_t rh = 0xCBF29CE484222325ull, recorded = 0;
    int k = 0;
    for (unsigned f = 0; f < end; f++) {
        for (; k < nk && keys[k].f <= f; k++) spcm_key(&s, keys[k].line, keys[k].bit, keys[k].down);
        for (; j < nj && joys[j].f <= f; j++) s.joy = (uint8_t)joys[j].down;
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
        uint64_t ch = 0xCBF29CE484222325ull, dh = 0xCBF29CE484222325ull;
        if (has_vdp) {
            for (int y = 0; y < 192; y++) for (int x = 0; x < 256; x++) fnv(&ch, &card.fb[y][x * 2], 1);
            fnv(&ch, card.reg, 8); fnv(&ch, &card.stat[0], 1); fnv(&ch, card.vram, 16384);
        }
        if (dn && (f + 1 == end || f % 100 == 0)) fnv(&dh, disk, dn);
        printf("card=%016llX disk=%016llX ", (unsigned long long)ch, (unsigned long long)dh);
        printf("%u pc=%04X t=%llu v=%016llX a=%016llX n=%d tape=%llu rec=%llu:%016llX\n", f, s.cpu.pc, (unsigned long long)s.cpu.cycles,
               (unsigned long long)vh, (unsigned long long)ah, s.psg.buf_n, (unsigned long long)s.tape_bit, (unsigned long long)recorded, (unsigned long long)rh);
    }
    return 0;
}
