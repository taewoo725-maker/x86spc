/* 만든이: KimTaeWoo */
/* x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/* spc1500.c - 삼성 SPC-1500 머신. 설명·근거는 spc1500.h 와 docs/08_SPC1500분석.md */
#include "spc1500.h"

#include "spcfdd.h"

#include <string.h>

/* ------------------------------------------------------------------ 메모리 */
static uint8_t cb_mem_read(void *ctx, uint16_t a)
{
    Spc15 *s = (Spc15 *)ctx;
    if (a >= 0x8000) return s->ram[a];
    if (s->ram_sel) return s->ram[a];
    return (s->psg_reg[15] & 0x02) ? s->ipl[a] : s->basic[a];      /* PSG 포트 B bit1: 1 = IPL, 0 = BASIC */
}
static void cb_mem_write(void *ctx, uint16_t a, uint8_t v)     /* 쓰기는 항상 RAM */
{
    Spc15 *s = (Spc15 *)ctx;
    s->ram[a] = v;
    if (s->on_mem_write) s->on_mem_write(s->on_mem_user, a, v, s->cpu.pc);
}

/* ------------------------------------------------------------------ 비디오·그래픽 RAM (I/O 주소 0x2000~) */
static uint32_t vram_index(uint16_t port)
{
    uint32_t a = port;
    if (a < 0x4000) a &= ~0x800u;          /* 0x2000~0x3FFF 는 bit 11 별칭 (MAME) */
    return a - 0x2000;
}
static void vram_write(Spc15 *s, uint16_t port, uint8_t v)
{
    s->vram[vram_index(port)] = v;
}
/* 더블 액세스 모드(8255 포트 C bit5 0→1 ~ 다음 I/O 읽기): 어떤 포트든 쓰기가 장치로 가지 않고 그 오프셋(하위 14비트)의
 * 그래픽 3면(청 0x4000·적 0x8000·녹 0xC000)에 같이 써진다. ROM 0x0F66 이 포트 0x3FFF~0x0000 에 0 을 써서 48 KB 그래픽을 지움 (ROM 으로 확인) */
static void vram_write_dbl(Spc15 *s, uint16_t port, uint8_t v)
{
    uint32_t off = port & 0x3FFF;
    s->vram[0x2000 + off] = v; s->vram[0x6000 + off] = v; s->vram[0xA000 + off] = v;
}

/* ------------------------------------------------------------------ 카세트 (SPC-1000 과 같은 규격 — src/spc.c 와 같은 방식)
 * 재생은 비트마다 "낮음 -> 높음" 순서. 녹음은 높음 폭이 문턱보다 길면 1. */
#define TAPE_LOW0 945
#define TAPE_HIGH0 903
#define TAPE_LOW1 1785
#define TAPE_HIGH1 1743
#define TAPE_REC_THRESHOLD 1320
#define CAS_HEADER 16

static void tape_mon(Spc15 *s, int level)       /* 카세트 신호를 소리로 (모터가 돌 때만) */
{
    psg_sync(&s->psg, s->cpu.cycles);
    psg_set_click(&s->psg, level);
}
static uint64_t tape_total_bits(const Spc15 *s)
{
    if (!s->tape) return 0;
    if (s->tape_fmt == 1) return s->tape_len;
    return s->tape_len > CAS_HEADER ? (uint64_t)(s->tape_len - CAS_HEADER) * 8u : 0;
}
static int tape_bit_at(const Spc15 *s, uint64_t i)
{
    if (s->tape_fmt == 1) return s->tape[i] & 1;
    return (s->tape[CAS_HEADER + (uint32_t)(i >> 3)] >> (7 - (int)(i & 7))) & 1;
}
static void tape_start_bit(Spc15 *s)
{
    s->tape_cur = tape_bit_at(s, s->tape_bit);
    s->tape_phase = 0;
    s->tape_left = s->tape_cur ? TAPE_LOW1 : TAPE_LOW0;
}
void spc15_tape_insert(Spc15 *s, const uint8_t *data, uint32_t len)
{
    s->tape = data;
    s->tape_len = len;
    s->tape_fmt = 0;
    if (data && !(len >= CAS_HEADER && !memcmp(data, "SPC-1000", 8))) {      /* 앞 64바이트가 모두 '0'/'1' 이면 .tap */
        uint32_t k = len < 64 ? len : 64; int tap = k > 0;
        for (uint32_t i = 0; i < k; i++) if (data[i] != '0' && data[i] != '1') tap = 0;
        s->tape_fmt = tap;
    }
    s->tape_bit = 0; s->tape_phase = 0; s->tape_left = 0; s->tape_in = 0;
    if (tape_total_bits(s)) tape_start_bit(s);
}
uint32_t spc15_tape_pos_bytes(const Spc15 *s)
{
    return s->tape_fmt == 1 ? (uint32_t)s->tape_bit : (uint32_t)(CAS_HEADER + (s->tape_bit >> 3));
}
void spc15_tape_set_pos_bytes(Spc15 *s, uint32_t pos)
{
    uint64_t b = s->tape_fmt == 1 ? pos : (pos > CAS_HEADER ? (uint64_t)(pos - CAS_HEADER) * 8u : 0);
    uint64_t total = tape_total_bits(s);
    s->tape_bit = b < total ? b : total;
    if (s->tape_bit < total) tape_start_bit(s); else { s->tape_phase = 0; s->tape_left = 0; s->tape_in = 0; }
}
static void tape_advance(Spc15 *s, int cycles)
{
    if (!s->motor || !s->tape) return;
    uint64_t total = tape_total_bits(s);
    while (cycles > 0 && s->tape_bit < total) {
        if (s->tape_left > cycles) { s->tape_left -= cycles; cycles = 0; break; }
        cycles -= s->tape_left;
        if (s->tape_phase == 0) {                       /* 낮음 끝 -> 높음 */
            s->tape_phase = 1;
            s->tape_left = s->tape_cur ? TAPE_HIGH1 : TAPE_HIGH0;
        } else {                                        /* 높음 끝 -> 다음 비트 */
            s->tape_bit++;
            if (s->tape_bit >= total) { s->tape_left = 0; break; }
            tape_start_bit(s);
        }
        s->tape_in = s->tape_phase;
    }
    if (s->tape_bit >= total) s->tape_in = 0;           /* 테이프 끝: 무신호 */
    if (s->tape_in != s->tape_mon_on && (s->tape_bit < total || s->tape_mon_on)) { tape_mon(s, s->tape_in); s->tape_mon_on = (uint8_t)s->tape_in; }
}
static void rec_edge(Spc15 *s, int level)
{
    if (!s->motor) { s->rec_level = level; return; }
    tape_mon(s, level);
    if (level && !s->rec_level) {
        s->rec_rise = s->cpu.cycles;
    } else if (!level && s->rec_level) {
        int bit = (s->cpu.cycles - s->rec_rise) > TAPE_REC_THRESHOLD;
        s->rec_acc = (uint8_t)((s->rec_acc << 1) | bit);
        s->rec_bits++;
        if (++s->rec_acc_n == 8) {
            if (s->rec_n < (int)sizeof s->rec_buf) s->rec_buf[s->rec_n++] = s->rec_acc;
            s->rec_acc = 0; s->rec_acc_n = 0;
        }
    }
    s->rec_level = level;
}
int spc15_tape_take_rec(Spc15 *s, uint8_t *out, int cap)
{
    if (!s->motor && s->rec_acc_n && s->rec_n < (int)sizeof s->rec_buf) {      /* 모터가 멈추면 남은 비트를 바이트로 채움 */
        s->rec_buf[s->rec_n++] = (uint8_t)(s->rec_acc << (8 - s->rec_acc_n));
        s->rec_acc = 0; s->rec_acc_n = 0;
    }
    int n = s->rec_n < cap ? s->rec_n : cap;
    memcpy(out, s->rec_buf, (size_t)n);
    if (n < s->rec_n) memmove(s->rec_buf, s->rec_buf + n, (size_t)(s->rec_n - n));
    s->rec_n -= n;
    return n;
}

/* ------------------------------------------------------------------ PSG (0x1B00 데이터, 0x1C00 주소) */
static uint8_t psg_data_read(Spc15 *s)
{
    int r = s->psg_sel & 15;
    if (r == 14) {                           /* 포트 A 입력: bit4 DIP 언어, bit7 DIP 세로 해상도, 나머지 조이스틱 (눌림 = 0) */
        uint8_t v = 0x6F;
        if (s->dip & S15_DIP_KOREAN) v |= 0x10;
        if (s->dip & S15_DIP_VRES400) v |= 0x80;
        v &= (uint8_t)~(s->joy & 0x6F);
        return v;
    }
    return s->psg_reg[r];
}
static void psg_data_write(Spc15 *s, uint8_t v)
{
    int r = s->psg_sel & 15;
    uint8_t old = s->psg_reg[r];
    s->psg_reg[r] = v;
    if (r < 14) { psg_sync(&s->psg, s->cpu.cycles); psg_write(&s->psg, (uint8_t)r, v); }
    else if (r == 15) {
        if ((old & 0x80) && !(v & 0x80)) {                            /* 카세트 모터: bit7 하강마다 토글 */
            s->motor = !s->motor;
            if (!s->motor) { tape_mon(s, 0); s->tape_mon_on = 0; }
        }
        if ((old ^ v) & 0x02) s->ram_sel = 0;   /* bit1(IPL/BASIC 선택)이 **바뀔 때** 읽기 뱅크를 곧바로 ROM 으로 돌림 — RAM 선택(1E00)을 덮어씀.
                                                   (ROM 0xF780 루틴이 BASIC ROM 을 RAM 에 복사하려면 필요: ROM 으로 확인. 같은 값을 다시 쓰는 것은 무시) */
    }
}

/* ------------------------------------------------------------------ 8255 (0x1A00~0x1A03) */
static uint8_t ppi_read(Spc15 *s, int reg)
{
    switch (reg & 3) {
    case 1: {                                /* 포트 B 입력 */
        uint8_t v = 0;
        if (!s->motor) v |= 0x01;            /* 카세트 정지 또는 모터 꺼짐 */
        if (s->tape_in) v |= 0x02;
        if (s->dip & S15_DIP_COL80) v |= 0x10;
        if (s->frame_pos >= S15_FRAME_CYCLES - S15_VBLANK_CYCLES) v |= 0x80;   /* CRTC vsync */
        return v;
    }
    case 0: return s->ppi_a;
    case 2: return s->ppi_c;
    default: return s->ppi_ctrl;
    }
}
static void ppi_port_c(Spc15 *s, uint8_t v)
{
    uint8_t old = s->ppi_c;
    s->ppi_c = v;
    if ((v & 0x20) && !(old & 0x20)) s->dbl = 1;            /* bit5 0→1: 더블 액세스 켜짐 */
    if ((v ^ old) & 0x01) { rec_edge(s, v & 1); s->cass_out = (uint8_t)(v & 1); }
}
static void ppi_write(Spc15 *s, int reg, uint8_t v)
{
    switch (reg & 3) {
    case 0: s->ppi_a = v; break;
    case 2: ppi_port_c(s, v); break;
    case 3:
        if (v & 0x80) { s->ppi_ctrl = v; ppi_port_c(s, 0); }  /* 모드 설정: 출력 포트 지움 */
        else {                                                /* BSR: 포트 C 한 비트 */
            int bit = (v >> 1) & 7;
            uint8_t c = s->ppi_c;
            if (v & 1) c |= (uint8_t)(1u << bit); else c &= (uint8_t)~(1u << bit);
            ppi_port_c(s, c);
        }
        break;
    default: break;
    }
}

/* ------------------------------------------------------------------ PCG (0x1400~0x17FF) */
/* PCG 가 가리키는 글자 코드: 속성에 PCG 비트(0x20)가 켜진 칸을 후보 0x7FF·0x3FF·0x5FF·0x1FF 순으로 찾고(없으면 0x3FF), 그 칸의 글자 코드 (MAME spc1500.cpp get_pcg_addr 와 같음) */
static int pcg_cell(const Spc15 *s)
{
    static const int cand[4] = { 0x7FF, 0x3FF, 0x5FF, 0x1FF };
    for (int i = 0; i < 4; i++) if (s->vram[cand[i]] & 0x20) return cand[i];
    return 0x3FF;
}
static int pcg_code(const Spc15 *s) { return s->vram[0x1000 + pcg_cell(s)]; }
/* PCG·글꼴 한 글자의 줄 수: CRTC R9 < 15 면 8줄, 아니면 16줄. 주소 = 글자 코드 × 줄 수 + (포트 하위 비트 = 행).
 * ROM 의 YCGSET(0x16BD)이 영문(8줄)은 포트 base+0..7, 한글 모드(16줄)는 base+0..15 로 오름차순으로 쓰는 것으로 확인 */
static int pcg_rows(const Spc15 *s) { return s->crtc[9] < 15 ? 8 : 16; }
static uint8_t pcg_read(Spc15 *s, uint16_t port)
{
    int rows = pcg_rows(s), idx = pcg_code(s) * rows + (port & (rows - 1));
    if (!(s->vram[pcg_cell(s)] & 0x20))                                /* PCG 칸이 아니면 글꼴 ROM (YCGREAD 가 속성 0 으로 두고 0x14xx~ 를 읽음) */
        return s->font[((rows == 16 ? 0x1000 : 0) + idx) & 0x7FFF];
    int plane = (port >> 8) - 0x15; if (plane < 0) plane = 2;
    return s->pcg[plane][idx & 0x7FF];
}
static void pcg_write(Spc15 *s, uint16_t port, uint8_t v)
{
    int plane = (port >> 8) - 0x15; if (plane < 0 || plane > 2) return;
    int rows = pcg_rows(s);
    s->pcg[plane][(pcg_code(s) * rows + (port & (rows - 1))) & 0x7FF] = v;
}

/* ------------------------------------------------------------------ I/O 콜백 */
static uint8_t cb_io_read(void *ctx, uint16_t port)
{
    Spc15 *s = (Spc15 *)ctx;
    uint8_t v = 0xFF;
    if (port >= 0x2000) v = s->vram[vram_index(port)];
    else switch (port >> 8) {
    case 0x14: case 0x15: case 0x16: case 0x17: v = pcg_read(s, port); break;
    case 0x18: v = (port & 1) ? s->crtc[s->crtc_idx & 31] : 0; break;
    case 0x19: { int r = port & 0x0F; if (r < 10) { s->kbd_reads[r]++; v = s->kbd[r]; } } break;
    case 0x1A: v = ppi_read(s, port & 3); break;
    case 0x1B: v = psg_data_read(s); break;
    case 0x0E:                                                                                         /* X1 한자 ROM (선택 장치): 0E80 왼쪽·0E81 오른쪽 바이트, 0E81 을 읽으면 다음 줄 */
        if (s->kanji && (port & 0xFF) == 0x80) v = s->kanji[(((uint32_t)s->kj_addr >> 4) * 32 + (s->kj_addr & 15)) & 0x1FFFF];
        else if (s->kanji && (port & 0xFF) == 0x81) { v = s->kanji[(((uint32_t)s->kj_addr >> 4) * 32 + 16 + (s->kj_addr & 15)) & 0x1FFFF]; s->kj_latch++; }
        break;
    case 0x08: v = s->fdd ? spcfdd_fdc_read(s->fdd, port & 1) : 0x00; break;                       /* SD-1500A: uPD765A 주 상태(0)·데이터(1) */
    case 0x0C:                                                                                         /* bit0 FDC INT, bit1 선택한 드라이브(쓰기 bit0 = A, bit1 = B)에 디스크가 있음 */
        v = s->fdd ? (uint8_t)((spcfdd_fdc_irq(s->fdd) ? 0x01 : 0) |
                              ((((s->fdc_ctl & 1) && spcfdd_drive_has(s->fdd, 0)) || ((s->fdc_ctl & 2) && spcfdd_drive_has(s->fdd, 1))) ? 0x02 : 0)) : 0x00;
        break;
    default: break;
    }
    s->dbl = 0;                                                     /* 어떤 I/O 읽기든 더블 액세스 해제 */
    if (s->on_io) s->on_io(s->on_io_user, 0, port, v);
    return v;
}
static void cb_io_write(void *ctx, uint16_t port, uint8_t v)
{
    Spc15 *s = (Spc15 *)ctx;
    if (s->dbl) vram_write_dbl(s, port, v);
    else if (port >= 0x2000) vram_write(s, port, v);
    else switch (port >> 8) {
    case 0x10: s->pal[0] = v; break;
    case 0x11: s->pal[1] = v; break;
    case 0x12: s->pal[2] = v; break;
    case 0x13: s->prio = v; break;
    case 0x14: case 0x15: case 0x16: case 0x17: pcg_write(s, port, v); break;
    case 0x18: if (port & 1) s->crtc[s->crtc_idx & 31] = v; else s->crtc_idx = v & 31; break;
    case 0x1A: ppi_write(s, port & 3, v); break;
    case 0x1B: psg_data_write(s, v); break;
    case 0x0E:                                                       /* X1 한자 ROM: 0E80 주소 낮은 바이트, 0E81 높은 바이트(래치), 0E82 bit0 0→1 = 래치를 현재 주소로 */
        if (s->kanji) {
            if ((port & 0xFF) == 0x80) s->kj_latch = (uint16_t)((s->kj_latch & 0xFF00) | v);
            else if ((port & 0xFF) == 0x81) s->kj_latch = (uint16_t)((s->kj_latch & 0x00FF) | (v << 8));
            else if ((port & 0xFF) == 0x82) { if (!(s->kj_eksel & 1) && (v & 1)) s->kj_addr = s->kj_latch; s->kj_eksel = v & 1; }
        }
        break;
    case 0x08: if (s->fdd) spcfdd_fdc_write(s->fdd, port & 1, v); break;
    case 0x0C:                                                       /* SD-1500A 제어: bit0 = 드라이브 A 선택, bit1 = 드라이브 B 선택(IPL 0x0357), bit2 = 낮췄다 올림(준비 시작), bit3 상승 = TC */
        if (s->fdd && (v & 0x08) && !(s->fdc_ctl & 0x08)) spcfdd_fdc_tc(s->fdd);
        s->fdc_ctl = v; break;
    case 0x1C: s->psg_sel = v & 15; break;
    case 0x1D: s->ram_sel = 0; break;                                /* ROM 선택 */
    case 0x1E: s->ram_sel = 1; break;                                /* RAM 선택 */
    default: break;
    }
    if (s->on_io) s->on_io(s->on_io_user, 1, port, v);
}

/* ------------------------------------------------------------------ 공개 */
void spc15_init(Spc15 *s, uint8_t dip)
{
    memset(s, 0, sizeof *s);
    s->dip = dip;
    z80_init(&s->cpu);
    s->cpu.ctx = s;
    s->cpu.mem_read = cb_mem_read;
    s->cpu.mem_write = cb_mem_write;
    s->cpu.io_read = cb_io_read;
    s->cpu.io_write = cb_io_write;
    s->cpu.m1_wait = 0;
    s->cpu.int_hold = 1;                    /* 60 Hz IRQ = HOLD_LINE */
    spc15_reset(s);
}

int spc15_load_rom(Spc15 *s, int which, const uint8_t *data, size_t size)
{
    if (which == 0 && size == sizeof s->ipl) { memcpy(s->ipl, data, size); s->roms_loaded |= 1; return 1; }
    if (which == 1 && size == sizeof s->basic) { memcpy(s->basic, data, size); s->roms_loaded |= 2; return 1; }
    if (which == 2 && size == sizeof s->font) { memcpy(s->font, data, size); s->roms_loaded |= 4; return 1; }
    return 0;
}

int spc15_set_kanji(Spc15 *s, const uint8_t *data, size_t size)
{
    if (!data) { s->kanji = 0; s->kanji_n = 0; return 1; }
    if (size != 131072u) return 0;
    s->kanji = data; s->kanji_n = (uint32_t)size;
    return 1;
}

void spc15_reset(Spc15 *s)
{
    s->kj_latch = s->kj_addr = 0; s->kj_eksel = 0;
    memset(s->ram, 0, sizeof s->ram);
    memset(s->vram, 0, sizeof s->vram);
    memset(s->pcg, 0, sizeof s->pcg);
    s->ram_sel = 0;
    memset(s->crtc, 0, sizeof s->crtc); s->crtc_idx = 0;
    memset(s->pal, 0, sizeof s->pal); s->prio = 0; s->dbl = 0;
    s->ppi_a = s->ppi_c = s->ppi_ctrl = 0;
    s->psg_sel = 0;
    memset(s->psg_reg, 0, sizeof s->psg_reg);
    s->psg_reg[15] = 0x02;                  /* 리셋: IPL ROM 이 0x0000 에 보임 (포트 B bit1 = 1) */
    memset(s->kbd, 0, sizeof s->kbd);
    s->motor = 0; s->tape_in = 0; s->cass_out = 0; s->tape_mon_on = 0;
    s->rec_n = 0; s->rec_acc = 0; s->rec_acc_n = 0; s->rec_level = 0;
    s->frame_count = 0; s->frame_pos = 0;
    z80_reset(&s->cpu);
    s->cpu.int_hold = 1;
    s->cpu.int_vec = 0xFF;
    psg_reset(&s->psg, s->cpu.cycles);
    psg_set_clock(&s->psg, S15_CPU_HZ);
}

void spc15_key(Spc15 *s, int row, int bit, int down)
{
    if (row < 0 || row > 9 || bit < 0 || bit > 7) return;
    if (down) s->kbd[row] |= (uint8_t)(1u << bit); else s->kbd[row] &= (uint8_t)~(1u << bit);
}

int spc15_step(Spc15 *s)
{
    int c = z80_step(&s->cpu);
    s->frame_pos += (uint32_t)c;
    tape_advance(s, c);
    if (s->fdd) spcfdd_fdc_run(s->fdd, s->cpu.cycles);
    if (s->frame_pos >= S15_FRAME_CYCLES) {
        s->frame_pos -= S15_FRAME_CYCLES;
        s->frame_count++;
        z80_set_int(&s->cpu, 1);            /* 60 Hz IRQ (수락 시 해제) */
    }
    return c;
}

void spc15_run_frame(Spc15 *s)
{
    uint64_t target = s->frame_count + 1;
    while (s->frame_count < target) spc15_step(s);
}
