/* 만든이: KimTaeWoo */
/* x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/* spcbridge15.c - SPC-1500 ↔ 프런트엔드 다리. 설명은 spcbridge15.h */
#include "spcbridge15.h"

#include "spc1500.h"
#include "spc1500vid.h"
#include "x1bridge.h"
#include "x1bridge.h"
#include <string.h>

static Spc15 g_s15;
static int g_on;
static uint32_t g_frame_id;
static uint8_t g_dip = S15_DIP_COL80 | S15_DIP_KOREAN | S15_DIP_VRES400;   /* DIP 스위치 (프로필이 s15b_dip 으로 정함) */
void s15b_dip(int col80, int korean, int vres400)
{
    g_dip = (uint8_t)((col80 ? S15_DIP_COL80 : 0) | (korean ? S15_DIP_KOREAN : 0) | (vres400 ? S15_DIP_VRES400 : 0));
}
int s15b_dip_set(int col80, int korean, int vres400)     /* 프런트엔드 스위치 → DIP. 값이 바뀌었으면 1 (다시 켜야 IPL 이 읽음) */
{
    uint8_t old = g_dip;
    s15b_dip(col80, korean, vres400);
    if (g_dip == old) return 0;
    if (g_on) g_s15.dip = g_dip;
    return g_on;
}
static int g_fdd15_on;                              /* 아래 SD-1500A 절 */
void s15b_fdd_missing(void);
static uint32_t g_tape_seen;                       /* 마지막으로 프런트엔드에 알린 테이프 위치 (다르면 프런트엔드가 감은 것) */

/* ---- SD-1500A 디스크 카드: 본체 Z80 이 uPD765A 를 직접 구동 (펌웨어 ROM 없음). 드라이브 A·B 는 FDC 유닛 1·2 ---- */
#include "spcfdd.h"
static SpcFdd g_fdd15;
void s15b_fdd_setup(void)
{
    spcfdd_init(&g_fdd15);
    g_fdd15.us_off = 1;
    g_fdd15_on = 1;
    g_s15.fdd = &g_fdd15;
}
int s15b_fdd_present(void) { return g_on && g_fdd15_on; }
int s15b_disk_insert(int d, uint8_t *data, uint32_t size, int wp) { return g_fdd15_on ? spcfdd_insert(&g_fdd15, d & 1, data, size, wp) : 0; }
int s15b_disk_insert_d88(int d, uint8_t *data, uint32_t size) { return g_fdd15_on ? spcfdd_insert_d88(&g_fdd15, d & 1, data, size) : 0; }
void s15b_disk_eject(int d) { if (g_fdd15_on) spcfdd_eject(&g_fdd15, d & 1); }
int s15b_disk_dirty(int d) { return g_fdd15_on && g_fdd15.drv[d & 1].dirty; }
void s15b_disk_clean(int d) { if (g_fdd15_on) g_fdd15.drv[d & 1].dirty = 0; }
/* "디스크 접근 중": 드라이브 선택 비트가 켜져 있고 FDC 를 최근(약 0.25초, 4 MHz) 만졌을 때만. 선택 비트는 IPL·게임이 계속 켜 두므로 그것만 보면
 * 프런트엔드가 디스크가 꽂힌 내내 "접근 중"으로 알고 속도 제한을 풀어(fe_speed_pct) 키 한 번이 수십 프레임이 되어 자동 반복으로 마구 찍히던 것 */
int s15b_fdd_busy(void)
{
    return g_fdd15_on && (g_s15.fdc_ctl & 0x03) && g_s15.fdc_last && g_s15.cpu.cycles >= g_s15.fdc_last - 1 && g_s15.cpu.cycles - (g_s15.fdc_last - 1) < 1000000u;
}
int s15b_fdd_st_get(const void **p, uint32_t *n) { if (!g_fdd15_on) return 0; *p = &g_fdd15; *n = (uint32_t)sizeof g_fdd15; return 1; }
int s15b_fdd_st_put(const uint8_t *p, uint32_t n)
{
    if (!g_fdd15_on || n != sizeof g_fdd15) return 0;
    SpcFdd old = g_fdd15;
    memcpy(&g_fdd15, p, n);
    g_fdd15.cpu = old.cpu;                          /* 서브 Z80 은 안 씀 (시계만 본체를 따라감) */
    memcpy(g_fdd15.rom, old.rom, sizeof g_fdd15.rom);
    g_fdd15.trace = 0; g_fdd15.us_off = 1;
    for (int d = 0; d < 2; d++) { int pcn = g_fdd15.drv[d].pcn; g_fdd15.drv[d] = old.drv[d]; g_fdd15.drv[d].pcn = pcn; g_fdd15.drv[d].dirty = 0; }
    return 1;
}
void s15b_fdd_missing(void) { if (g_fdd15_on) { spcfdd_reset(&g_fdd15); g_fdd15.us_off = 1; } }

void s15b_motor_for_test(int on) { g_s15.motor = on; }      /* 시험용: 카세트 모터를 직접 켬/끔 (tests/sttest.c) */

void s15b_tape_insert(SpcFront *m)
{
    spc15_tape_insert(&g_s15, m->tape, m->tape_size);
    g_tape_seen = 0;
    m->tape_pos = 0;
}

int s15b_on(void) { return g_on; }
void s15b_off(void) { g_on = 0; }
uint32_t s15b_frame_id(void) { return g_frame_id; }

static uint8_t br_mem_read(void *ctx, uint16_t a) { (void)ctx; return g_s15.ram[a]; }
int s15b_setup(SpcFront *m, const uint8_t *ipl, const uint8_t *basic, const uint8_t *font)
{
    static uint8_t dummy;
    (void)dummy; (void)br_mem_read;
    x1b_off();                                      /* X1 이었으면 끔 */
    spc15_init(&g_s15, g_dip);
    g_fdd15_on = 0;                                 /* 디스크 카드는 프로필(DiskCard=1)이 s15b_fdd_setup 으로 붙임 */
    if (!spc15_load_rom(&g_s15, 0, ipl, 32768) || !spc15_load_rom(&g_s15, 1, basic, 32768) || !spc15_load_rom(&g_s15, 2, font, 32768)) return 0;
    g_on = 1;
    m->spc_on = 2;                                  /* 0 = 기계 없음, 1 = SPC-1000, 2 = SPC-1500 (프런트엔드는 참/거짓으로 봄) */
    for (int i = 0; i < 8; i++) { m->rd[i] = g_s15.ram + i * 0x2000; m->wr[i] = g_s15.ram + i * 0x2000; }   /* 프런트엔드가 메모리를 읽어 봄 (RAM 쪽) */
    m->cpu.ctx = m;
    s15b_reset(m);
    return 1;
}

void s15b_reset(SpcFront *m)
{
    spc15_reset(&g_s15);
    if (g_fdd15_on) { int keep = g_fdd15.drv[0].wp; (void)keep; s15b_fdd_missing(); }    /* 카드도 리셋 (디스크 이미지는 그대로) */
    VDP *v = &m->vdp;
    memset(v->fb, 0, sizeof v->fb);
    v->lines = 192;
    v->reg[7] = 1;
    g_frame_id++;
}

void s15b_run_frame(SpcFront *m)
{
    /* 프런트엔드가 PC 키를 매트릭스(눌림 = 0)로 만들어 m->kbd 에 둠 → SPC-1500 은 눌림 = 1 */
    for (int r = 0; r < 10; r++) g_s15.kbd[r] = (uint8_t)~m->kbd[r];
    /* 카세트: 프런트엔드의 테이프 버퍼·위치(감기·위치 메뉴)와 맞춤 */
    if (m->tape != g_s15.tape) { spc15_tape_insert(&g_s15, m->tape, m->tape_size); g_tape_seen = 0; }
    else if (m->tape) g_s15.tape_len = m->tape_size;
    if (m->tape && m->tape_pos != g_tape_seen) spc15_tape_set_pos_bytes(&g_s15, m->tape_pos);
    {   /* 프런트엔드 조이스틱(비트 0 위 1 아래 2 왼쪽 3 오른쪽 4 A 5 B) → PSG 포트 A 비트 (MAME 배치: 0 위 1 아래 2 왼쪽 3 오른쪽 5 버튼1 6 버튼2, 눌림 = 1). ROM 에서 읽는 루틴은 못 찾음 = 미검증 */
        uint8_t j = (uint8_t)(m->joy[0] | m->joy[1]), v = 0;
        if (j & 1)  v |= 0x01;
        if (j & 2)  v |= 0x02;
        if (j & 4)  v |= 0x04;
        if (j & 8)  v |= 0x08;
        if (j & 16) v |= 0x20;
        if (j & 32) v |= 0x40;
        g_s15.joy = v;
    }
    g_s15.psg.vol_tone = (uint8_t)m->ch_vol[SPC_CH_PSG];
    g_s15.psg.vol_click = (uint8_t)m->ch_vol[SPC_CH_KEY];       /* 카세트 소리 크기 = 믹서 KEY 채널 */
    g_s15.psg.buf_n = 0;
    spc15_run_frame(&g_s15);
    psg_sync(&g_s15.psg, g_s15.cpu.cycles);
    {   /* 소리 → 프런트엔드 믹서 (SPC-1000 다리와 같은 규칙) */
        int n = g_s15.psg.buf_n < PSG_FRAME_MAX ? g_s15.psg.buf_n : PSG_FRAME_MAX;
        int p = m->stereo ? m->pan[SPC_CH_PSG] : 0;
        if (p > 100) p = 100;
        if (p < -100) p = -100;
        int gl = 256 * (100 - (p > 0 ? p : 0)) / 100, gr = 256 * (100 + (p < 0 ? p : 0)) / 100;
        uint32_t peak = 0;
        for (int i = 0; i < n; i++) {
            int32_t v = g_s15.psg.buf[i] * 1196 / 1000;
            int32_t l = v * gl >> 8, r = v * gr >> 8;
            m->psg.buf[i] = (int16_t)(v > 32767 ? 32767 : v < -32768 ? -32768 : v);
            m->out_l[i] = (int16_t)(l > 32767 ? 32767 : l < -32768 ? -32768 : l);
            m->out_r[i] = (int16_t)(r > 32767 ? 32767 : r < -32768 ? -32768 : r);
            uint32_t a = (uint32_t)(v < 0 ? -v : v);
            if (a > peak) peak = a;
        }
        m->psg.buf_n = n;
        for (int c = 0; c < SPC_CH_N; c++) m->lvl[c] = 0;
        m->psg.tone_seen = 0;
        if (g_s15.psg.tone_seen) { m->lvl[SPC_CH_PSG] = (uint16_t)(peak > 65535 ? 65535 : peak); m->psg.tone_seen = 1; }
        m->chip_act = g_s15.psg.tone_seen ? 1 : 0;
        g_s15.psg.tone_seen = 0;
    }
    for (int l = 0; l < 10; l++) m->kbd_row_reads[l] = g_s15.kbd_reads[l];
    m->tape_motor = g_s15.motor;
    {   /* 녹음된 바이트를 테이프 끝에 이어 붙임 (빈 테이프면 .cas 머리부터). 파일 저장은 프런트엔드가 모터가 멈추면 함 */
        uint8_t tmp[256];
        int n, wrote = 0;
        while ((n = spc15_tape_take_rec(&g_s15, tmp, (int)sizeof tmp)) > 0) {
            if (!m->tape) continue;
            if (m->tape_size == 0 && m->tape_cap >= 16) {
                memset(m->tape, 0, 16);
                memcpy(m->tape, "SPC-1000.CASfmt", 15);
                m->tape_size = 16;
            }
            if (m->tape_size + (uint32_t)n > m->tape_cap) continue;     /* 가득 참: 버림 */
            memcpy(m->tape + m->tape_size, tmp, (size_t)n);
            m->tape_size += (uint32_t)n;
            m->tape_dirty = 1;
            wrote = 1;
        }
        if (wrote) { g_s15.tape_len = m->tape_size; spc15_tape_set_pos_bytes(&g_s15, m->tape_size); }
    }
    if (m->tape) { m->tape_pos = spc15_tape_pos_bytes(&g_s15); g_tape_seen = m->tape_pos; }
    m->frame++;
    m->vdp.frame++;
    g_frame_id++;
}

void s15b_row(int y, uint32_t *line640) { spc15_render_line(&g_s15, y, line640); }

/* ---- 상태 저장: ROM·시험 훅(구조체 끝)을 뺀 앞부분 ---- */
int s15b_st_get(const void **p, uint32_t *n)
{
    if (!g_on) return 0;
    *p = &g_s15; *n = (uint32_t)S15_STATE_SIZE;
    return 1;
}
int s15b_st_put(SpcFront *m, const uint8_t *p, uint32_t n)
{
    if (!g_on || n != S15_STATE_SIZE) return 0;
    Z80 keep = g_s15.cpu;                           /* 콜백·메모리 표는 지금 것 (Z80 구조체 하나 = 작음) */
    memcpy(&g_s15, p, n);
    g_s15.cpu.ctx = keep.ctx; g_s15.cpu.rdp = keep.rdp; g_s15.cpu.wrp = keep.wrp;
    g_s15.cpu.mem_read = keep.mem_read; g_s15.cpu.mem_write = keep.mem_write;
    g_s15.cpu.io_read = keep.io_read; g_s15.cpu.io_write = keep.io_write;
    for (int i = 0; i < 8; i++) { m->rd[i] = g_s15.ram + i * 0x2000; m->wr[i] = g_s15.ram + i * 0x2000; }
    if (m->tape) { m->tape_pos = spc15_tape_pos_bytes(&g_s15); g_tape_seen = m->tape_pos; }   /* 불러온 위치를 프런트엔드에도 알림 */
    g_frame_id++;
    return 1;
}
static uint32_t fnv(uint32_t h, uint32_t v) { for (int i = 0; i < 4; i++) { h ^= (v >> (8 * i)) & 0xFF; h *= 16777619u; } return h; }
uint32_t s15b_st_ver(void)
{
    uint32_t h = 2166136261u;
#define FP(v) h = fnv(h, (uint32_t)(v))
    FP(0x1500); FP(sizeof(Spc15)); FP(S15_STATE_SIZE); FP(offsetof(Spc15, cpu)); FP(offsetof(Spc15, ram)); FP(offsetof(Spc15, vram)); FP(offsetof(Spc15, pcg));
    FP(offsetof(Spc15, crtc)); FP(offsetof(Spc15, psg)); FP(offsetof(Spc15, kbd)); FP(offsetof(Spc15, tape_bit)); FP(offsetof(Spc15, frame_count)); FP(sizeof(Z80));
#undef FP
    return h | 1u;
}
