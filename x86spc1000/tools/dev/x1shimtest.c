/* x1shimtest.c - tools/x1fdc_shim.py 의 Z80 코드를 SD-1500A FDC 흉내(src/spcfdd.c)에 직접 돌려 보는 개발 도구.
 * 사용: x1shimtest shim.bin base_hex read_hex disk.d88 C D E B [dest_hex=8000]
 *   shim.bin = base 에 올라가는 코드 한 덩어리(읽기 진입점 read_hex). 읽은 1024 바이트의 앞부분과 레지스터·캐리를 출력한다.
 */
#include "../../src/z80.h"
#include "../../src/spcfdd.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static uint8_t ram[65536], img[2 << 20];
static Z80 cpu;
static SpcFdd fdd;
static uint8_t fctl;

static uint8_t mr(void *u, uint16_t a) { (void)u; return ram[a]; }
static void mw(void *u, uint16_t a, uint8_t v) { (void)u; ram[a] = v; }
static uint8_t ior(void *u, uint16_t p)
{
    (void)u;
    if ((p >> 8) == 0x19) { static int init; static uint8_t rows[16]; if (!init) { init = 1; const char *e = getenv("KEYROWS"); while (e && *e) { int r, v, n = 0; if (sscanf(e, "%d:%x%n", &r, &v, &n) < 2) break; rows[r & 15] = (uint8_t)v; e += n; if (*e == ',') e++; } } return rows[p & 15]; }   /* 키 행렬 (KEYROWS=행:값,...) */
    if ((p >> 8) == 0x08) return spcfdd_fdc_read(&fdd, p & 1);
    if ((p >> 8) == 0x0C) { uint8_t v = 0; if (spcfdd_fdc_irq(&fdd)) v |= 1; if (spcfdd_drive_has(&fdd, (fctl & 2) ? 1 : 0) && (fctl & 3)) v |= 2; return v; }
    return 0;
}
static void iow(void *u, uint16_t p, uint8_t v)
{
    (void)u;
    if ((p >> 8) == 0x08) spcfdd_fdc_write(&fdd, p & 1, v);
    else if ((p >> 8) == 0x0C) { if ((v & 8) && !(fctl & 8)) spcfdd_fdc_tc(&fdd); fctl = v; }
}

int main(int argc, char **argv)
{
    if (argc < 9) { fprintf(stderr, "usage: x1shimtest shim.bin base read disk.d88 C D E B [dest]\n"); return 2; }
    FILE *f = fopen(argv[1], "rb"); if (!f) return 1;
    unsigned base = (unsigned)strtoul(argv[2], 0, 16);
    size_t n = fread(ram + base, 1, 65536 - base, f); fclose(f); (void)n;
    unsigned entry = (unsigned)strtoul(argv[3], 0, 16);
    f = fopen(argv[4], "rb"); if (!f) return 1;
    uint32_t dn = (uint32_t)fread(img, 1, sizeof img, f); fclose(f);
    spcfdd_init(&fdd); fdd.us_off = 1;
    printf("insert d88: %d\n", spcfdd_insert_d88(&fdd, 0, img, dn));
    unsigned dest = argc > 9 ? (unsigned)strtoul(argv[9], 0, 16) : 0x8000;
    /* 시험 프로그램: 0x0100 에서 레지스터를 채우고 CALL entry; HALT */
    uint8_t *p = ram + 0x100;
    *p++ = 0x31; *p++ = 0x00; *p++ = 0xF0;                                 /* LD SP,F000 */
    *p++ = 0x21; *p++ = dest & 255; *p++ = dest >> 8;                      /* LD HL,dest */
    *p++ = 0x0E; *p++ = (uint8_t)atoi(argv[5]);                            /* LD C,drive */
    *p++ = 0x16; *p++ = (uint8_t)atoi(argv[6]);                            /* LD D,track */
    *p++ = 0x1E; *p++ = (uint8_t)atoi(argv[7]);                            /* LD E,sector */
    *p++ = 0x06; *p++ = (uint8_t)strtoul(argv[8], 0, 16);                  /* LD B,chk */
    *p++ = 0xCD; *p++ = entry & 255; *p++ = entry >> 8;                    /* CALL entry */
    *p++ = 0x76;                                                           /* HALT */
    z80_init(&cpu);
    cpu.mem_read = mr; cpu.mem_write = mw; cpu.io_read = ior; cpu.io_write = iow;
    z80_reset(&cpu);
    cpu.pc = 0x100;
    for (long i = 0; i < 50000000 && !cpu.halted; i++) {
        z80_step(&cpu);
        fdd.cpu.cycles = cpu.cycles; spcfdd_fdc_run(&fdd, cpu.cycles);
    }
    printf("halted=%d pc=%04X A=%02X flags=%02X (carry=%d) HL=%04X DE=%04X BC=%04X SP=%04X\n", cpu.halted, cpu.pc, cpu.af.b.h, cpu.af.b.l, cpu.af.b.l & 1, cpu.hl.w, cpu.de.w, cpu.bc.w, cpu.sp.w);
    printf("data:");
    for (int i = 0; i < 16; i++) printf(" %02X", ram[dest + i]);
    printf(" ... last: %02X %02X\n", ram[dest + 1022], ram[dest + 1023]);
    return 0;
}
