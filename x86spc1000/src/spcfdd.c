/* 만든이: KimTaeWoo */
/* 도와준이: Lee.J.H */
/* x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/* spcfdd.c - SPC-1000 FDD 확장 카드. 설명은 spcfdd.h (하드웨어 근거: MAME spc1000/fdd.cpp BSD-3, sd725a.bin 디스어셈블) */
#include "spcfdd.h"

#include <string.h>
#ifndef FE_UEFI
#include <stdio.h>
#endif

#ifndef FE_UEFI
#define TRACE(f, ...) do { if ((f)->trace) fprintf(stderr, __VA_ARGS__); } while (0)
#else
#define TRACE(f, ...) do { (void)(f); } while (0)   /* 베어메탈에는 stderr 없음 */
#endif

/* ------------------------------------------------------------------ uPD765A (간이) */
/* 주 상태 레지스터: bit7 RQM, bit6 DIO(1 = FDC -> CPU), bit5 NDM(비DMA 실행), bit4 CB(바쁨) */
static uint8_t fdc_msr(const SpcFdd *f)
{
    switch (f->phase) {
    case 0: return f->cmd_n ? 0x90 : 0x80;
    case 1: return f->buf_write ? 0xB0 : 0xF0;
    default: return f->res_i < f->res_n ? 0xD0 : 0x80;
    }
}

static void irq_update(SpcFdd *f) { z80_set_int(&f->cpu, f->irq); }
static void set_irq(SpcFdd *f, int v) { f->irq = v; irq_update(f); }

static void drive_geometry(SpcFddDrive *d)
{
    d->heads = 2; d->spt = 16; d->ssize = 256;
    if (d->size <= 163840u) d->heads = 1;
    d->tracks = (int)(d->size / (uint32_t)(d->heads * d->spt * d->ssize));
}

/* D88 직접 모드의 섹터 색인: 트랙 t = 실린더*2 + 면 */
#define D88_TRACKS 164
#define D88_PER_TRACK 32
typedef struct { uint32_t off; uint8_t c, h, r, n; } D88Sec;
typedef struct SpcFddMap {
    int used;
    uint16_t first[D88_TRACKS], cnt[D88_TRACKS];
    D88Sec s[D88_TRACKS * D88_PER_TRACK];
} SpcFddMap;
static SpcFddMap g_maps[4];

/* 섹터 위치(파일 안 바이트)와 길이. 없으면 -1 */
static int sector_loc(const SpcFddDrive *d, int c, int h, int r, int n, int *len)
{
    if (!d->data) return -1;
    if (d->map) {
        const SpcFddMap *m = d->map;
        if (c < 0 || h < 0 || h > 1 || n < 0 || n > 3 || c * 2 + h >= D88_TRACKS) return -1;
        int t = c * 2 + h;
        for (int k = 0; k < m->cnt[t]; k++) {
            const D88Sec *s = &m->s[m->first[t] + k];
            if (s->r == r && s->n == n) { *len = 128 << n; return (int)s->off; }
        }
        return -1;
    }
    if (n != 1 || c < 0 || c >= d->tracks || h < 0 || h >= d->heads || r < 1 || r > d->spt) return -1;
    *len = d->ssize;
    return ((c * d->heads + h) * d->spt + (r - 1)) * d->ssize;
}

/* 유닛 번호 → 드라이브: SD-725 는 유닛 0·1 = 드라이브 A·B, SD-1500A(IPL ROM 이 US=1 을 씀)는 유닛 1·2 = A·B (us_off) */
#define DRV(f, us) (&(f)->drv[((us) - (f)->us_off) & 1])
static int drive_ready(const SpcFdd *f, int us) { int u = us - f->us_off; return u >= 0 && u < 2 && f->drv[u].data != 0; }

static void result7(SpcFdd *f, int st0, int st1, int st2)
{
    f->res[0] = (uint8_t)st0; f->res[1] = (uint8_t)st1; f->res[2] = (uint8_t)st2;
    f->res[3] = (uint8_t)f->ex_c; f->res[4] = (uint8_t)f->ex_h; f->res[5] = (uint8_t)f->ex_r; f->res[6] = (uint8_t)f->ex_n;
    f->res_n = 7; f->res_i = 0;
    f->phase = 2;
    set_irq(f, 1);                                  /* 결과 단계 시작 때 INT */
    TRACE(f, "[fdd] result ST0=%02X ST1=%02X ST2=%02X C=%d H=%d R=%d N=%d\n", st0, st1, st2, f->ex_c, f->ex_h, f->ex_r, f->ex_n);
}

static void idle(SpcFdd *f) { f->phase = 0; f->cmd_n = 0; f->res_n = f->res_i = 0; }

/* 실행 단계 시작: 지금 섹터를 버퍼로 읽거나(읽기) 쓸 준비(쓰기) */
static void rw_start_sector(SpcFdd *f)
{
    SpcFddDrive *d = DRV(f, f->ex_us);
    int hd = f->ex_h & 1;
    if (!drive_ready(f, f->ex_us)) { result7(f, 0x40 | (hd << 2) | f->ex_us | 0x08, 0, 0); return; }     /* IC=01, NR */
    int len = 0, off = sector_loc(d, f->ex_c, f->ex_h, f->ex_r, f->ex_n, &len);
    if (off < 0) { result7(f, 0x40 | (hd << 2) | f->ex_us, 0x04, 0); return; }                           /* ND: 섹터 없음 */
    if (f->buf_write && d->wp) { result7(f, 0x40 | (hd << 2) | f->ex_us, 0x02, 0); return; }            /* NW */
    f->buf_n = len;
    f->buf_i = 0;
    if (!f->buf_write) memcpy(f->buf, d->data + off, (size_t)len);
    f->phase = 1;
    set_irq(f, 1);                                  /* 비DMA: 바이트마다 INT */
}

#define SPCFDD_EOT_TC_WINDOW 2000                   /* 약 500 µs (4 MHz) — 실제 칩의 CRC·간격 시간에 해당. 펌웨어는 수십 T-state 안에 TC 를 건다 */

static void rw_finish_sector(SpcFdd *f)             /* 한 섹터 끝: 쓰기면 이미지에 반영, 다음 섹터 또는 결과 */
{
    SpcFddDrive *d = DRV(f, f->ex_us);
    int hd = f->ex_h & 1;
    if (f->buf_write) {
        int len = 0, off = sector_loc(d, f->ex_c, f->ex_h, f->ex_r, f->ex_n, &len);
        if (off >= 0) { memcpy(d->data + off, f->buf, (size_t)len); d->dirty = 1; }
    }
    f->ex_r++;
    if (f->tc) { f->tc = 0; result7(f, (hd << 2) | f->ex_us, 0, 0); return; }          /* TC 로 정상 종료 */
    if (f->ex_r > f->ex_eot) {                                                         /* 트랙 끝: 펌웨어는 마지막 바이트 바로 뒤에 TC 를 건다 — 잠깐 기다려 보고 안 오면 EN */
        f->eot_wait = 1; f->eot_deadline = f->cpu.cycles + SPCFDD_EOT_TC_WINDOW;
        return;
    }
    rw_start_sector(f);
}

static void eot_timeout(SpcFdd *f)                  /* TC 가 끝내 안 옴: 트랙 끝 (EN) */
{
    f->eot_wait = 0;
    result7(f, 0x40 | ((f->ex_h & 1) << 2) | f->ex_us, 0x80, 0);
}

static void fdc_command(SpcFdd *f)
{
    int op = f->cmd[0] & 0x1F;
    int us = f->cmd_len > 1 ? (f->cmd[1] & 3) : 0, hd = f->cmd_len > 1 ? (f->cmd[1] >> 2) & 1 : 0;
    TRACE(f, "[fdd] cmd:");
    for (int i = 0; i < f->cmd_n; i++) TRACE(f, " %02X", f->cmd[i]);
    TRACE(f, "\n");
    switch (op) {
    case 0x03: idle(f); break;                                                     /* SPECIFY */
    case 0x04: {                                                                   /* SENSE DRIVE STATUS */
        SpcFddDrive *d = DRV(f, us);
        f->res[0] = (uint8_t)(us | (hd << 2) | (d->heads == 2 ? 0x08 : 0) | (d->pcn == 0 ? 0x10 : 0) | (drive_ready(f, us) ? 0x20 : 0) | (d->wp ? 0x40 : 0));
        f->res_n = 1; f->res_i = 0; f->phase = 2;
        TRACE(f, "[fdd] ST3=%02X\n", f->res[0]);
        break;
    }
    case 0x07:                                                                     /* RECALIBRATE */
        DRV(f, us)->pcn = 0;
        f->sis_st0[us] = (uint8_t)(0x20 | us); f->sis_pcn[us] = 0;
        f->sis_pending |= 1 << us;
        idle(f);
        set_irq(f, 1);
        break;
    case 0x0F:                                                                     /* SEEK */
        DRV(f, us)->pcn = f->cmd[2];
        f->sis_st0[us] = (uint8_t)(0x20 | (hd << 2) | us); f->sis_pcn[us] = f->cmd[2];
        f->sis_pending |= 1 << us;
        idle(f);
        set_irq(f, 1);
        break;
    case 0x08: {                                                                   /* SENSE INTERRUPT STATUS */
        int u;
        for (u = 0; u < 4 && !(f->sis_pending & (1 << u)); u++) ;
        if (u < 4) {
            f->sis_pending &= ~(1 << u);
            f->res[0] = f->sis_st0[u]; f->res[1] = (uint8_t)f->sis_pcn[u]; f->res_n = 2;
        } else {
            f->res[0] = 0x80; f->res_n = 1;                                        /* 보류 중인 것 없음 */
        }
        f->res_i = 0; f->phase = 2;
        if (!f->sis_pending) set_irq(f, 0);
        TRACE(f, "[fdd] SIS ST0=%02X PCN=%d\n", f->res[0], f->res_n > 1 ? f->res[1] : -1);
        break;
    }
    case 0x0A: {                                                                   /* READ ID */
        SpcFddDrive *d = DRV(f, us);
        f->ex_us = us; f->ex_h = hd; f->ex_c = d->pcn; f->ex_r = 1; f->ex_n = 1;
        if (!drive_ready(f, us)) { result7(f, 0x40 | (hd << 2) | us | 0x08, 1, 0); break; }
        if (d->map) {                                                              /* D88 직접: 트랙의 섹터를 차례로 (돌아가는 디스크 흉내) */
            int t = d->pcn * 2 + hd;
            if (t >= D88_TRACKS || !d->map->cnt[t]) { result7(f, 0x40 | (hd << 2) | us, 0x01, 0); break; }   /* MA: ID 없음 */
            const D88Sec *s = &d->map->s[d->map->first[t] + (d->idpos++ % d->map->cnt[t])];
            f->ex_c = s->c; f->ex_h = s->h; f->ex_r = s->r; f->ex_n = s->n;
        }
        result7(f, (hd << 2) | us, 0, 0);
        break;
    }
    case 0x05: case 0x09: case 0x06: case 0x0C: {                                  /* WRITE / READ DATA (삭제 표시 포함). 물리 머리 = 명령 바이트 1 의 HD 비트 (명령의 H 칸은 ID 비교용이라 무시: SPC-1500 IPL 은 뒷면을 H=0 + HD=1 로 읽음) */
        f->ex_us = us; f->ex_op = op;
        f->ex_c = f->cmd[2]; f->ex_h = hd; f->ex_r = f->cmd[4]; f->ex_n = f->cmd[5]; f->ex_eot = f->cmd[6];
        f->buf_write = (op == 0x05 || op == 0x09);
        f->tc = 0;
        rw_start_sector(f);
        break;
    }
    case 0x0D: {                                                                   /* FORMAT TRACK */
        f->ex_us = us; f->ex_h = hd; f->ex_n = f->cmd[2]; f->ex_eot = f->cmd[3]; f->ex_op = op;
        f->fmt_left = f->ex_eot;
        f->ex_c = DRV(f, us)->pcn; f->ex_r = 1;
        if (!drive_ready(f, us)) { result7(f, 0x40 | (hd << 2) | us | 0x08, 0, 0); break; }
        f->buf_write = 1; f->buf_n = 4; f->buf_i = 0; f->phase = 1;
        set_irq(f, 1);
        break;
    }
    default:                                                                       /* 모르는 명령 */
        f->res[0] = 0x80; f->res_n = 1; f->res_i = 0; f->phase = 2;
        TRACE(f, "[fdd] invalid command %02X\n", f->cmd[0]);
        break;
    }
}

static int cmd_length(int op)
{
    switch (op & 0x1F) {
    case 0x03: return 3;
    case 0x04: return 2;
    case 0x05: case 0x06: case 0x09: case 0x0C: return 9;
    case 0x07: return 2;
    case 0x08: return 1;
    case 0x0A: return 2;
    case 0x0D: return 6;
    case 0x0F: return 3;
    default: return 1;
    }
}

/* TC(터미널 카운트): 실행 단계의 전송을 끝낸다. 현재 섹터를 다 읽었다면 R 을 하나 올린다 (uPD765 동작) */
static void fdc_tc(SpcFdd *f)
{
    if (f->phase != 1) return;
    SpcFddDrive *d = DRV(f, f->ex_us);
    int hd = f->ex_h & 1;
    TRACE(f, "[fdd] TC at byte %d/%d%s\n", f->buf_i, f->buf_n, f->eot_wait ? " (end of track)" : "");
    if (f->eot_wait) {                              /* 트랙 마지막 섹터 뒤의 TC = 정상 종료. 결과의 ID 는 다음 실린더 1번 섹터(MT=0) */
        f->eot_wait = 0;
        f->ex_c++; f->ex_r = 1;
        result7(f, (hd << 2) | f->ex_us, 0, 0);
        return;
    }
    if (f->ex_op == 0x0D) { result7(f, (f->ex_h << 2) | f->ex_us, 0, 0); return; }
    if (f->buf_write && f->buf_i > 0) {                                             /* 쓰다 만 섹터: 나머지는 0 으로 채워 반영 */
        int len = 0, off = sector_loc(d, f->ex_c, f->ex_h, f->ex_r, f->ex_n, &len);
        if (off >= 0) { memset(f->buf + f->buf_i, 0, (size_t)(f->buf_n - f->buf_i)); memcpy(d->data + off, f->buf, (size_t)len); d->dirty = 1; }
        f->ex_r++;
    } else if (!f->buf_write && f->buf_i >= f->buf_n) {
        f->ex_r++;
    }
    result7(f, (hd << 2) | f->ex_us, 0, 0);
}

static uint8_t fdc_read_data(SpcFdd *f)
{
    if (f->eot_wait) return 0xFF;                                                   /* TC 를 기다리는 중: 더 줄 데이터 없음 */
    if (f->phase == 1 && !f->buf_write) {                                           /* 읽기 실행 */
        uint8_t v = f->buf[f->buf_i++];
        set_irq(f, 0);
        if (f->buf_i >= f->buf_n) rw_finish_sector(f); else set_irq(f, 1);
        return v;
    }
    if (f->phase == 2 && f->res_i < f->res_n) {
        uint8_t v = f->res[f->res_i++];
        if (f->res_i == 1) set_irq(f, f->sis_pending != 0);                          /* 결과를 읽기 시작하면 INT 내림 */
        if (f->res_i >= f->res_n) idle(f);
        return v;
    }
    return 0xFF;
}

static void fdc_write_data(SpcFdd *f, uint8_t v)
{
    if (f->eot_wait) return;                                                        /* TC 를 기다리는 중: 받을 데이터 없음 */
    if (f->phase == 1 && f->buf_write) {                                            /* 쓰기·포맷 실행 */
        set_irq(f, 0);
        f->buf[f->buf_i++] = v;
        if (f->buf_i >= f->buf_n) {
            if (f->ex_op == 0x0D) {                                                 /* 포맷: C,H,R,N 4바이트가 한 섹터 — 데이터는 0xFF(채움)로 */
                SpcFddDrive *d = DRV(f, f->ex_us);
                int r = f->buf[2], len = 0, off = sector_loc(d, f->buf[0], f->buf[1], r, f->buf[3], &len);
                if (off >= 0 && !d->wp) { memset(d->data + off, f->cmd[5], (size_t)len); d->dirty = 1; }
                f->ex_c = f->buf[0]; f->ex_h = f->buf[1]; f->ex_r = r; f->ex_n = f->buf[3];
                f->buf_i = 0;
                if (--f->fmt_left <= 0) { result7(f, (f->ex_h << 2) | f->ex_us, 0, 0); return; }
                set_irq(f, 1);
            } else {
                rw_finish_sector(f);
            }
        } else {
            set_irq(f, 1);
        }
        return;
    }
    if (f->phase == 0) {
        if (f->cmd_n == 0) f->cmd_len = cmd_length(v);
        f->cmd[f->cmd_n++] = v;
        if (f->cmd_n >= f->cmd_len) fdc_command(f);
    }
}

/* ------------------------------------------------------------------ 카드 Z80 버스 */
static uint8_t cb_mem_read(void *ctx, uint16_t a)
{
    SpcFdd *f = (SpcFdd *)ctx;
    if (a < SPCFDD_ROM_SIZE) return f->rom[a];
    if (a >= 0x4000 && a < 0x8000) return f->ram[a - 0x4000];
    return 0xFF;
}
static void cb_mem_write(void *ctx, uint16_t a, uint8_t v)
{
    SpcFdd *f = (SpcFdd *)ctx;
    if (a >= 0x4000 && a < 0x8000) f->ram[a - 0x4000] = v;
}

static uint8_t cb_io_read(void *ctx, uint16_t port)
{
    SpcFdd *f = (SpcFdd *)ctx;
    switch (port & 0xFF) {
    case 0xF8: fdc_tc(f); return 0xFF;                                              /* TC 펄스 (읽기만으로 걸림) */
    case 0xFA: return fdc_msr(f);
    case 0xFB: return fdc_read_data(f);
    case 0xFC: return f->host_data;                                                 /* 포트 A (입력) */
    case 0xFD: return f->card_portb;
    case 0xFE: return (uint8_t)((f->host_ctl >> 4) | (f->card_pc & 0xF0));          /* 아래 4비트 = 본체 제어선, 위 4비트 = 자기 출력 */
    default: return 0xFF;
    }
}
static void cb_io_write(void *ctx, uint16_t port, uint8_t v)
{
    SpcFdd *f = (SpcFdd *)ctx;
    switch (port & 0xFF) {
    case 0xF8: f->motor = v & 1; break;                                             /* 모터 켜기 (bit0, 드라이브 쪽 active-low) */
    case 0xFB: fdc_write_data(f, v); break;
    case 0xFD: f->card_portb = v; break;
    case 0xFE: f->card_pc = (uint8_t)((f->card_pc & 0x0F) | (v & 0xF0)); break;      /* 위 4비트만 출력 */
    case 0xFF:
        if (v & 0x80) { f->card_pc = 0; f->card_portb = 0; }                         /* 모드 설정: 출력 래치 지움 */
        else {                                                                       /* BSR: 포트 C 비트 하나 켜고 끔 */
            int bit = (v >> 1) & 7;
            if (v & 1) f->card_pc |= (uint8_t)(1u << bit); else f->card_pc &= (uint8_t)~(1u << bit);
        }
        break;
    default: break;
    }
}

/* ------------------------------------------------------------------ 공개 */
void spcfdd_init(SpcFdd *f)
{
    memset(f, 0, sizeof *f);
    z80_init(&f->cpu);
    f->cpu.ctx = f;
    f->cpu.mem_read = cb_mem_read;
    f->cpu.mem_write = cb_mem_write;
    f->cpu.io_read = cb_io_read;
    f->cpu.io_write = cb_io_write;
    f->cpu.m1_wait = 0;
    f->cpu.int_vec = 0xFF;                          /* IRQ 응답 = RST 38h: 펌웨어는 IM 0 그대로이고 0038h = `DI; RET` (HALT 직후로 복귀). 0008h 는 오류 트랩이라 MAME 요약의 0xCF 는 맞지 않음(시험으로 확정) */
    spcfdd_reset(f);
}

int spcfdd_load_rom(SpcFdd *f, const uint8_t *data, size_t size)
{
    if (size != SPCFDD_ROM_SIZE) return 0;
    memcpy(f->rom, data, size);
    f->rom_loaded = 1;
    return 1;
}

void spcfdd_reset(SpcFdd *f)
{
    memset(f->ram, 0, sizeof f->ram);
    f->host_data = f->host_ctl = f->card_portb = f->card_pc = 0;
    f->phase = 0; f->cmd_n = 0; f->res_n = f->res_i = 0; f->buf_n = f->buf_i = 0;
    f->irq = 0; f->tc = 0; f->eot_wait = 0; f->eot_deadline = 0; f->sis_pending = 0; f->motor = 0;
    f->drv[0].pcn = f->drv[1].pcn = 0;
    z80_reset(&f->cpu);
    f->cpu.int_vec = 0xFF;
    f->cycles = f->cpu.cycles;
}

int spcfdd_insert(SpcFdd *f, int d, uint8_t *data, uint32_t size, int wp)
{
    if (d < 0 || d > 1) return 0;
    SpcFddDrive *dr = &f->drv[d];
    if (dr->map) { dr->map->used = 0; dr->map = 0; }
    dr->idpos = 0;
    dr->data = data; dr->size = size; dr->wp = wp; dr->dirty = 0;
    if (!data) { dr->size = 0; return 1; }
    drive_geometry(dr);
    return dr->tracks > 0;
}

int spcfdd_insert_d88(SpcFdd *f, int d, uint8_t *data, uint32_t size)
{
    enum { HDR = 0x2B0 };
    if (d < 0 || d > 1 || !data || size < HDR) return 0;
    SpcFddMap *m = 0;
    for (int i = 0; i < 4; i++) if (!g_maps[i].used) { m = &g_maps[i]; break; }
    if (!m) { spcfdd_eject(f, d); for (int i = 0; i < 4 && !m; i++) if (!g_maps[i].used) m = &g_maps[i]; }
    if (!m) return 0;
    memset(m->first, 0, sizeof m->first); memset(m->cnt, 0, sizeof m->cnt);
    int nsec = 0, maxt = -1;
    for (int t = 0; t < D88_TRACKS; t++) {
        const uint8_t *e = data + 0x20 + 4 * t;
        uint32_t p = (uint32_t)e[0] | (uint32_t)e[1] << 8 | (uint32_t)e[2] << 16 | (uint32_t)e[3] << 24;
        if (!p) continue;
        if (p < HDR || p > size || size - p < 16) return 0;
        uint32_t ns = (uint32_t)data[p + 4] | (uint32_t)data[p + 5] << 8;
        if (ns > D88_PER_TRACK || nsec + (int)ns > D88_TRACKS * D88_PER_TRACK) return 0;
        m->first[t] = (uint16_t)nsec;
        for (uint32_t k = 0; k < ns; k++) {
            if (p > size || size - p < 16) return 0;
            uint32_t len = (uint32_t)data[p + 14] | (uint32_t)data[p + 15] << 8;
            int n = data[p + 3];
            if (n > 3 || len != (uint32_t)(128 << n) || size - p - 16 < len) return 0;
            D88Sec *s = &m->s[nsec++];
            s->off = p + 16; s->c = data[p]; s->h = data[p + 1]; s->r = data[p + 2]; s->n = (uint8_t)n;
            p += 16 + len;
        }
        m->cnt[t] = (uint16_t)ns;
        if (ns && t > maxt) maxt = t;
    }
    if (maxt < 0) return 0;
    spcfdd_insert(f, d, data, size, 1);                 /* 모양은 아래에서 다시 정함 */
    SpcFddDrive *dr = &f->drv[d];
    m->used = 1; dr->map = m;
    dr->heads = 2; dr->tracks = maxt / 2 + 1; dr->spt = 0; dr->ssize = 0; dr->wp = 1;
    return 1;
}

void spcfdd_eject(SpcFdd *f, int d)
{
    if (d >= 0 && d <= 1) { SpcFddDrive *dr = &f->drv[d]; if (dr->map) { dr->map->used = 0; dr->map = 0; } dr->data = 0; dr->size = 0; }
}

uint8_t spcfdd_host_read(SpcFdd *f, int offset)
{
    switch (offset & 3) {
    case 1: return f->card_portb;
    case 2: return (uint8_t)((f->card_pc >> 4) & 0x0F);
    case 0: return 0;
    default: return 0xFF;
    }
}

void spcfdd_host_write(SpcFdd *f, int offset, uint8_t v)
{
    if (f->trace && (offset & 3) != 2) { static int n; if (n++ < 60) TRACE(f, "[host->card] data %02X\n", v); }
    switch (offset & 3) {
    case 0: f->host_data = v; break;
    case 2: f->host_ctl = v; break;
    default: break;
    }
}

void spcfdd_run(SpcFdd *f, uint64_t host_cycles)
{
    if (!f->rom_loaded) return;
    /* 카드 Z80 이 본체 시계를 따라잡을 때까지 명령 단위로 */
    while (f->cpu.cycles < host_cycles) {
        z80_step(&f->cpu);
        if (f->eot_wait && f->cpu.cycles >= f->eot_deadline) eot_timeout(f);
    }
}

/* ------------------------------------------------------------------ SD-1500A: 본체 Z80 이 uPD765A 를 직접 구동 (서브 Z80 없음). IPL ROM 으로 확인 (docs/08 §6.12) */
uint8_t spcfdd_fdc_read(SpcFdd *f, int reg)
{
    if (!(reg & 1)) return fdc_msr(f);
    /* 명령·결과가 없는 쉬는 상태에서 데이터 포트(0x0801)를 읽으면 버스에 남은 주 상태 값(0x80)이 읽힌다고 봄 —
     * 옛판 IPL(JP 062F 로 시작)은 부팅 때 `IN (0800) / IN (0801) / CP 80h` 로 FDC 가 있는지 보고, 아니면 곧바로 롬 BASIC 으로 감 */
    if (f->phase == 0 && !f->cmd_n && !f->eot_wait) return 0x80;
    return fdc_read_data(f);
}
void spcfdd_fdc_write(SpcFdd *f, int reg, uint8_t v) { if (reg & 1) fdc_write_data(f, v); }
void spcfdd_fdc_tc(SpcFdd *f) { fdc_tc(f); }
int  spcfdd_fdc_irq(const SpcFdd *f) { return f->irq; }
void spcfdd_fdc_run(SpcFdd *f, uint64_t host_cycles)     /* 본체 시계를 FDC 시계로 (EOT 뒤 TC 기다림 시간 제한용) */
{
    f->cpu.cycles = host_cycles;
    if (f->eot_wait && host_cycles >= f->eot_deadline) eot_timeout(f);
}
int spcfdd_fdc_ready(const SpcFdd *f) { return f->drv[0].data != 0 || f->drv[1].data != 0; }
int spcfdd_drive_has(const SpcFdd *f, int d) { return (d == 0 || d == 1) && f->drv[d].data != 0; }
