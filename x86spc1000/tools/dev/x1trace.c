/* x1trace.c - X1 게임 디스크 분석용 최소 X1 흉내 (개발 도구, 제품 아님).
 *   Z80 + RAM 64KB + 단순 MB8877(0FF8~0FFC) + D88. 부트 섹터(IPL 규약)를 올려 실행하고 FDC 명령·섹터 읽기를 기록한다.
 *   다른 포트는 쓰기 무시·읽기 0. 목적: 게임이 어느 섹터를 어떤 순서로·어디에 읽는지, 디스크 루틴이 어디 있는지 알아내기.
 * 사용: x1trace game.d88 [steps(M)] [dumpfile] [maxlog]
 */
#include "../../src/z80.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static uint8_t ram[65536], d88[2 << 20];
static size_t d88n;
static Z80 cpu;
static long maxlog = 400, nlog;
static int quiet_reads;

/* MB8877 */
static uint8_t trk, sec, cmd, data_reg, drvreg;
static uint8_t buf[1024]; static int bn, bi, bmode;   /* bmode 0 없음, 1 읽기, 2 쓰기, 3 주소 */
static int cur_trk;
static uint8_t st_status;
static int rdsec_count, last_logged_sec = -1;

static const uint8_t *find_sector(int t, int r, int *len, int *n)
{
    if (t < 0 || t >= 164) return 0;
    uint32_t o = d88[0x20 + 4 * t] | d88[0x21 + 4 * t] << 8 | d88[0x22 + 4 * t] << 16 | (uint32_t)d88[0x23 + 4 * t] << 24;
    if (!o) return 0;
    int ns = d88[o + 4] | d88[o + 5] << 8;
    uint32_t p = o;
    for (int k = 0; k < ns; k++) {
        int ln = d88[p + 14] | d88[p + 15] << 8;
        if (d88[p + 2] == r) { *len = ln; *n = d88[p + 3]; return d88 + p + 16; }
        p += 16 + ln;
    }
    return 0;
}

static void lg(const char *fmt, ...)
{
    if (nlog >= maxlog) return;
    nlog++;
    __builtin_va_list ap; __builtin_va_start(ap, fmt); vprintf(fmt, ap); __builtin_va_end(ap);
}

static void fdc_cmd(uint8_t c)
{
    cmd = c; bmode = 0;
    int side = (drvreg >> 4) & 1;
    if ((c & 0xF0) == 0x00) { trk = 0; cur_trk = 0; lg("[%04X] FDC restore\n", cpu.pc); st_status = 0x04; }
    else if ((c & 0xF0) == 0x10) { cur_trk = data_reg; trk = data_reg; lg("[%04X] FDC seek %d\n", cpu.pc, data_reg); st_status = cur_trk == 0 ? 0x04 : 0; }
    else if ((c & 0xE0) == 0x20 || (c & 0xE0) == 0x40 || (c & 0xE0) == 0x60) { /* step */ st_status = 0; }
    else if ((c & 0xE0) == 0x80) {                              /* read sector */
        int len = 0, n = 0;
        const uint8_t *p = find_sector(cur_trk * 2 + side, sec, &len, &n);
        lg("[%04X] FDC read  trk=%d side=%d sec=%d -> %s (N=%d len=%d)\n", cpu.pc, cur_trk, side, sec, p ? "ok" : "NOT FOUND", n, len);
        if (!p) { st_status = 0x10; return; }
        memcpy(buf, p, (size_t)len); bn = len; bi = 0; bmode = 1; st_status = 0x03;
    } else if ((c & 0xE0) == 0xA0) {
        lg("[%04X] FDC WRITE trk=%d side=%d sec=%d\n", cpu.pc, cur_trk, side, sec);
        bn = 256; bi = 0; bmode = 2; st_status = 0x03;
    } else if ((c & 0xF0) == 0xC0) {                            /* read address */
        int t = cur_trk * 2 + side;
        uint32_t o = t < 164 ? (d88[0x20 + 4 * t] | d88[0x21 + 4 * t] << 8 | d88[0x22 + 4 * t] << 16 | (uint32_t)d88[0x23 + 4 * t] << 24) : 0;
        lg("[%04X] FDC readID trk=%d side=%d\n", cpu.pc, cur_trk, side);
        if (!o) { st_status = 0x10; return; }
        buf[0] = d88[o]; buf[1] = d88[o + 1]; buf[2] = d88[o + 2]; buf[3] = d88[o + 3]; buf[4] = buf[5] = 0; bn = 6; bi = 0; bmode = 3; st_status = 0x03;
        sec = buf[0];
    } else if ((c & 0xF0) == 0xD0) { lg("[%04X] FDC force-int %02X\n", cpu.pc, c); st_status = 0; bmode = 0; }
    else { lg("[%04X] FDC cmd %02X (unhandled)\n", cpu.pc, c); st_status = 0; }
}

static uint8_t io_read(void *u, uint16_t port)
{
    (void)u;
    switch (port) {
    case 0x0FF8: {
        uint8_t s = st_status;
        if (bmode && bi >= bn) { bmode = 0; st_status = 0; s = 0; }
        return s;
    }
    case 0x0FF9: return trk;
    case 0x0FFA: return sec;
    case 0x0FFB:
        if (bmode && bi < bn) { uint8_t v = buf[bi++]; if (bi >= bn) { st_status = 0; if (bmode == 1) { sec++; } } return v; }
        return data_reg;
    case 0x0FFC: return drvreg;
    case 0x1A01: { static unsigned c; return (uint8_t)(((c++ / 6) & 1) << 2); }     /* 수직 귀선 대기용으로 bit2 를 번갈아 */
    }
    return 0;
}
static void io_write(void *u, uint16_t port, uint8_t v)
{
    (void)u;
    switch (port) {
    case 0x0FF8: fdc_cmd(v); break;
    case 0x0FF9: trk = v; break;
    case 0x0FFA: sec = v; break;
    case 0x0FFB: data_reg = v; if (bmode == 2 && bi < bn) { buf[bi++] = v; if (bi >= bn) { st_status = 0; bmode = 0; } } break;
    case 0x0FFC: drvreg = v; lg("[%04X] FDC drive/side reg = %02X\n", cpu.pc, v); break;
    }
}
static uint8_t mem_read(void *u, uint16_t a) { (void)u; return ram[a]; }
static void mem_write(void *u, uint16_t a, uint8_t v) { (void)u; ram[a] = v; }

int main(int argc, char **argv)
{
    if (argc < 2) { fprintf(stderr, "usage: x1trace game.d88 [Msteps] [dump] [maxlog]\n"); return 2; }
    FILE *f = fopen(argv[1], "rb"); if (!f) { perror("open"); return 1; }
    d88n = fread(d88, 1, sizeof d88, f); fclose(f);
    long steps = (argc > 2 ? atol(argv[2]) : 20) * 1000000L;
    if (argc > 4) maxlog = atol(argv[4]);
    int len, n;
    const uint8_t *b = find_sector(0, 1, &len, &n);
    if (!b) { fprintf(stderr, "no boot sector\n"); return 1; }
    int size = b[0x12] | b[0x13] << 8, load = b[0x14] | b[0x15] << 8, ex = b[0x16] | b[0x17] << 8, st = b[0x1E] | b[0x1F] << 8;
    printf("boot: size %X load %04X exec %04X start sector %d\n", size, load, ex, st);
    for (int s = st, k = 0; k < (size + 255) / 256; s++, k++) {          /* IPL: 논리 섹터 s = 트랙 s/16, R = s%16+1 (256B) */
        const uint8_t *p = find_sector(s / 16, s % 16 + 1, &len, &n);
        if (p) for (int i = 0; i < 256 && k * 256 + i < size; i++) ram[(load + k * 256 + i) & 0xFFFF] = p[i];
    }
    z80_init(&cpu);
    cpu.ctx = 0; cpu.mem_read = mem_read; cpu.mem_write = mem_write; cpu.io_read = io_read; cpu.io_write = io_write;
    z80_reset(&cpu);
    cpu.pc = (uint16_t)ex;
    cpu.sp.w = 0xFFFE;
    unsigned elo = 0, ehi = 0;
    if (getenv("X1ENTRY")) sscanf(getenv("X1ENTRY"), "%x-%x", &elo, &ehi);    /* 영역 밖에서 안으로 들어오는 곳을 기록 */
    static uint8_t seen_entry[65536];
    for (long i = 0; i < steps; i++) {
        uint16_t pp = cpu.pc;
        z80_step(&cpu);
        if (ehi && cpu.pc >= elo && cpu.pc <= ehi && !(pp >= elo && pp <= ehi) && !seen_entry[cpu.pc]) {
            seen_entry[cpu.pc] = 1;
            printf("ENTRY %04X from %04X (SP=%04X ret=%02X%02X)\n", cpu.pc, pp, cpu.sp.w, ram[(cpu.sp.w + 1) & 0xFFFF], ram[cpu.sp.w]);
        }
        if (nlog >= maxlog) break;
    }
    printf("end pc=%04X steps~%ld\n", cpu.pc, steps);
    if (argc > 3 && argv[3][0] && strcmp(argv[3], "-")) { FILE *o = fopen(argv[3], "wb"); if (o) { fwrite(ram, 1, 65536, o); fclose(o); } }
    return 0;
}
