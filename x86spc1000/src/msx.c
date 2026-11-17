/* 만든이: KimTaeWoo */
/* x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/*
 * msx.c - 프런트엔드가 쓰는 "기계 얼굴"(MSX 구조체) 함수들.
 *   x86spc1000 에서는 SPC-1000 만 돌므로 (src/spcbridge.c), 예전 MSX 기계 본체(슬롯·매퍼·장치·Z80 구동)는 걷어내고
 *   (보관: removed_stage6/src/msx_old.c) 프런트엔드가 부르는 함수만 남겼다. MSX 전용 함수는 아무것도 안 하거나 실패(-1)를 돌려준다.
 *   프런트엔드의 카트리지·MSX 칩 코드를 정리할 때 이 틀과 msx.h 의 MSX 구조체도 함께 줄인다.
 */
#include "msx.h"
#include "spcbridge.h"
#include <string.h>

/* ---- 플랫폼이 정하는 값·진단 (프런트엔드·UEFI 가 읽고 씀) ---- */
uint32_t msx_snd_epoch;
int msx_midi_int_vol = 100;
uint32_t msx_midi_int_bytes;
unsigned long msx_midi_drop;
int msx_vdp_cmd_timing = 1;
int msx_fw_turbor;
int msx_mp_midi = 1;
uint32_t msx_mp_midi_n;
const void *msx_midi_job_id;
uint64_t msx_synth_wcyc, msx_synth_cyc;
int (*msx_job_post)(void (*fn)(void *), void *arg);
int (*msx_job_wait)(int h);

/* ---- 소리 채널 표 (믹서) ---- */
const MsxChInfo msx_ch_info[MSX_CH_N] = {
    [MSX_CH_PSG]  = { "PSG", "PSG", "PSG", "PSG (AY-3-8910)", 100, 1, 1, 0 },
    [MSX_CH_SCC]  = { "SCC", "SCC", "SCC", "SCC (Konami)", 100, 1, 0, 1 },
    [MSX_CH_MM]   = { "M-M", "MSX-MUSIC", "M-M", "MSX-MUSIC (YM2413)", 100, 1, 0, 2 },
    [MSX_CH_PCM]  = { "PCM", "PCM", "PCM", "PCM (Turbo R)", 100, 1, 0, 3 },
    [MSX_CH_MA]   = { "M-A", "MSX-AUDIO", "M-A", "MSX-AUDIO (Y8950)", 100, 1, 0, 4 },
    [MSX_CH_MS]   = { "M-S", "MoonSound", "MOON", "MoonSound (YMF278B)", 100, 1, 0, 5 },
    [MSX_CH_SFG]  = { "OPP", "OPP", "OPP", "YAMAHA SFG-YM2151(OPM),SFG-YM2164(OPP)", 100, 1, 0, 6 },
    [MSX_CH_MMX]  = { "MMX", "X86 MM", "MMX", "X86 Multimedia (MP3/MP4 sound)", 100, 1, 0, -1 },   /* 8.0.97: 멀티미디어 롬팩 소리 (예전엔 PCM 채널에 더했음). 활동 표시는 재생 중 여부로 (chip_act 8비트가 다 참) */
    [MSX_CH_IO]   = { "I-O", "I-O", "I-O", "I-O", 0, 1, 1, -1 },          /* 드라이브·테이프 기계 소리 (처음엔 0, 프런트엔드가 정함) */
    [MSX_CH_MIDI] = { "MIDI", "MIDI", "MIDI", "MIDI devices (all plugged in)", 100, 1, 0, -1 },   /* 단자에 꽂힌 MIDI 기계 전체의 마스터 (기계별은 MIDI 믹서) — 기본 100, 좌우 있음 */
    [MSX_CH_PSG2] = { "PSG2", "PSG2", "PSG2", "PSG2 (Joyrex)", 100, 1, 0, 7 },
    [MSX_CH_KEY]  = { "KBD", "KBD", "KBD", "KBD (Key Click)", 100, 0, 1, -1 },        /* 키 클릭 (PSG 소리줄 안). 5.2.13: 띠 이름 KBD (표준 약어, 마스터님 결정) */
};

int msx_ch_present(const MSX *m, int ch)
{
    switch (ch) {
    case MSX_CH_PSG: return 1;
    case MSX_CH_KEY: return 1;                                            /* SPC: 카세트 신호 소리(CAS) */
    case MSX_CH_IO: return m->spc_on && spcbridge_fdd_present(m);        /* 디스크 카드가 있으면 드라이브 소리 */
    default: return 0;
    }
}
int msx_ch_active(const MSX *m, int ch)
{
    int b = (unsigned)ch < MSX_CH_N ? msx_ch_info[ch].act_bit : -1;
    return b >= 0 && (m->chip_act >> b & 1);
}

/* ---- SPC 기계 구동 (spcbridge) ---- */
void msx_reset(MSX *m) { if (m->spc_on) spcbridge_reset(m); }
void msx_soft_reset(MSX *m) { if (m->spc_on) spcbridge_reset(m); }       /* SPC: 소프트 리셋도 처음부터 */
void msx_key(MSX *m, int row, int bit, int pressed) { if (m->spc_on) spcbridge_key(m, row, bit, pressed); }   /* (행, 비트) = (키보드 라인, 비트) */
void msx_run_frame(MSX *m) { if (m->spc_on) spcbridge_run_frame(m); }
void msx_tape_insert(MSX *m, uint8_t *buf, uint32_t size, uint32_t cap)
{
    m->tape = buf; m->tape_size = buf ? size : 0; m->tape_cap = cap; m->tape_pos = 0;
    m->tape_dirty = 0; m->tape_motor = 0;
    if (m->spc_on) spcbridge_tape_insert(m);
}
uint8_t msx_mem_read(MSX *m, uint16_t a) { return m->rd[a >> 13][a & 0x1FFF]; }
void msx_mem_write(MSX *m, uint16_t a, uint8_t v) { if (m->wr[a >> 13]) m->wr[a >> 13][a & 0x1FFF] = v; }   /* 시험·BASIC 붙여넣기용 */

/* ---- 시계 (1980-01-01 0시부터 초) ---- */
static int leap(int y) { return (y % 4 == 0 && y % 100 != 0) || y % 400 == 0; }
static const uint8_t mdays[12] = { 31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31 };
uint32_t msx_rtc_secs(int y, int mo, int d, int h, int mi, int s)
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
void msx_rtc_set(MSX *m, uint32_t secs) { m->rtc_now = secs; }
uint32_t msx_rtc_time(const MSX *m) { return m->rtc_now; }

/* ---- 화면·구성 질의 ---- */
int msx_is_pal(const MSX *m) { (void)m; return 0; }
int msx_frame_lines(const MSX *m) { return msx_is_pal(m) ? MSX_LINES_PAL : MSX_LINES_NTSC; }
int msx_dev(const MSX *m, int d) { (void)m; (void)d; return 0; }

/* ---- MSX 전용 (SPC-1000 에는 없음): 아무것도 안 하거나 실패 ---- */
