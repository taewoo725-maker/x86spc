/* 만든이: KimTaeWoo */
/* 도와준이: Lee.J.H */
/* x86spc - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/* spcbridge.c - SPC 기계 ↔ MSX 프런트엔드 다리. 설명은 spcbridge.h */
#include "spcbridge.h"

#include "mc6847.h"
#include "spc.h"
#include <string.h>

#include "spcfdd.h"
#include "spcvdp.h"
#include "spcbridge15.h"                /* SPC-1500: 기계 종류가 1500 이면 아래 함수들이 이쪽으로 넘김 */
#include "x1bridge.h"                    /* X1 / X1 turbo: 기계 종류가 X1 이면 이쪽으로 넘김 */
#include "x1bridge.h"                    /* X1 / X1 turbo: 기계 종류가 X1 이면 이쪽으로 넘김 */
static VDP g_card;                  /* VDP-UNIT 카드의 TMS9918A (본체 화면용 m->vdp 와는 따로) */
static int g_card_on;               /* VDP-UNIT 이 지금 꽂혀 있음 */
static int g_card_cfg;              /* 기종 프로필에 VDP-UNIT 이 있음 (사용자가 꽂고 뺄 수 있는 카드) */
static int g_vdp_user = 1;          /* 사용자가 켬(기본). 기종을 바꿔도 유지 */
static int g_disp;                  /* 화면 선택: 0 = 자동(카드 화면이 켜져 있으면 카드), 1 = 본체(MC6847), 2 = 카드 */
static int g_card_shown;            /* 지난 프레임에 카드 화면을 내보냈는가 */
static Spc g_spc;
static SpcFdd g_fdd;
static int g_fdd_on;
static Mc6847 g_vdg;
static uint32_t g_fb[MC6847_W * MC6847_H];

/* MC6847 의 색(RGB) → VDP 팔레트 번호. 프레임마다 표에서 찾는다 (색은 13가지뿐) */
static const uint8_t kPalRgb[16][3] = {
    { 0x30, 0xD2, 0x00 }, { 0xC1, 0xE5, 0x00 }, { 0x4C, 0x3A, 0xB4 }, { 0x9A, 0x32, 0x36 },   /* 0 Green 1 Yellow 2 Blue 3 Red */
    { 0xBF, 0xC8, 0xAD }, { 0x41, 0xAF, 0x71 }, { 0xC8, 0x4E, 0xF0 }, { 0xD4, 0x7F, 0x00 },   /* 4 Buff 5 Cyan 6 Magenta 7 Orange */
    { 0x26, 0x30, 0x16 },                                                                      /* 8 Black */
    { 0x00, 0x7C, 0x00 }, { 0x30, 0xD2, 0x00 },                                                /* 9 텍스트 배경 CSS0, 10 전경 CSS0 */
    { 0x6B, 0x27, 0x00 }, { 0xFF, 0xB7, 0x00 },                                                /* 11 배경 CSS1, 12 전경 CSS1 */
    { 0, 0, 0 }, { 0, 0, 0 }, { 0, 0, 0 },
};

static int g_pal_sent;
static uint32_t g_tape_pos_seen;    /* 마지막으로 프런트엔드에 알린 테이프 위치 (다르면 프런트엔드가 감은 것) */

static uint8_t rgb_to_index(uint32_t c)
{
    uint8_t r = (uint8_t)(c >> 16), g = (uint8_t)(c >> 8), b = (uint8_t)c;
    for (int i = 0; i < 13; i++) {
        if (kPalRgb[i][0] == r && kPalRgb[i][1] == g && kPalRgb[i][2] == b) return (uint8_t)i;
    }
    return 8;
}

int spcbridge_active(const SpcFront *m) { return m->spc_on; }

/* 프런트엔드가 MSX 의 메모리·CPU 콜백을 건드려도 안전하도록(BASIC 텍스트 변환·프린터 보기 등) SPC 메모리를 보여 준다 */
static uint8_t br_mem_read(void *ctx, uint16_t a) { (void)ctx; return g_spc.ipl ? g_spc.rom[a & 0x7FFF] : g_spc.ram[a]; }
static void br_mem_write(void *ctx, uint16_t a, uint8_t v) { (void)ctx; g_spc.ram[a] = v; }
static uint8_t br_io_read(void *ctx, uint16_t p) { (void)ctx; (void)p; return 0xFF; }
static void br_io_write(void *ctx, uint16_t p, uint8_t v) { (void)ctx; (void)p; (void)v; }

int spcbridge_setup(SpcFront *m, const uint8_t *rom, uint32_t rom_n, const uint8_t *font, uint32_t font_n)
{
    s15b_off();                                     /* SPC-1000 으로 켬 (SPC-1500 이었으면 끔) */
    x1b_off();
    spcm_init(&g_spc, SPC_MODEL_1000);
    g_fdd_on = 0; g_card_on = 0; g_card_cfg = 0; g_card_shown = 0;
    if (!spcm_load_rom(&g_spc, rom, rom_n)) return 0;
    mc6847_init(&g_vdg);
    if (font && font_n) mc6847_load_font(&g_vdg, font, font_n);
    m->spc_on = 1;
    for (int i = 0; i < 8; i++) { m->rd[i] = g_spc.ram + i * 0x2000; m->wr[i] = g_spc.ram + i * 0x2000; }
    m->cpu.ctx = m;
    m->cpu.mem_read = br_mem_read;
    m->cpu.mem_write = br_mem_write;
    m->cpu.io_read = br_io_read;
    m->cpu.io_write = br_io_write;
    spcbridge_reset(m);
    return 1;
}

int spcbridge_fdd_setup(SpcFront *m, const uint8_t *rom, uint32_t rom_n)
{
    (void)m;
    g_fdd_on = 0;
    spcfdd_init(&g_fdd);
    if (!spcfdd_load_rom(&g_fdd, rom, rom_n)) return 0;
    spcm_attach_fdd(&g_spc, &g_fdd);
    g_fdd_on = 1;
    return 1;
}
/* VDP-UNIT 은 기종 프로필(VdpUnit=)로 "있는 카드"(g_card_cfg)가 되고, 사용자가 화면 창에서 "꽂음"(g_vdp_user)을 켜고 끈다.
 * 빼면 포트 0xC800/0xC801 이 응답하지 않고 줄 그리기 훅도 멈추며 화면은 본체(MC6847)로 돌아간다. */
static void card_plug(int on)
{
    if (on && !g_card_on) { spcvdp_attach(&g_spc, &g_card); g_card_on = 1; }                 /* 새로 꽂음: 칩은 리셋 상태 */
    else if (!on && g_card_on) { g_spc.vdp_rd = 0; g_spc.vdp_wr = 0; g_spc.vdp_tick = 0; g_spc.vdp_user = 0; g_card_on = 0; }
}
int spcbridge_vdp_setup(SpcFront *m)
{
    (void)m;
    g_card_cfg = 1;
    card_plug(g_vdp_user);
    return 1;
}
void spcbridge_vdp_user(int on)
{
    g_vdp_user = on ? 1 : 0;
    if (g_card_cfg) card_plug(g_vdp_user);
}
int spcbridge_vdp_exists(void) { return g_card_cfg; }
const uint8_t *spcbridge_card_vram(void) { return g_card_on ? g_card.vram : 0; }   /* 시험용: VDP-UNIT 의 VRAM */
int spcbridge_card_reg(int i) { return g_card_on && i >= 0 && i < 8 ? g_card.reg[i] : -1; }   /* 시험용: VDP-UNIT 레지스터 R0~R7 (꽂혀 있지 않으면 -1) */
int spcbridge_vdp_present(const SpcFront *m) { return m->spc_on && g_card_on; }
void spcbridge_set_display(int mode) { g_disp = mode < 0 || mode > 2 ? 0 : mode; }
int spcbridge_get_display(void) { return g_disp; }
int spcbridge_card_shown(void) { return g_card_on && g_card_shown; }

/* 시험 전용: 카드에 그래픽 I 화면(파란 바탕, 왼쪽 위에 흰 사각 몇 개)을 직접 만듦 — 프런트엔드로 카드 화면이 나가는지 보려고 */
void spcbridge_card_demo(void)
{
    if (!g_card_on) return;
    static const uint8_t r[8] = { 0x00, 0xC0, 0x05, 0x20, 0x00, 0, 0, 0x04 };
    for (int i = 0; i < 8; i++) { if (i == 5 || i == 6) continue; vdp_write_ctrl(&g_card, r[i]); vdp_write_ctrl(&g_card, (uint8_t)(0x80 | i)); }
    vdp_write_ctrl(&g_card, 0x08); vdp_write_ctrl(&g_card, 0x40);
    for (int i = 0; i < 8; i++) vdp_write_data(&g_card, 0xFF);
    vdp_write_ctrl(&g_card, 0x00); vdp_write_ctrl(&g_card, 0x48);
    vdp_write_data(&g_card, 0xF4);
    vdp_write_ctrl(&g_card, 0x00); vdp_write_ctrl(&g_card, 0x54);
    for (int i = 0; i < 40; i++) vdp_write_data(&g_card, (uint8_t)(i % 3 == 0 ? 1 : 0));
}

/* 카드 화면을 프런트엔드의 VDP 프레임 버퍼로 (TMS9918A 의 줄 단위 결과를 그대로) */
static void present_card(VDP *v, const VDP *c)
{
    v->v9938 = 0; v->v9958 = 0;
    memcpy(v->palette, c->palette, sizeof v->palette);
    memcpy(v->pal256, c->pal256, sizeof v->pal256);
    int ns = c->pal_nsnap > 0 && c->pal_nsnap <= VDP_PAL_SNAPS ? c->pal_nsnap : 1;
    for (int s = 0; s < ns; s++) memcpy(v->pal_snap[s], c->pal_snap[s], sizeof v->pal_snap[s]);
    v->pal_nsnap = ns; v->pal_cur = c->pal_cur;
    v->lines = c->lines;
    int n = c->lines < VDP_H ? c->lines : VDP_H;
    for (int y = 0; y < n; y++) {
        memcpy(v->fb[y], c->fb[y], VDP_W);
        v->line_direct[y] = c->line_direct[y];
        v->line_bd[y] = c->line_bd[y];
        v->line_pal[y] = c->line_pal[y];
        v->line_eo[y] = c->line_eo[y];
        v->line_adj[y] = c->line_adj[y];
    }
    v->reg[0] = c->reg[0]; v->reg[1] = c->reg[1] | 0x40; v->reg[7] = c->reg[7];
    v->pal_dirty = 1;
}

int spcbridge_fdd_present(const SpcFront *m) { if (x1b_on()) return x1b_fdd_present(); if (s15b_on()) return s15b_fdd_present(); return m->spc_on && g_fdd_on; }
int spcbridge_disk_insert(SpcFront *m, int d, uint8_t *data, uint32_t size, int wp)
{
    (void)m;
    if (x1b_on()) return x1b_disk_insert(d, data, size, wp);
    if (s15b_on()) return s15b_disk_insert(d, data, size, wp);
    return g_fdd_on ? spcfdd_insert(&g_fdd, d & 1, data, size, wp) : 0;
}
int spcbridge_disk_insert_d88(SpcFront *m, int d, uint8_t *data, uint32_t size)
{
    (void)m;
    if (x1b_on()) return x1b_disk_insert_d88(d, data, size);
    if (s15b_on()) return s15b_disk_insert_d88(d, data, size);
    return g_fdd_on ? spcfdd_insert_d88(&g_fdd, d & 1, data, size) : 0;
}
void spcbridge_disk_eject(SpcFront *m, int d) { (void)m; if (x1b_on()) { x1b_disk_eject(d); return; } if (s15b_on()) { s15b_disk_eject(d); return; } if (g_fdd_on) spcfdd_eject(&g_fdd, d & 1); }
int spcbridge_disk_dirty(const SpcFront *m, int d) { (void)m; if (x1b_on()) return x1b_disk_dirty(d); if (s15b_on()) return s15b_disk_dirty(d); return g_fdd_on && g_fdd.drv[d & 1].dirty; }
void spcbridge_disk_clean(SpcFront *m, int d) { (void)m; if (x1b_on()) { x1b_disk_clean(d); return; } if (s15b_on()) { s15b_disk_clean(d); return; } if (g_fdd_on) g_fdd.drv[d & 1].dirty = 0; }
int spcbridge_fdd_busy(const SpcFront *m) { (void)m; if (x1b_on()) return x1b_fdd_busy(); if (s15b_on()) return s15b_fdd_busy(); return g_fdd_on && g_fdd.motor; }

int spcbridge_st_get(const SpcFront *m, int which, const void **p, uint32_t *n)
{
    if (!m->spc_on) return 0;
    if (x1b_on()) return which == 0 ? x1b_st_get(p, n) : 0;
    if (s15b_on()) return which == 0 ? s15b_st_get(p, n) : which == 1 ? s15b_fdd_st_get(p, n) : 0;
    if (which == 0) { *p = &g_spc; *n = (uint32_t)sizeof g_spc; return 1; }
    if (which == 1 && g_fdd_on) { *p = &g_fdd; *n = (uint32_t)sizeof g_fdd; return 1; }
    if (which == 2 && g_card_on) { *p = &g_card; *n = (uint32_t)offsetof(VDP, fb); return 1; }   /* 화면 버퍼(fb) 앞까지 — 다음 프레임에 다시 그려짐 */
    return 0;
}

/* 덩이 판 = 구조체 배치 지문 (크기 + 주요 칸의 위치). 같은 크기여도 칸 순서가 바뀌면 판이 달라져 옛 상태를 건너뜀 (불러올 때 엉뚱한 값이 덮이는 것 방지) */
static uint32_t fnv(uint32_t h, uint32_t v) { for (int i = 0; i < 4; i++) { h ^= (v >> (8 * i)) & 0xFF; h *= 16777619u; } return h; }
uint32_t spcbridge_st_ver(int which)
{
    if (x1b_on() && which == 0) return x1b_st_ver();
    if (s15b_on() && which == 0) return s15b_st_ver();
    uint32_t h = 2166136261u;
#define FP(v) h = fnv(h, (uint32_t)(v))
    if (which == 0) {
        FP(sizeof(Spc)); FP(offsetof(Spc, cpu)); FP(offsetof(Spc, ram)); FP(offsetof(Spc, vram)); FP(offsetof(Spc, psg));
        FP(offsetof(Spc, kbd)); FP(offsetof(Spc, tape_bit)); FP(offsetof(Spc, rec_buf)); FP(offsetof(Spc, frame_count));
        FP(offsetof(Spc, fdd)); FP(sizeof(Z80));
    } else if (which == 1) {
        FP(sizeof(SpcFdd)); FP(offsetof(SpcFdd, cpu)); FP(offsetof(SpcFdd, ram)); FP(offsetof(SpcFdd, phase)); FP(offsetof(SpcFdd, motor));
    } else {
        FP(sizeof(VDP)); FP(offsetof(VDP, fb)); FP(offsetof(VDP, reg));
    }
#undef FP
    return h | 1u;                                  /* 0 이 아님 (옛 판 1 과도 다름) */
}

static void z80_keep(Z80 *dst, const Z80 *old)      /* 콜백·메모리 표는 지금 것 */
{
    dst->ctx = old->ctx; dst->rdp = old->rdp; dst->wrp = old->wrp;
    dst->mem_read = old->mem_read; dst->mem_write = old->mem_write;
    dst->io_read = old->io_read; dst->io_write = old->io_write;
}

int spcbridge_st_put(SpcFront *m, int which, const uint8_t *p, uint32_t n)
{
    if (!m->spc_on) return 0;
    if (x1b_on()) return which == 0 ? x1b_st_put(m, p, n) : 0;
    if (s15b_on()) return which == 0 ? s15b_st_put(m, p, n) : which == 1 ? s15b_fdd_st_put(p, n) : 0;
    if (which == 0) {
        if (n != sizeof g_spc) return 0;
        Spc old = g_spc;                            /* 포인터 필드를 위해 (108 KB, 불러올 때만) */
        memcpy(&g_spc, p, n);
        g_spc.prof = old.prof; g_spc.tape = old.tape; g_spc.fdd = old.fdd;
        g_spc.on_io = old.on_io; g_spc.on_io_user = old.on_io_user;
        g_spc.vdp_rd = old.vdp_rd; g_spc.vdp_wr = old.vdp_wr; g_spc.vdp_tick = old.vdp_tick; g_spc.vdp_user = old.vdp_user;
        z80_keep(&g_spc.cpu, &old.cpu);
        if (!g_spc.tape) { g_spc.tape_len = 0; g_spc.tape_bit = 0; }
        else g_spc.tape_len = old.tape_len;
        g_spc.rec_n = 0;
        for (int i = 0; i < 8; i++) { m->rd[i] = g_spc.ram + i * 0x2000; m->wr[i] = g_spc.ram + i * 0x2000; }
        g_pal_sent = 1;                             /* 팔레트를 다시 보냄 */
        return 1;
    }
    if (which == 2 && g_card_on) {
        if (n != offsetof(VDP, fb)) return 0;
        memcpy(&g_card, p, n);
        return 1;
    }
    if (which == 1 && g_fdd_on) {
        if (n != sizeof g_fdd) return 0;
        SpcFdd old = g_fdd;
        memcpy(&g_fdd, p, n);
        z80_keep(&g_fdd.cpu, &old.cpu);
        memcpy(g_fdd.rom, old.rom, sizeof g_fdd.rom);
        g_fdd.trace = 0;
        for (int d = 0; d < 2; d++) { int pcn = g_fdd.drv[d].pcn; g_fdd.drv[d] = old.drv[d]; g_fdd.drv[d].pcn = pcn; g_fdd.drv[d].dirty = 0; }
        return 1;
    }
    return 0;
}

void spcbridge_st_missing(SpcFront *m, int which)
{
    (void)m;
    if (x1b_on()) return;
    if (s15b_on()) { if (which == 1) s15b_fdd_missing(); return; }
    if (which == 1 && g_fdd_on) spcfdd_reset(&g_fdd);
    if (which == 2 && g_card_on) spcvdp_reset(&g_card);
}

void spcbridge_reset(SpcFront *m)
{
    if (x1b_on()) { x1b_reset(m); return; }
    if (s15b_on()) { s15b_reset(m); return; }
    spcm_reset(&g_spc);
    if (g_card_on) spcvdp_reset(&g_card);
    g_card_shown = 0;
    VDP *v = &m->vdp;
    memset(v->fb, 8, sizeof v->fb);
    v->lines = 192;
    v->reg[0] = 0;
    v->reg[1] = 0x40;               /* 화면 표시 켜짐, 256폭 모드 */
    v->v9938 = 1;                   /* 팔레트를 레지스터(palette[])로 쓰는 쪽 (TMS9918 은 고정 팔레트) */
    v->v9958 = 0;
    for (int i = 0; i < 16; i++) for (int k = 0; k < 3; k++) v->palette[i][k] = kPalRgb[i][k];
    memcpy(v->pal256, v->palette, sizeof v->palette);
    for (int s = 0; s < VDP_PAL_SNAPS; s++) memcpy(v->pal_snap[s], v->palette, sizeof v->palette);
    v->pal_nsnap = 1;
    v->pal_cur = 0;
    v->pal_dirty = 1;
    g_pal_sent = 1;
}

void spcbridge_tape_insert(SpcFront *m)
{
    if (x1b_on()) { x1b_tape_insert(m); return; }
    if (s15b_on()) { s15b_tape_insert(m); return; }
    spcm_tape_insert(&g_spc, m->tape, m->tape_size);
    g_tape_pos_seen = 0;
    m->tape_pos = 0;
}

void spcbridge_key(SpcFront *m, int row, int bit, int down)
{
    (void)m;
    if (x1b_on() || s15b_on()) return;              /* SPC-1500·X1 은 매 프레임 m->kbd 를 읽음 */
    spcm_key(&g_spc, row, bit, down);
}

void spcbridge_run_frame(SpcFront *m)
{
    if (x1b_on()) { x1b_run_frame(m); return; }
    if (s15b_on()) { s15b_run_frame(m); return; }
    VDP *v = &m->vdp;
    /* 프런트엔드가 켤 때 기본 팔레트로 덮어써도 매 프레임 SPC 팔레트로 되돌림 */
    if (!g_card_shown && memcmp(v->palette, kPalRgb, sizeof v->palette)) {
        memcpy(v->palette, kPalRgb, sizeof v->palette);
        memcpy(v->pal256, kPalRgb, sizeof v->palette);
        for (int s = 0; s < VDP_PAL_SNAPS; s++) memcpy(v->pal_snap[s], kPalRgb, sizeof v->palette);
        v->pal_nsnap = 1;
        v->pal_dirty = 1;
    }
    {   /* 프런트엔드 조이스틱(비트 0 위 1 아래 2 왼쪽 3 오른쪽 4 A 5 B) → SPC-1000 PSG 포트 A 비트. 본체 조이스틱 단자는 하나라 두 포트를 합침 */
        uint8_t j = (uint8_t)(m->joy[0] | m->joy[1]), v = 0;
        if (j & 1)  v |= 0x08;      /* 위 */
        if (j & 2)  v |= 0x10;      /* 아래 */
        if (j & 4)  v |= 0x04;      /* 왼쪽 */
        if (j & 8)  v |= 0x02;      /* 오른쪽 */
        if (j & 16) v |= 0x01;      /* 버튼 1 */
        if (j & 32) v |= 0x20;      /* 버튼 2 */
        g_spc.joy = v;
    }
    for (int l = 0; l < 10; l++) g_spc.kbd[l] = m->kbd[l];   /* 프런트엔드가 PC 키를 매트릭스로 바꿔 m->kbd 에 써 둠 */

    /* 카세트: 프런트엔드의 테이프 버퍼·위치(감기·위치 메뉴)와 맞춤 */
    if (m->tape != g_spc.tape) spcm_tape_insert(&g_spc, m->tape, m->tape_size);
    else if (m->tape) g_spc.tape_len = m->tape_size;
    if (m->tape && m->tape_pos != g_tape_pos_seen) spcm_tape_set_pos_bytes(&g_spc, m->tape_pos);

    g_spc.psg.vol_tone = (uint8_t)m->ch_vol[SPC_CH_PSG];       /* 믹서 음량 */
    g_spc.psg.vol_click = (uint8_t)m->ch_vol[SPC_CH_KEY];      /* 카세트 소리 크기 = 믹서 KEY 채널 */
    g_spc.psg.buf_n = 0;
    spcm_run_frame(&g_spc);
    psg_sync(&g_spc.psg, g_spc.cpu.cycles);                     /* 프레임 끝까지 소리 만들기 */
    {   /* 소리 → 프런트엔드: psg.buf(모노 합), out_l·out_r(좌우), lvl(계기). MSX 의 spc_run_frame 믹서와 같은 규칙 (PSG 만) */
        int n = g_spc.psg.buf_n < PSG_FRAME_MAX ? g_spc.psg.buf_n : PSG_FRAME_MAX;
        int p = m->stereo ? m->pan[SPC_CH_PSG] : 0;
        if (p > 100) p = 100;
        if (p < -100) p = -100;
        int gl = 256 * (100 - (p > 0 ? p : 0)) / 100, gr = 256 * (100 + (p < 0 ? p : 0)) / 100;
        uint32_t peak = 0;
        for (int i = 0; i < n; i++) {
            int32_t v = g_spc.psg.buf[i] * 1196 / 1000;       /* openMSX 와 같은 크기 */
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
        if (g_spc.psg.tone_seen) {
            m->lvl[SPC_CH_PSG] = (uint16_t)(peak > 65535 ? 65535 : peak);
            m->psg.tone_seen = 1;
        }
        m->chip_act = g_spc.psg.tone_seen ? 1 : 0;
        g_spc.psg.tone_seen = 0;
    }
    for (int l = 0; l < 11; l++) m->kbd_row_reads[l] = g_spc.kbd_reads[l];

    m->tape_motor = g_spc.motor;
    {   /* 녹음된 바이트를 테이프 끝에 이어 붙임 (빈 테이프면 .cas 머리부터). 파일 저장은 프런트엔드가 모터가 멈추면 함 */
        uint8_t tmp[256];
        int n, wrote = 0;
        while ((n = spcm_tape_take_rec(&g_spc, tmp, (int)sizeof tmp)) > 0) {
            if (!m->tape) continue;
            if (m->tape_size == 0 && m->tape_cap >= SPC_CAS_HEADER) {
                memset(m->tape, 0, SPC_CAS_HEADER);
                memcpy(m->tape, "SPC-1000.CASfmt", 15);
                m->tape_size = SPC_CAS_HEADER;
            }
            if (m->tape_size + (uint32_t)n > m->tape_cap) continue;     /* 가득 참: 버림 */
            memcpy(m->tape + m->tape_size, tmp, (size_t)n);
            m->tape_size += (uint32_t)n;
            m->tape_dirty = 1;
            wrote = 1;
        }
        if (wrote) { g_spc.tape_len = m->tape_size; spcm_tape_set_pos_bytes(&g_spc, m->tape_size); }
    }
    if (m->tape) { m->tape_pos = spcm_tape_pos_bytes(&g_spc); g_tape_pos_seen = m->tape_pos; }
    /* 화면 선택: VDP-UNIT 카드가 있고 (자동이면 카드 표시가 켜져 있을 때) 카드 화면, 아니면 본체 MC6847 */
    int use_card = g_card_on && (g_disp == 2 || (g_disp == 0 && (g_card.reg[1] & 0x40)));
    if (use_card) {
        present_card(v, &g_card);
        g_card_shown = 1;
        v->frame++;
        m->frame++;
        return;
    }
    if (g_card_shown) {                                         /* 카드 → 본체 화면으로 돌아옴: SPC 팔레트로 */
        g_card_shown = 0;
        v->v9938 = 1; v->v9958 = 0;
        memcpy(v->palette, kPalRgb, sizeof v->palette);
        memcpy(v->pal256, kPalRgb, sizeof v->palette);
        for (int s = 0; s < VDP_PAL_SNAPS; s++) memcpy(v->pal_snap[s], kPalRgb, sizeof v->palette);
        v->pal_nsnap = 1; v->pal_dirty = 1;
    }
    mc6847_render(&g_vdg, g_spc.vram, g_spc.gmode, g_fb);

    /* 보더 색 = 화면 모서리 색 → backdrop(R#7) */
    uint8_t bd = rgb_to_index(g_fb[0]);
    v->reg[7] = bd;
    for (int y = 0; y < 192; y++) {
        const uint32_t *src = &g_fb[(y + MC6847_BORDER_Y) * MC6847_W + MC6847_BORDER_X];
        uint8_t *dst = v->fb[y];
        for (int x = 0; x < 256; x++) {
            uint8_t c = rgb_to_index(src[x]);
            dst[2 * x] = c;
            dst[2 * x + 1] = c;
        }
        v->line_direct[y] = 0;
        v->line_bd[y] = bd;
        v->line_pal[y] = 0;
        v->line_eo[y] = 0;
        v->line_adj[y] = 0;
    }
    v->lines = 192;
    v->frame++;
    m->frame++;
    if (g_pal_sent) { v->pal_dirty = 1; g_pal_sent = 0; }
}
