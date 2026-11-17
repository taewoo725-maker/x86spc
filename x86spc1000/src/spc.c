/* 만든이: KimTaeWoo */
/* 도와준이: Lee.J.H */
/* x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/* spc.c - 삼성 SPC 시리즈 머신 (SPC-1000 프로필). 설계는 docs/02_설계서 §5.4·§5.9·§14~§17 */
#include "spc.h"

#include "spcfdd.h"
#include <string.h>

/* ------------------------------------------------------------------ SPC-1000 장치 핸들러 */
static uint8_t io_vram_rd(Spc *s, uint16_t p) { return s->vram[p & 0x1FFF]; }
static void io_vram_wr(Spc *s, uint16_t p, uint8_t v) { s->vram[p & 0x1FFF] = v; }

static uint8_t io_gmode_rd(Spc *s, uint16_t p) { (void)p; return s->gmode; }
static void io_gmode_wr(Spc *s, uint16_t p, uint8_t v) { (void)p; s->gmode = v; }

/* 0x4000 = AY 주소, 0x4001 = AY 데이터. R14(포트 A) 읽기: bit7 카세트 입력, bit6 모터 정지(1)/동작(0), bit0-5 조이스틱(미사용 = 1) */
static uint8_t io_psg_rd(Spc *s, uint16_t p)
{
    if (!(p & 1)) return 0xFF;
    if (s->psg_sel == 14) {
        uint8_t v = 0x3F;
        if (s->tape_in) v |= 0x80;
        if (!s->motor) v |= 0x40;
        v &= (uint8_t)~(s->joy & 0x3F);     /* 조이스틱 눌림 = 0 (MAME spc1000 porta_r 와 같은 비트 배치) */
        return v;
    }
    return s->psg_reg[s->psg_sel & 15];
}
static void io_psg_wr(Spc *s, uint16_t p, uint8_t v)
{
    if (p & 1) {
        s->psg_reg[s->psg_sel & 15] = v;
        if ((s->psg_sel & 15) < 14) {       /* 14·15 = 입출력 포트 (카세트·조이스틱·프린터), 소리 아님 */
            psg_sync(&s->psg, s->cpu.cycles);
            psg_write(&s->psg, s->psg_sel, v);
        }
    } else {
        s->psg_sel = v & 15;
    }
}

/* 0x6000: bit0 카세트 출력 레벨, bit1 모터(하강 에지 = 토글, docs §16.4), bit2 프린터 스트로브 */
static void rec_edge(Spc *s, int level);
/* 카세트 신호를 소리로 (모터가 돌 때만. 재생·녹음 모두): PSG 의 1비트 소리(click)로 내보냄. 크기는 믹서의 KEY 채널 */
static void tape_mon(Spc *s, int level)
{
    psg_sync(&s->psg, s->cpu.cycles);
    psg_set_click(&s->psg, level);
}
static void io_cass_wr(Spc *s, uint16_t p, uint8_t v)
{
    (void)p;
    if ((s->cass_out & 0x02) && !(v & 0x02)) { s->motor = !s->motor; if (!s->motor) { tape_mon(s, 0); s->tape_mon_on = 0; } }
    if ((v ^ s->cass_out) & 0x01) rec_edge(s, v & 1);
    s->cass_out = v;
}

/* 0x8000 + 라인(0~9): 키보드, 눌림 = 0 */
static uint8_t io_kbd_rd(Spc *s, uint16_t p)
{
    int l = p & 0x0F;
    s->kbd_reads[l]++;
    return l <= 9 ? s->kbd[l] : 0xFF;
}

/* 0xA000: IPL 토글 (읽기·쓰기 모두) */
static uint8_t io_ipl_rd(Spc *s, uint16_t p) { (void)p; s->ipl = !s->ipl; return 0xFF; }
static void io_ipl_wr(Spc *s, uint16_t p, uint8_t v) { (void)p; (void)v; s->ipl = !s->ipl; }

/* 0xC000: 확장 슬롯 (FDD 카드). 오프셋 = 포트 하위 2비트 */
static uint8_t io_ext_rd(Spc *s, uint16_t p)
{
    if ((p & 0x800) && s->vdp_rd) return s->vdp_rd(s->vdp_user, p & 1);          /* VDP-UNIT: 홀수 = 레지스터(상태), 짝수 = VRAM */
    return s->fdd ? spcfdd_host_read(s->fdd, p & 3) : 0xFF;
}
static void io_ext_wr(Spc *s, uint16_t p, uint8_t v)
{
    if ((p & 0x800) && s->vdp_wr) { s->vdp_wr(s->vdp_user, p & 1, v); return; }
    if (s->fdd) spcfdd_host_write(s->fdd, p & 3, v);
}

/* SPC-1000 포트 표 (상위 3비트로 디코딩) */
static const SpcIoEntry kIo1000[] = {
    { 0xE000, 0x0000, io_vram_rd,  io_vram_wr,  "VRAM"  },
    { 0xE000, 0x2000, io_gmode_rd, io_gmode_wr, "GMODE" },
    { 0xE000, 0x4000, io_psg_rd,   io_psg_wr,   "PSG"   },
    { 0xE000, 0x6000, 0,           io_cass_wr,  "CASS"  },
    { 0xE000, 0x8000, io_kbd_rd,   0,           "KBD"   },
    { 0xE000, 0xA000, io_ipl_rd,   io_ipl_wr,   "IPL"   },
    { 0xE000, 0xC000, io_ext_rd,   io_ext_wr,   "EXT"   },   /* 확장 슬롯 (FDD 카드) */
};

static const SpcProfile kProfiles[SPC_MODEL_COUNT] = {
    {   /* SPC_MODEL_1000 */
        "SPC-1000", 4000000, 66817, 262, 216, 32768,
        kIo1000, (int)(sizeof kIo1000 / sizeof kIo1000[0]),
    },
};

const SpcProfile *spcm_profile(SpcModel m) { return (m >= 0 && m < SPC_MODEL_COUNT) ? &kProfiles[m] : &kProfiles[0]; }

/* ------------------------------------------------------------------ 카세트 (docs/02_설계서 §16.1)
 * 쓰기 루틴(ROM 0x03CB/0x03ED)의 T-state 계산: 0 = 높음 903 + 낮음 945, 1 = 높음 1743 + 낮음 1785.
 * 재생은 비트마다 "낮음 -> 높음" 순서 (MAME 변환기와 같음): 읽기 루틴은 상승 에지 뒤 ~1,330 T 에 샘플하므로
 * 높음 폭이 903 이면 0, 1743 이면 1 로 읽힌다. */
#define TAPE_LOW0 945
#define TAPE_HIGH0 903
#define TAPE_LOW1 1785
#define TAPE_HIGH1 1743
#define TAPE_REC_THRESHOLD 1320

int spcm_tape_detect(const uint8_t *d, uint32_t n)
{
    if (n >= SPC_CAS_HEADER && !memcmp(d, "SPC-1000", 8)) return SPC_TAPE_CAS;
    uint32_t k = n < 64 ? n : 64;
    if (!k) return SPC_TAPE_CAS;
    for (uint32_t i = 0; i < k; i++) if (d[i] != '0' && d[i] != '1') return SPC_TAPE_CAS;
    return SPC_TAPE_TAP;        /* 앞 64바이트가 모두 '0'/'1' 이면 .tap */
}

static uint64_t tape_total_bits(const Spc *s)
{
    if (!s->tape) return 0;
    if (s->tape_fmt == SPC_TAPE_TAP) return s->tape_len;
    return s->tape_len > SPC_CAS_HEADER ? (uint64_t)(s->tape_len - SPC_CAS_HEADER) * 8u : 0;
}
static int tape_bit_at(const Spc *s, uint64_t i)
{
    if (s->tape_fmt == SPC_TAPE_TAP) return s->tape[i] & 1;
    uint32_t b = SPC_CAS_HEADER + (uint32_t)(i >> 3);
    return (s->tape[b] >> (7 - (int)(i & 7))) & 1;
}
static void tape_start_bit(Spc *s)
{
    s->tape_cur = tape_bit_at(s, s->tape_bit);
    s->tape_phase = 0;
    s->tape_left = s->tape_cur ? TAPE_LOW1 : TAPE_LOW0;
}

void spcm_tape_insert(Spc *s, const uint8_t *data, uint32_t len)
{
    s->tape = data;
    s->tape_len = len;
    s->tape_fmt = data ? spcm_tape_detect(data, len) : SPC_TAPE_CAS;
    s->tape_bit = 0;
    s->tape_phase = 0;
    s->tape_left = 0;
    s->tape_in = 0;
    if (tape_total_bits(s)) tape_start_bit(s);
}

uint32_t spcm_tape_pos_bytes(const Spc *s)
{
    return s->tape_fmt == SPC_TAPE_TAP ? (uint32_t)s->tape_bit : (uint32_t)(SPC_CAS_HEADER + (s->tape_bit >> 3));
}
void spcm_tape_set_pos_bytes(Spc *s, uint32_t pos)
{
    uint64_t b;
    if (s->tape_fmt == SPC_TAPE_TAP) b = pos;
    else b = pos > SPC_CAS_HEADER ? (uint64_t)(pos - SPC_CAS_HEADER) * 8u : 0;
    uint64_t total = tape_total_bits(s);
    s->tape_bit = b < total ? b : total;
    if (s->tape_bit < total) tape_start_bit(s); else { s->tape_phase = 0; s->tape_left = 0; s->tape_in = 0; }
}

static void tape_advance(Spc *s, int cycles)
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

/* 녹음: 모터가 켜진 동안 0x6000 bit0 의 낮음->높음->낮음에서 높음 폭을 재어 비트로 */
static void rec_flush_partial(Spc *s)
{
    if (s->rec_acc_n && s->rec_n < (int)sizeof s->rec_buf)
        s->rec_buf[s->rec_n++] = (uint8_t)(s->rec_acc << (8 - s->rec_acc_n));
    s->rec_acc = 0;
    s->rec_acc_n = 0;
}
static void rec_edge(Spc *s, int level)
{
    if (!s->motor) { s->rec_level = level; return; }
    tape_mon(s, level);
    if (level && !s->rec_level) {
        s->rec_rise = s->cpu.cycles;
    } else if (!level && s->rec_level) {
        uint64_t hi = s->cpu.cycles - s->rec_rise;
        int bit = hi > TAPE_REC_THRESHOLD;
        s->rec_acc = (uint8_t)((s->rec_acc << 1) | bit);
        s->rec_bits++;
        if (++s->rec_acc_n == 8) {
            if (s->rec_n < (int)sizeof s->rec_buf) s->rec_buf[s->rec_n++] = s->rec_acc;
            s->rec_acc = 0;
            s->rec_acc_n = 0;
        }
    }
    s->rec_level = level;
}

int spcm_tape_take_rec(Spc *s, uint8_t *out, int cap)
{
    if (!s->motor) rec_flush_partial(s);
    int n = s->rec_n < cap ? s->rec_n : cap;
    memcpy(out, s->rec_buf, (size_t)n);
    if (n < s->rec_n) memmove(s->rec_buf, s->rec_buf + n, (size_t)(s->rec_n - n));
    s->rec_n -= n;
    return n;
}

/* ------------------------------------------------------------------ CPU 콜백 */
static uint8_t cb_mem_read(void *ctx, uint16_t a)
{
    Spc *s = (Spc *)ctx;
    return s->ipl ? s->rom[a & 0x7FFF] : s->ram[a];       /* ROM 32 KB 는 상·하위에 미러 (§14.1) */
}
static void cb_mem_write(void *ctx, uint16_t a, uint8_t v) { ((Spc *)ctx)->ram[a] = v; }   /* 쓰기는 항상 RAM */

static uint8_t cb_io_read(void *ctx, uint16_t port)
{
    Spc *s = (Spc *)ctx;
    uint8_t v = 0xFF;
    for (int i = 0; i < s->prof->n_io; i++) {
        const SpcIoEntry *e = &s->prof->io[i];
        if ((port & e->mask) == e->value) { if (e->rd) v = e->rd(s, port); break; }
    }
    if (s->on_io) s->on_io(s->on_io_user, 0, port, v);
    return v;
}
static void cb_io_write(void *ctx, uint16_t port, uint8_t v)
{
    Spc *s = (Spc *)ctx;
    for (int i = 0; i < s->prof->n_io; i++) {
        const SpcIoEntry *e = &s->prof->io[i];
        if ((port & e->mask) == e->value) { if (e->wr) e->wr(s, port, v); break; }
    }
    if (s->on_io) s->on_io(s->on_io_user, 1, port, v);
}

/* ------------------------------------------------------------------ 공개 */
void spcm_init(Spc *s, SpcModel m)
{
    memset(s, 0, sizeof *s);
    s->prof = spcm_profile(m);
    z80_init(&s->cpu);
    s->cpu.ctx = s;
    s->cpu.mem_read = cb_mem_read;
    s->cpu.mem_write = cb_mem_write;
    s->cpu.io_read = cb_io_read;
    s->cpu.io_write = cb_io_write;
    s->cpu.m1_wait = 0;             /* SPC-1000 은 M1 대기 없음(가정, 트레이스로 확인) */
    s->cpu.int_hold = 1;            /* FSYNC = HOLD_LINE */
    spcm_reset(s);
}

int spcm_load_rom(Spc *s, const uint8_t *data, size_t size)
{
    if (size != s->prof->rom_size) return 0;
    memcpy(s->rom, data, size);
    s->rom_loaded = 1;
    return 1;
}

void spcm_reset(Spc *s)
{
    memset(s->ram, 0, sizeof s->ram);
    memset(s->vram, 0, sizeof s->vram);
    s->ipl = 1;
    s->gmode = 0;
    s->psg_sel = 0;
    memset(s->psg_reg, 0, sizeof s->psg_reg);
    memset(s->kbd, 0xFF, sizeof s->kbd);
    s->cass_out = 0; s->tape_mon_on = 0; psg_set_click(&s->psg, 0);
    s->motor = 0;
    s->tape_in = 0;
    s->rec_n = 0; s->rec_acc = 0; s->rec_acc_n = 0; s->rec_level = 0;
    s->frame_count = 0;
    s->line = 0;
    s->line_budget = 0;
    z80_reset(&s->cpu);
    s->cpu.int_hold = 1;
    s->cpu.int_vec = 0xFF;
    psg_reset(&s->psg, s->cpu.cycles);
    psg_set_clock(&s->psg, s->prof->cpu_hz);
    if (s->fdd) { spcfdd_reset(s->fdd); s->fdd->cpu.cycles = s->cpu.cycles; }   /* 카드도 같이 리셋 */
}

void spcm_attach_fdd(Spc *s, struct SpcFdd *f)
{
    s->fdd = f;
    if (f) f->cpu.cycles = s->cpu.cycles;
}

void spcm_key(Spc *s, int line, int bit, int down)
{
    if (line < 0 || line > 9 || bit < 0 || bit > 7) return;
    if (down) s->kbd[line] &= (uint8_t)~(1u << bit); else s->kbd[line] |= (uint8_t)(1u << bit);
}

static void advance_devices(Spc *s, int cycles)
{
    const SpcProfile *p = s->prof;
    s->line_budget += cycles;
    for (;;) {
        int need = (int)((uint64_t)p->cycles_per_frame * (uint64_t)(s->line + 1) / (uint64_t)p->lines -
                         (uint64_t)p->cycles_per_frame * (uint64_t)s->line / (uint64_t)p->lines);
        if (s->line_budget < need) break;
        s->line_budget -= need;
        int done = s->line;
        s->line++;
        if (s->vdp_tick) s->vdp_tick(s->vdp_user, 1, done);      /* VDP 카드: 끝난 줄 그리기 */
        if (s->line == p->fsync_line) z80_set_int(&s->cpu, 1);   /* FSYNC → IRQ (수락 시 해제) */
        if (s->line >= p->lines) { s->line = 0; s->frame_count++; if (s->vdp_tick) s->vdp_tick(s->vdp_user, 0, 0); }
    }
}

int spcm_step(Spc *s)
{
    int c = z80_step(&s->cpu);
    advance_devices(s, c);
    tape_advance(s, c);
    if (s->fdd) spcfdd_run(s->fdd, s->cpu.cycles);          /* FDD 카드의 서브 Z80 도 같은 시간만큼 */
    return c;
}

void spcm_run_frame(Spc *s)
{
    uint64_t target = s->frame_count + 1;
    while (s->frame_count < target) spcm_step(s);
}
