#include "spc1500.h"
#include "spcfdd.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static uint8_t buf[65536], font[32768], diskbuf[1 << 20];
static Spc15 s;
Spc15 *gs = &s;
static SpcFdd fdd;
static int nhit;
static int curframe, nw_attr, nw_txt;
static void onio(void *u, int w, uint16_t port, uint8_t v);
static uint8_t wr[65536];
static void onw(void *u, uint16_t a, uint8_t v, uint16_t pc){(void)u;(void)v;(void)pc;wr[a]=1;}

static size_t load(const char *dir, const char *name, uint8_t *b, size_t cap)
{
    char p[600]; snprintf(p, sizeof p, "%s/%s", dir, name);
    FILE *f = fopen(p, "rb"); if (!f) return 0;
    size_t n = fread(b, 1, cap, f); fclose(f); return n;
}
static void onio(void *u, int w, uint16_t port, uint8_t v)
{
    extern Spc15 *gs; (void)u;
    if (!w && port == 0x1B00 && curframe >= 51800 && curframe < 52000) { static int rc; if (rc < 30) { rc++; printf("RD1B sel=%d v=?? pc=%04X f%d\n", gs->psg_sel, gs->cpu.pc, curframe); } }
    if (!w || curframe < 20000) return;
    { static int pc_n; if (port >= 0x1400 && port < 0x1800 && curframe < 51000 && pc_n < 40) { pc_n++; printf("PCGW %04X=%02X pc=%04X f%d\n", port, v, gs->cpu.pc, curframe); } }
    { static int hc; if (port >= 0x2000 && port < 0x2800 && (v & 0xC0) && hc < 6) { hc++; printf("HIATTR %04X=%02X pc=%04X f%d\n", port, v, gs->cpu.pc, curframe); } }
    { static int la = -1, lt = -1, cnt; int isA = port >= 0x2000 && port < 0x2800, isT = port >= 0x3000 && port < 0x3800;
      if ((isA || isT) && curframe < 51000) { int *l = isA ? &la : &lt; if (v != *l) { if (isA && cnt < 90) printf("%s %04X=%02X pc=%04X f%d\n", isA ? "A" : "T", port, v, gs->cpu.pc, curframe); cnt++; *l = v; } } }
}
/* usage: x1w dir disk maxframes typeframe "text" watch1,watch2,... [maxhits] */
int main(int argc, char **argv)
{
    const char *dir = argv[1], *disk = argv[2];
    int maxframes = atoi(argv[3]);
    int typeframe = atoi(argv[4]);
    const char *text = argv[5];
    unsigned watch[32]; int nw = 0;
    char *w = strdup(argv[6]);
    for (char *t = strtok(w, ","); t && nw < 32; t = strtok(0, ",")) watch[nw++] = (unsigned)strtoul(t, 0, 16);
    int maxhits = argc > 7 ? atoi(argv[7]) : 100;
    spc15_init(&s, S15_DIP_COL80 | S15_DIP_KOREAN | S15_DIP_VRES400);
    size_t n = load(dir, "ipl.rom", buf, sizeof buf); spc15_load_rom(&s, 0, buf, n);
    n = load(dir, "basic.rom", buf, sizeof buf); spc15_load_rom(&s, 1, buf, n);
    const char *fn[4] = { "ss150fnt.bin", "ss151fnt.bin", "ss152fnt.bin", "ss153fnt.bin" };
    for (int i = 0; i < 4; i++) load(dir, fn[i], font + 0x2000 * i, 0x2000);
    spc15_load_rom(&s, 2, font, sizeof font);
    spc15_reset(&s);
    spcfdd_init(&fdd); fdd.us_off = 1;
    FILE *df = fopen(disk, "rb"); uint32_t dn = (uint32_t)fread(diskbuf, 1, sizeof diskbuf, df); fclose(df);
    spc15_tape_insert(&s, diskbuf, dn);
    s.on_io = onio; s.on_io_user = 0;
    s.fdd = &fdd; s.on_mem_write = onw; s.on_mem_user = 0;
    int frame = 0, tpos = 0, tdown = 0, tnext = typeframe; int tl = (int)strlen(text);
    extern int spc15_ascii_key(int, void *);
    for (long st = 0; st < 2000000000L && frame < maxframes; st++) {
        if (s.frame_count != (uint64_t)frame) {
            frame = (int)s.frame_count; curframe = frame;
            
            
            if (frame == 29500) memset(wr, 0, sizeof wr);
            if (frame == 51200) spc15_key(&s, 1, 2, 1);
            if (frame == 51208) spc15_key(&s, 1, 2, 0);
            if (frame == 51900) s.joy = 8;
            if (frame == 52150) s.joy = 0;
            if (frame >= 50010 && frame < 50140 && frame % 2 == 0) { int an = 0, tn = 0; for (int k = 0; k < 1000; k++) { if (s.vram[k] & 0x20) an++; if (s.vram[0x1000 + k] != 0x20 && s.vram[0x1000 + k]) tn++; } printf("F%d a0=%02X a500=%02X t0=%02X attr20=%d textnb=%d pc=%04X\n", frame, s.vram[0], s.vram[500], s.vram[0x1000], an, tn, s.cpu.pc); }
            if (frame == 50000) spc15_key(&s, 5, 7, 1);
            if (frame == 50008) spc15_key(&s, 5, 7, 0);
            if (frame >= tnext && tpos < tl) {
                struct { uint8_t row, bit, shift; } k;
                static int cur_row, cur_bit, cur_shift;
                if (!tdown) {
                    if (spc15_ascii_key((unsigned char)text[tpos], &k)) {
                        cur_row = k.row; cur_bit = k.bit; cur_shift = k.shift;
                        if (cur_shift) spc15_key(&s, 0, 1, 1);
                        spc15_key(&s, cur_row, cur_bit, 1); tdown = 1; tnext = frame + 6;
                    } else { tpos++; tnext = frame; }
                } else {
                    spc15_key(&s, cur_row, cur_bit, 0); if (cur_shift) spc15_key(&s, 0, 1, 0);
                    tdown = 0; tpos++; tnext = frame + 8;
                }
            }
        }
        for (int i = 0; i < nw; i++)
            if (s.cpu.pc == watch[i] && nhit < maxhits) {
                printf("f%d HIT %04X A=%02X BC=%04X DE=%04X HL=%04X SP=%04X iff=%d im=%d dbl=%d\n", frame, watch[i], s.cpu.af.b.h, s.cpu.bc.w, s.cpu.de.w, s.cpu.hl.w, s.cpu.sp.w, s.cpu.iff1, s.cpu.im, s.dbl);
                printf("   stk %02X%02X %02X%02X %02X%02X %02X%02X\n", s.ram[s.cpu.sp.w+1], s.ram[s.cpu.sp.w], s.ram[s.cpu.sp.w+3], s.ram[s.cpu.sp.w+2], s.ram[s.cpu.sp.w+5], s.ram[s.cpu.sp.w+4], s.ram[s.cpu.sp.w+7], s.ram[s.cpu.sp.w+6]);
            }
        { static uint8_t pv = 0; uint8_t cv = s.ram_sel; if (cv != pv && frame > 405) { printf("RAMSEL %02X->%02X at pc=%04X frame %d BC=%04X HL=%04X DE=%04X\n", pv, cv, s.cpu.pc, frame, s.cpu.bc.w, s.cpu.hl.w, s.cpu.de.w); pv = cv; } }
        { static uint16_t lp; static int once; if (!once && s.cpu.pc == 0x0199 && frame > 50010) { once = 1; printf("ENTER %04X from %04X SP=%04X f%d stk: %02X%02X %02X%02X %02X%02X\n", s.cpu.pc, lp, s.cpu.sp.w, frame, s.ram[s.cpu.sp.w+1], s.ram[s.cpu.sp.w], s.ram[s.cpu.sp.w+3], s.ram[s.cpu.sp.w+2], s.ram[s.cpu.sp.w+5], s.ram[s.cpu.sp.w+4]); } lp = s.cpu.pc; { static uint16_t rg[40]; static int ri; static uint16_t pl; if (s.cpu.pc != pl+1 && s.cpu.pc != pl+2 && s.cpu.pc != pl+3) { rg[ri++ % 40] = s.cpu.pc; } pl = s.cpu.pc; if (once == 1) { once = 2; for (int k = 0; k < 40; k++) printf("%04X ", rg[(ri + k) % 40]); printf("\n"); } } }
        spc15_step(&s);
    }
    { int cnt[3] = {0}; for (int p = 0; p < 3; p++) for (int k = 0; k < 0x800; k++) if (s.pcg[p][k]) cnt[p]++; printf("PCGnz %d %d %d codes:", cnt[0], cnt[1], cnt[2]); for (int c = 0; c < 256; c++) { int nz = 0; for (int p = 0; p < 3; p++) for (int k = 0; k < 8; k++) if (s.pcg[p][c * 8 + k]) nz = 1; if (nz) printf(" %02X", c); } printf("'+bs+'n"); }
    { for (int r = 0; r < 25; r += 4) { printf("A%02d:", r); for (int c = 0; c < 40; c++) printf("%02X", s.vram[r * 40 + c]); printf("\nT%02d:", r); for (int c = 0; c < 40; c++) printf("%02X", s.vram[0x1000 + r * 40 + c]); printf("\n"); } }
    printf("end frame=%d pc=%04X SP=%04X iff=%d im=%d\n", frame, s.cpu.pc, s.cpu.sp.w);
    { const char *k = "COPY    TXT"; for (uint32_t i = 0; i + 11 < dn; i++) if (!memcmp(diskbuf + i, k, 11)) { printf("FOUND COPY.TXT at %X\n", i); break; } }
    { int a = 0x8000; while (a < 0x10000) { if (!wr[a]) { int b = a; while (b < 0x10000 && !wr[b]) b++; if (b - a >= 48) printf("UNWRITTEN %04X-%04X (%d)\n", a, b - 1, b - a); a = b; } else a++; } }
    int cols = 80, rows = 25;
    for (int r = 0; r < rows; r++) {
        char line[200]; int k = 0;
        for (int c = 0; c < cols; c++) { uint8_t ch = s.vram[0x1000 + r * cols + c]; line[k++] = (ch >= 0x20 && ch < 0x7F) ? (char)ch : (ch == 0 ? ' ' : '.'); }
        line[k] = 0; while (k > 0 && line[k - 1] == ' ') line[--k] = 0;
        printf("|%s\n", line);
    }
    return 0;
}











