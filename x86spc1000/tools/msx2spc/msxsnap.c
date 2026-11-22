/* 만든이: KimTaeWoo */
/* msxsnap.c - MSX BLOAD 테이프(.cas)를 평평한 64 KB + VRAM 16 KB 에서 돌려 게임이 안정되면 상태(RAM·VRAM·VDP·PSG·CPU)를 저장 (0.13.9)
 *   빌드: gcc -O2 -I../../src msxsnap.c ../../src/z80.c -o msxsnap
 *   사용: msxsnap <cas> <프레임수> <스냅샷.snap> [B]   (인수 B: 테이프의 BLOAD 파일을 하나 더 (Frogger 처럼 로더 + 본체) 이어 읽게 함)
 *   스냅샷 형식(리틀 엔디언): "MXSN" | af bc de hl ix iy af' bc' de' hl' sp pc (각 2바이트) | i r iff1 iff2 im (1바이트씩) | VDP 레지스터 8 | PSG 레지스터 16 | RAM 65536 | VRAM 16384 | 쓴 RAM 표시 65536
 *   로더가 부르는 카세트 BIOS(TAPION 00E1·TAPIN 00E4·TAPIOF 00E7)에는 .cas 의 나머지 블록을 바이트열로 공급한다. */
#include "z80.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <stdint.h>

static uint8_t mem[65536], written[65536], vram[16384];
static uint8_t cas[1 << 20]; static size_t cas_n, tp;
static Z80 z; static uint16_t cur_pc;
static uint8_t vdpreg[8], psg[16];
static int latch = -1, vwr = 1; static unsigned vaddr; static uint8_t vrb;
static unsigned bios_cnt[0x200]; static uint16_t bios_from[0x200]; static unsigned tape_n;
typedef struct { uint16_t pc; uint8_t port; int w; unsigned n; } IoRec; static IoRec rec[512]; static int nrec;
static unsigned pcfreq[65536], isr_n; static int press = -1, done;
static const uint8_t HDR[8] = { 0x1f, 0xa6, 0xde, 0xba, 0xcc, 0x13, 0x7d, 0x74 };

static void note(uint16_t port, int w) {
    port &= 0xFF; for (int i = 0; i < nrec; i++) if (rec[i].pc == cur_pc && rec[i].port == port && rec[i].w == w) { rec[i].n++; return; }
    if (nrec < 512) rec[nrec++] = (IoRec){ cur_pc, (uint8_t)port, w, 1 };
}
/* ---- VDP (TMS9918) ---- */
static void vdp_ctrl(uint8_t v) {
    if (latch < 0) { latch = v; return; }
    if (v & 0x80) vdpreg[v & 7] = (uint8_t)latch;
    else { vaddr = (unsigned)(latch | (v & 0x3F) << 8); vwr = (v & 0x40) != 0; if (!vwr) { vrb = vram[vaddr & 0x3FFF]; vaddr = (vaddr + 1) & 0x3FFF; } }
    latch = -1;
}
static void vdp_wdata(uint8_t v) { latch = -1; vram[vaddr & 0x3FFF] = v; vaddr = (vaddr + 1) & 0x3FFF; }
static uint8_t vdp_rdata(void) { latch = -1; uint8_t r = vrb; vrb = vram[vaddr & 0x3FFF]; vaddr = (vaddr + 1) & 0x3FFF; return r; }
static void set_wr(unsigned a) { vdp_ctrl((uint8_t)a); vdp_ctrl((uint8_t)(0x40 | (a >> 8 & 0x3F))); }
static void set_rd(unsigned a) { vdp_ctrl((uint8_t)a); vdp_ctrl((uint8_t)(a >> 8 & 0x3F)); }

static uint8_t rd(void *c, uint16_t a) { (void)c; return mem[a]; }
static unsigned watch_a = 0xFFFFFFFF; static int watch_n;
static void wr(void *c, uint16_t a, uint8_t v) { (void)c; if (a == watch_a && watch_n < 30 && mem[a] != v) { watch_n++; fprintf(stderr, "WATCH %04X <- %02X (was %02X) pc=%04X\n", a, v, mem[a], z.pc); } mem[a] = v; written[a] = 1; }   /* WATCH=번지(16진): 그 번지가 바뀔 때 PC 를 출력 */
static int kbsel; static int randkey;
/* 8 행(스페이스·방향키) 값 (눌림 = 0): PRESS 구간은 스페이스, RANDKEY 는 일정 간격으로 무작위 */
static uint8_t keys8(void) {
    if (press >= 0 && done >= press && done < press + 30) return 0xFE;
    if (randkey && done > randkey) { static unsigned s = 12345; static int last = -1; static uint8_t v = 0xFF; if (done / 25 != last) { last = done / 25; s = s * 1103515245u + 12345u; uint8_t r = (uint8_t)(s >> 16); v = 0xFF; if (r & 1) v &= 0xFE; if (r & 2) v &= 0xEF; if (r & 4) v &= 0xDF; if (r & 8) v &= 0xBF; if (r & 16) v &= 0x7F; if (!(r & 0xE0)) v = 0xFF; } return v; }
    return 0xFF;
}
static uint8_t ior(void *c, uint16_t p) { (void)c; note(p, 0); p &= 0xFF; if (p == 0x99) { latch = -1; return 0x80; } if (p == 0x98) return vdp_rdata(); if (p == 0xA9) return kbsel == 8 ? keys8() : 0xFF; return 0xFF; }
static void iow(void *c, uint16_t p, uint8_t v) { (void)c; note(p, 1); p &= 0xFF; if (p == 0x98) vdp_wdata(v); else if (p == 0x99) vdp_ctrl(v); else if (p == 0xAA) kbsel = v & 15; }
static void ret(void) { z.pc = (uint16_t)(mem[z.sp.w] | mem[z.sp.w + 1] << 8); z.sp.w += 2; }

static void tape_next_block(void) { for (size_t i = (tp + 7) & ~(size_t)7; i + 8 <= cas_n; i += 8) if (!memcmp(cas + i, HDR, 8)) { tp = i + 8; return; } tp = cas_n; }
static int tape_byte(void) { if (tp >= cas_n) return -1; if ((tp & 7) == 0 && tp + 8 <= cas_n && !memcmp(cas + tp, HDR, 8)) tp += 8; return cas[tp++]; }

/* BLOAD 파일 하나를 메모리에 올리고 실행 주소를 돌려줌 (tp 는 파일 머리 블록 앞) */
static int bload(unsigned *exec) {
    size_t i = (tp + 7) & ~(size_t)7;
    while (i + 8 <= cas_n && memcmp(cas + i, HDR, 8) != 0) i += 8;                       /* 파일 머리 블록 머리 */
    if (i + 8 > cas_n) return 0;
    i += 8 + 16;                                                                           /* 머리(8) + D0×10 + 이름 6 */
    while (i + 8 <= cas_n && memcmp(cas + i, HDR, 8) != 0) i += 8;                         /* 본문 블록 머리 */
    tp = i + 8; uint8_t seg[6]; for (int k = 0; k < 6; k++) seg[k] = (uint8_t)tape_byte();
    unsigned s = seg[0] | seg[1] << 8, e = seg[2] | seg[3] << 8; *exec = seg[4] | seg[5] << 8;
    for (unsigned a = s; a <= e; a++) { int b = tape_byte(); if (b < 0) break; mem[a] = (uint8_t)b; }
    fprintf(stderr, "BLOAD %04X-%04X 실행 %04X\n", s, e, *exec);
    return 1;
}

int main(int argc, char **argv)
{
    FILE *f = fopen(argv[1], "rb"); cas_n = fread(cas, 1, sizeof cas, f); fclose(f);
    int frames = atoi(argv[2]); int two = argc > 4 && argv[4][0] == 'B'; press = getenv("PRESS") ? atoi(getenv("PRESS")) : -1;
    unsigned exec = 0, exec2 = 0; tp = 0;
    randkey = getenv("RANDKEY") ? atoi(getenv("RANDKEY")) : 0;
    if (getenv("WATCH")) watch_a = (unsigned)strtoul(getenv("WATCH"), 0, 16);
    if (!bload(&exec)) { fprintf(stderr, "BLOAD 파일 없음\n"); return 1; }
    size_t after_first = tp;
    if (two) { if (!bload(&exec2)) { fprintf(stderr, "둘째 BLOAD 파일 없음\n"); return 1; } exec = exec2; tp = after_first; }
    for (int a = 0; a < 0x4000; a++) if (!written[a] && mem[a] == 0) mem[a] = 0xC9;
    static const uint8_t isr[] = { 0xF5, 0xDB, 0x99, 0xCD, 0x9A, 0xFD, 0xCD, 0x9F, 0xFD, 0xF1, 0xFB, 0xED, 0x4D };
    memcpy(mem + 0x38, isr, sizeof isr);
    for (int a = 0xFD9A; a < 0xFFCA; a++) if (mem[a] == 0) mem[a] = 0xC9;
    mem[6] = mem[7] = 0x98; mem[0xFCC1] = 0x80;
    memset(written, 0, sizeof written);
    z80_init(&z); z80_reset(&z); z.mem_read = rd; z.mem_write = wr; z.io_read = ior; z.io_write = iow; z.int_hold = 1; z.int_vec = 0xFF;
    z.pc = (uint16_t)exec; z.sp.w = 0xF380;
    uint64_t cyc = 59736, next = cyc; done = 0; unsigned snap_pc = 0;
    int snapped = 0;
    while (1) {
        cur_pc = z.pc;
        if (z.pc < 0x200 && z.pc != 0x38 && !(z.pc > 0x38 && z.pc < 0x46)) {
            bios_cnt[z.pc]++; if (!bios_from[z.pc]) bios_from[z.pc] = (uint16_t)(mem[z.sp.w] | mem[z.sp.w + 1] << 8);
            switch (z.pc) {
            case 0x0047: vdpreg[z.bc.b.l & 7] = z.bc.b.h; z.iff1 = z.iff2 = 1; ret(); continue;           /* WRTVDP: 실제 BIOS 는 끝에 EI (갤러그는 프레임 처리를 WRTVDP 로 끝내 인터럽트를 다시 켬) */
            case 0x004A: set_rd(z.hl.w); z.af.b.h = vdp_rdata(); ret(); continue;                           /* RDVRM */
            case 0x004D: set_wr(z.hl.w); vdp_wdata(z.af.b.h); ret(); continue;                              /* WRTVRM */
            case 0x0050: set_rd(z.hl.w); ret(); continue;                                                   /* SETRD */
            case 0x0053: set_wr(z.hl.w); ret(); continue;                                                   /* SETWRT */
            case 0x0056: { set_wr(z.hl.w); unsigned n = z.bc.w; for (unsigned k = 0; k < n; k++) vdp_wdata(z.af.b.h); ret(); continue; }   /* FILVRM */
            case 0x0059: { set_rd(z.hl.w); unsigned n = z.bc.w; for (unsigned k = 0; k < n; k++) { mem[(uint16_t)(z.de.w + k)] = vdp_rdata(); written[(uint16_t)(z.de.w + k)] = 1; } ret(); continue; }   /* LDIRMV */
            case 0x005C: { set_wr(z.de.w); unsigned n = z.bc.w; for (unsigned k = 0; k < n; k++) vdp_wdata(mem[(uint16_t)(z.hl.w + k)]); ret(); continue; }   /* LDIRVM */
            case 0x0093: psg[z.af.b.h & 15] = z.de.b.l; ret(); continue;                                    /* WRTPSG */
            case 0x0096: { int r = z.af.b.h & 15; z.af.b.h = r == 14 ? ((press >= 0 && done >= press && done < press + 30 && getenv("PRESSJ")) ? 0xEF : 0xFF) : psg[r]; ret(); continue; }   /* RDPSG: R14 = 조이스틱 (PRESSJ 가 있으면 PRESS 동안 버튼 A 눌림) */
            case 0x0138: z.af.b.h = 0; ret(); continue;
            case 0x00E1: tape_next_block(); z.af.b.l &= (uint8_t)~1; ret(); continue;                       /* TAPION */
            case 0x00E4: { int b = tape_byte(); tape_n++; if (b < 0) z.af.b.l |= 1; else { z.af.b.h = (uint8_t)b; z.af.b.l &= (uint8_t)~1; } ret(); continue; }   /* TAPIN */
            case 0x00E7: ret(); continue;                                                                   /* TAPIOF */
            case 0x0141: z.af.b.h = z.af.b.h == 8 ? keys8() : 0xFF; ret(); continue;   /* SNSMAT (PRESS=프레임: 그때부터 30 프레임 스페이스(8 행 bit0) 눌림, RANDKEY=프레임: 그 뒤 무작위 키) */
            case 0x00D5: z.af.b.h = 0; ret(); continue;                                                     /* GTSTCK */
            case 0x00D8: z.af.b.h = 0; ret(); continue;                                                     /* GTTRIG */
            default: ret(); continue;
            }
        }
        if (z.pc == 0x38) isr_n++;
        if (done >= frames) pcfreq[z.pc]++;
        z80_step(&z);
        if (z.cycles >= next) { next += cyc; done++; z80_set_int(&z, 1); }
        if (done >= frames + 4) {                                      /* 게임이 안정된 뒤 4 프레임 동안 PC 빈도를 모으고, 가장 흔한 PC(= 대기 반복문)에서 상태를 찍음 */
            if (!snap_pc) { unsigned best = 0, bc = 0; for (unsigned a = 0; a < 65536; a++) if (pcfreq[a] > bc) { bc = pcfreq[a]; best = a; } snap_pc = best; fprintf(stderr, "대기 반복문 PC %04X (%u 번)\n", best, bc); }
            if (z.pc == snap_pc && z.sp.w >= 0xC000) { snapped = 1; break; }       /* 인터럽트가 꺼진 대기(VDP 상태 비트 기다림)도 그대로 저장 */
        }
        if (done > frames + 200) break;
    }
    if (!snapped) { fprintf(stderr, "상태를 못 찍음 (pc=%04X iff1=%d)\n", z.pc, z.iff1); return 2; }
    fprintf(stderr, "상태 저장: pc=%04X sp=%04X iff1=%d im=%d  인터럽트 %u 번  테이프 읽은 바이트 %u / %zu\n", z.pc, z.sp.w, z.iff1, z.im, isr_n, tape_n, cas_n);
    FILE *o = fopen(argv[3], "wb"); fwrite("MXSN", 1, 4, o);
    uint16_t regs[12] = { z.af.w, z.bc.w, z.de.w, z.hl.w, z.ix.w, z.iy.w, z.af_.w, z.bc_.w, z.de_.w, z.hl_.w, z.sp.w, z.pc };
    fwrite(regs, 2, 12, o); uint8_t m[5] = { z.i, z.r, z.iff1, z.iff2, z.im }; fwrite(m, 1, 5, o);
    fwrite(vdpreg, 1, 8, o); fwrite(psg, 1, 16, o); fwrite(mem, 1, 65536, o); fwrite(vram, 1, 16384, o); fwrite(written, 1, 65536, o); fclose(o);
    printf("--- BIOS 호출\n");
    for (int a = 0; a < 0x200; a++) if (bios_cnt[a] && a != 0x38 && !(a > 0x38 && a < 0x46)) printf("  %04X x%u (첫 호출 위치 %04X)\n", a, bios_cnt[a], bios_from[a]);
    printf("--- VDP 레지스터: "); for (int k = 0; k < 8; k++) printf("%02X ", vdpreg[k]); printf("\n--- 안정된 뒤(게임 코드)의 입출력 명령은 아래 'PC' 가 로더(C0xx 등)가 아닌 것만 중요\n");
    for (int k = 0; k < nrec; k++) printf("  PC=%04X port=%02X %s x%u\n", rec[k].pc, rec[k].port, rec[k].w ? "OUT" : "IN ", rec[k].n);
    return 0;
}
