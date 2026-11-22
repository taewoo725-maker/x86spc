/* 만든이: KimTaeWoo */
/* x86spc - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/*
 * spcfront.c - 프런트엔드가 쓰는 "기계 얼굴"(MSX 구조체) 함수들.
 *   x86spc 에서는 SPC-1000 만 돌므로 (src/spcbridge.c), 예전 MSX 기계 본체(슬롯·매퍼·장치·Z80 구동)는 걷어내고
 *   (보관: removed_stage6/src/spc_old.c) 프런트엔드가 부르는 함수만 남겼다. MSX 전용 함수는 아무것도 안 하거나 실패(-1)를 돌려준다.
 *   프런트엔드의 카트리지·MSX 칩 코드를 정리할 때 이 틀과 spcfront.h 의 MSX 구조체도 함께 줄인다.
 */
#include "spcfront.h"
#include "spcbridge.h"
#include "x1bridge.h"
#include <string.h>

/* ---- 플랫폼이 정하는 값·진단 (프런트엔드·UEFI 가 읽고 씀) ---- */
uint32_t spc_snd_epoch;
int spc_midi_int_vol = 100;
uint32_t spc_midi_int_bytes;
unsigned long spc_midi_drop;
int spc_vdp_cmd_timing = 1;
int spc_fw_turbor;
int spc_mp_midi = 1;
uint32_t spc_mp_midi_n;
const void *spc_midi_job_id;
uint64_t spc_synth_wcyc, spc_synth_cyc;
int (*spc_job_post)(void (*fn)(void *), void *arg);
int (*spc_job_wait)(int h);

/* ---- 소리 채널 표 (믹서) ---- */
const SpcChInfo spc_ch_info[SPC_CH_N] = {
    [SPC_CH_PSG]  = { "PSG", "PSG", "PSG", "PSG (AY-3-8910)", 100, 1, 1, 0 },
    [SPC_CH_SCC]  = { "SCC", "SCC", "SCC", "SCC (Konami)", 100, 1, 0, 1 },
    [SPC_CH_MM]   = { "M-M", "MSX-MUSIC", "M-M", "MSX-MUSIC (YM2413)", 100, 1, 0, 2 },
    [SPC_CH_PCM]  = { "PCM", "PCM", "PCM", "PCM (Turbo R)", 100, 1, 0, 3 },
    [SPC_CH_MA]   = { "M-A", "MSX-AUDIO", "M-A", "MSX-AUDIO (Y8950)", 100, 1, 0, 4 },
    [SPC_CH_MS]   = { "M-S", "MoonSound", "MOON", "MoonSound (YMF278B)", 100, 1, 0, 5 },
    [SPC_CH_SFG]  = { "OPP", "OPP", "OPP", "YAMAHA SFG-YM2151(OPM),SFG-YM2164(OPP)", 100, 1, 0, 6 },
    [SPC_CH_MMX]  = { "MMX", "X86 MM", "MMX", "X86 Multimedia (MP3/MP4 sound)", 100, 1, 0, -1 },   /* 8.0.97: 멀티미디어 롬팩 소리 (예전엔 PCM 채널에 더했음). 활동 표시는 재생 중 여부로 (chip_act 8비트가 다 참) */
    [SPC_CH_IO]   = { "I-O", "I-O", "I-O", "I-O", 0, 1, 1, -1 },          /* 드라이브·테이프 기계 소리 (처음엔 0, 프런트엔드가 정함) */
    [SPC_CH_MIDI] = { "MIDI", "MIDI", "MIDI", "MIDI devices (all plugged in)", 100, 1, 0, -1 },   /* 단자에 꽂힌 MIDI 기계 전체의 마스터 (기계별은 MIDI 믹서) — 기본 100, 좌우 있음 */
    [SPC_CH_PSG2] = { "PSG2", "PSG2", "PSG2", "PSG2 (Joyrex)", 100, 1, 0, 7 },
    [SPC_CH_KEY]  = { "KBD", "KBD", "KBD", "KBD (Key Click)", 100, 0, 1, -1 },        /* 키 클릭 (PSG 소리줄 안). 5.2.13: 띠 이름 KBD (표준 약어, 마스터님 결정) */
};

int spc_ch_present(const SpcFront *m, int ch)
{
    switch (ch) {
    case SPC_CH_PSG: return 1;
    case SPC_CH_KEY: return 1;                                            /* SPC: 카세트 신호 소리(CAS) */
    case SPC_CH_IO: return m->spc_on && spcbridge_fdd_present(m);        /* 디스크 카드가 있으면 드라이브 소리 */
    case SPC_CH_SFG: return m->spc_on == 3 && x1b_fm_present();          /* X1 turbo 의 FM 보드(YM2151) — 믹서의 OPP 칸을 씀 */
    default: return 0;
    }
}
int spc_ch_active(const SpcFront *m, int ch)
{
    int b = (unsigned)ch < SPC_CH_N ? spc_ch_info[ch].act_bit : -1;
    return b >= 0 && (m->chip_act >> b & 1);
}

/* ---- SPC 기계 구동 (spcbridge) ---- */
void spc_reset(SpcFront *m) { if (m->spc_on) spcbridge_reset(m); }
/* 소프트 리셋: SPC-1000·1500 은 처음부터(하드 리셋과 같은 기계 리셋), X1·X1 turbo 는 CPU 만 리셋하고 IPL ROM 을 다시 보이게(RAM·화면 유지 = IPL 리셋) */
void spc_soft_reset(SpcFront *m) { if (!m->spc_on) return; if (m->spc_on == 3) x1b_ipl_reset(); else spcbridge_reset(m); }
void spc_key(SpcFront *m, int row, int bit, int pressed) { if (m->spc_on) spcbridge_key(m, row, bit, pressed); }   /* (행, 비트) = (키보드 라인, 비트) */
void spc_run_frame(SpcFront *m) { if (m->spc_on) spcbridge_run_frame(m); }
void spc_tape_insert(SpcFront *m, uint8_t *buf, uint32_t size, uint32_t cap)
{
    m->tape = buf; m->tape_size = buf ? size : 0; m->tape_cap = cap; m->tape_pos = 0;
    m->tape_dirty = 0; m->tape_motor = 0;
    if (m->spc_on) spcbridge_tape_insert(m);
}
uint8_t spc_mem_read(SpcFront *m, uint16_t a) { return m->rd[a >> 13][a & 0x1FFF]; }
void spc_mem_write(SpcFront *m, uint16_t a, uint8_t v) { if (m->wr[a >> 13]) m->wr[a >> 13][a & 0x1FFF] = v; }   /* 시험·BASIC 붙여넣기용 */

/* ---- 시계 (1980-01-01 0시부터 초) ---- */
static int leap(int y) { return (y % 4 == 0 && y % 100 != 0) || y % 400 == 0; }
static const uint8_t mdays[12] = { 31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31 };
uint32_t spc_rtc_secs(int y, int mo, int d, int h, int mi, int s)
{
    if (y < 1980) y = 1980;
    if (mo < 1) mo = 1;
    if (mo > 12) mo = 12;
    if (d < 1) d = 1;
    uint32_t days = 0;
    for (int yy = 1980; yy < y; yy++) days += leap(yy) ? 366u : 365u;
    for (int m = 1; m < mo; m++) days += mdays[m - 1] + (m == 2 && leap(y));
    days += (uint32_t)(d - 1);
    return days * 86400u + (uint32_t)h * 3600u + (uint32_t)mi * 60u + (uint32_t)s;
}
void spc_rtc_set(SpcFront *m, uint32_t secs) { m->rtc_now = secs; }
uint32_t spc_rtc_time(const SpcFront *m) { return m->rtc_now; }

/* ---- 화면·구성 질의 ---- */
int spc_is_pal(const SpcFront *m) { (void)m; return 0; }
int spc_frame_lines(const SpcFront *m) { return spc_is_pal(m) ? SPC_LINES_PAL : SPC_LINES_NTSC; }
int spc_dev(const SpcFront *m, int d) { (void)m; (void)d; return 0; }

/* ---- MSX 전용 (SPC-1000 에는 없음): 아무것도 안 하거나 실패 ---- */
