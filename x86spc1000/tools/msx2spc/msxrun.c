/* 만든이: KimTaeWoo */
/* msxrun.c - MSX BLOAD 프로그램(.cas)을 평평한 64 KB 에서 돌려 BIOS 호출·입출력·메모리 쓰기를 기록하고, 끝난 메모리를 저장 (분석용 하니스)
 * 빌드: gcc -O2 -I../../src msxrun.c ../../src/z80.c -o msxrun
 * 사용: msxrun <cas> <적재주소16진> <실행주소16진> <프레임수> <메모리저장.bin> [TAPE=테이프 데이터 시작 오프셋]
 *   MSX 카세트 BIOS(TAPION 00E1·TAPIN 00E4·TAPIOF 00E7)에는 .cas 의 나머지 블록을 바이트열로 공급한다. */
#include "z80.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <stdint.h>

static uint8_t mem[65536], written[65536];
static uint8_t cas[1 << 20]; static size_t cas_n;
static size_t tp;                                          /* 테이프 읽기 위치 (바이트열: 블록 머리 8 바이트는 건너뜀) */
static uint16_t cur_pc;
static Z80 z;
static unsigned bios_cnt[0x200]; static uint16_t bios_from[0x200];
static unsigned tap_in_n;
typedef struct { uint16_t pc; uint8_t port; int w; unsigned n; } IoRec; static IoRec rec[512]; static int nrec;
static uint8_t vdpreg[8]; static int latch = -1; static unsigned vdp_data_w, vdp_ctrl_w;
static const uint8_t HDR[8] = { 0x1f, 0xa6, 0xde, 0xba, 0xcc, 0x13, 0x7d, 0x74 };

static void note(uint16_t port, int w) {
    port &= 0xFF;
    for (int i = 0; i < nrec; i++) if (rec[i].pc == cur_pc && rec[i].port == port && rec[i].w == w) { rec[i].n++; return; }
    if (nrec < 512) rec[nrec++] = (IoRec){ cur_pc, (uint8_t)port, w, 1 };
}
static uint8_t rd(void *c, uint16_t a) { (void)c; return mem[a]; }
static void wr(void *c, uint16_t a, uint8_t v) { (void)c; mem[a] = v; written[a] = 1; }
static uint8_t ior(void *c, uint16_t p) { (void)c; note(p, 0); p &= 0xFF; if (p == 0x99) { latch = -1; return 0x80; } return 0xFF; }
static void iow(void *c, uint16_t p, uint8_t v) { (void)c; note(p, 1); p &= 0xFF; if (p == 0x98) vdp_data_w++; if (p == 0x99) { vdp_ctrl_w++; if (latch < 0) latch = v; else { if (v & 0x80) vdpreg[v & 7] = (uint8_t)latch; latch = -1; } } }
static void ret(void) { z.pc = (uint16_t)(mem[z.sp.w] | mem[z.sp.w + 1] << 8); z.sp.w += 2; }

/* 테이프: 다음 블록 머리(1F A6 DE BA CC 13 7D 74)를 찾아 그 뒤부터 바이트를 준다 */
static void tape_next_block(void) {
    for (size_t i = (tp + 7) & ~(size_t)7; i + 8 <= cas_n; i += 8) if (!memcmp(cas + i, HDR, 8)) { tp = i + 8; return; }
    tp = cas_n;
}
static int tape_byte(void) {
    if (tp >= cas_n) return -1;
    if ((tp & 7) == 0 && tp + 8 <= cas_n && !memcmp(cas + tp, HDR, 8)) tp += 8;   /* 블록 사이 머리 건너뜀 */
    return cas[tp++];
}

int main(int argc, char **argv)
{
    FILE *f = fopen(argv[1], "rb"); cas_n = fread(cas, 1, sizeof cas, f); fclose(f);
    unsigned load = (unsigned)strtoul(argv[2], 0, 16), exec = (unsigned)strtoul(argv[3], 0, 16); int frames = atoi(argv[4]);
    /* 첫 파일(BLOAD)을 메모리에 올림: 첫 블록 머리 뒤 16 바이트가 파일 머리(D0×10 + 이름 6), 그 뒤 블록들이 본문 (start end exec + 데이터) */
    size_t i = 8; /* 첫 HDR */ i += 16;                                                  /* 파일 머리 블록 */
    while (i + 8 <= cas_n && memcmp(cas + i, HDR, 8) != 0) i++;                            /* 첫 본문 블록 머리까지 */
    tp = i + 8; uint8_t seg[6]; for (int k = 0; k < 6; k++) seg[k] = (uint8_t)tape_byte();
    unsigned s = seg[0] | seg[1] << 8, e = seg[2] | seg[3] << 8;
    for (unsigned a = s; a <= e; a++) { int b = tape_byte(); if (b < 0) break; mem[a] = (uint8_t)b; }
    fprintf(stderr, "적재 %04X-%04X (파일 머리의 실행 %04X)\n", s, e, seg[4] | seg[5] << 8);
    (void)load;
    for (int a = 0; a < 0x4000; a++) mem[a] = 0xC9;
    static const uint8_t isr[] = { 0xF5, 0xDB, 0x99, 0xCD, 0x9A, 0xFD, 0xCD, 0x9F, 0xFD, 0xF1, 0xFB, 0xED, 0x4D };
    memcpy(mem + 0x38, isr, sizeof isr);
    for (int a = 0xFD9A; a < 0xFFCA; a++) mem[a] = 0xC9;
    mem[6] = mem[7] = 0x98; mem[0xFCC1] = 0x80;
    z80_init(&z); z80_reset(&z); z.mem_read = rd; z.mem_write = wr; z.io_read = ior; z.io_write = iow; z.int_hold = 1; z.int_vec = 0xFF;
    z.pc = (uint16_t)exec; z.sp.w = 0xF380;
    uint64_t cyc = 59736, next = cyc; int done = 0; int tapeoff = 0;
    while (done < frames) {
        cur_pc = z.pc;
        if (z.pc < 0x200 && z.pc != 0x38 && !(z.pc > 0x38 && z.pc < 0x46)) {
            bios_cnt[z.pc]++; if (!bios_from[z.pc]) bios_from[z.pc] = (uint16_t)(mem[z.sp.w] | mem[z.sp.w + 1] << 8);
            switch (z.pc) {
            case 0x0047: vdpreg[z.bc.b.l & 7] = z.bc.b.h; ret(); continue;
            case 0x0138: z.af.b.h = 0; ret(); continue;
            case 0x00E1: tape_next_block(); z.af.b.l &= (uint8_t)~1; ret(); continue;                    /* TAPION: 성공(캐리 0) */
            case 0x00E4: { int b = tape_byte(); tap_in_n++; if (b < 0) { z.af.b.l |= 1; } else { z.af.b.h = (uint8_t)b; z.af.b.l &= (uint8_t)~1; } ret(); continue; }   /* TAPIN */
            case 0x00E7: tapeoff++; ret(); continue;                                                    /* TAPIOF */
            case 0x0141: z.af.b.h = 0xFF; ret(); continue;
            case 0x00D5: z.af.b.h = 0; ret(); continue;
            case 0x00D8: z.af.b.h = 0; ret(); continue;
            default: ret(); continue;
            }
        }
        z80_step(&z);
        if (z.cycles >= next) { next += cyc; done++; z80_set_int(&z, 1); }
    }
    fprintf(stderr, "끝: pc=%04X sp=%04X  테이프 읽은 바이트 %u / %zu  TAPIOF %d\n", z.pc, z.sp.w, tap_in_n, cas_n, tapeoff);
    printf("--- BIOS 호출\n");
    for (int a = 0; a < 0x200; a++) if (bios_cnt[a] && a != 0x38 && !(a > 0x38 && a < 0x46)) printf("  %04X x%u (첫 호출 위치 %04X)\n", a, bios_cnt[a], bios_from[a]);
    printf("--- VDP 레지스터: "); for (int k = 0; k < 8; k++) printf("%02X ", vdpreg[k]); printf("  데이터 쓰기 %u 레지스터 쓰기 %u\n", vdp_data_w, vdp_ctrl_w);
    printf("--- 입출력 명령 (PC 포트 방향 횟수)\n");
    for (int k = 0; k < nrec; k++) printf("  PC=%04X port=%02X %s x%u\n", rec[k].pc, rec[k].port, rec[k].w ? "OUT" : "IN ", rec[k].n);
    printf("--- 쓴 메모리 영역 (바이트 수)\n");
    for (int a = 0; a < 65536; ) { if (!written[a]) { a++; continue; } int b = a; while (b < 65536 && written[b]) b++; if (b - a >= 16) printf("  %04X-%04X (%d)\n", a, b - 1, b - a); a = b; }
    if (argc > 5) { FILE *o = fopen(argv[5], "wb"); fwrite(mem, 1, 65536, o); fclose(o); }
    return 0;
}
