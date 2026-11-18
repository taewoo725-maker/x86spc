/* 만든이: KimTaeWoo */
/* x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/*
 * spc1500.h - 삼성 SPC-1500 머신 (docs/08_SPC1500분석.md)
 *
 * SPC-1000 과 거의 다른 기계라 별도 코어로 둔다 (src/spc.c 는 건드리지 않음).
 *   Z80A 4 MHz, RAM 64 KB, ROM = IPL 32 KB + 한글 BASIC 32 KB + 글꼴 4 x 8 KB, 60 Hz IRQ.
 *   I/O 는 포트 **상위 바이트**로 해독: 0x10xx 팔레트, 0x13xx 우선순위, 0x14~0x17xx PCG, 0x18xx MC6845,
 *   0x19xx 키보드, 0x1Axx 8255, 0x1Bxx/0x1Cxx AY-3-8910, 0x1Dxx ROM 선택, 0x1Exx RAM 선택, 0x2000~ 비디오/그래픽 RAM.
 * 근거는 MAME spc1500.cpp (BSD-3). 이 파일의 내용은 ROM 부팅 트레이스로 확인해 가며 고친다.
 */
#ifndef SPC1500_MACHINE_H
#define SPC1500_MACHINE_H

#include <stddef.h>
#include <stdint.h>

#include "psg.h"
#include "z80.h"

#define S15_CPU_HZ 4000000u
#define S15_FRAME_CYCLES 66667u            /* 4 MHz / 60 Hz */
#define S15_VBLANK_CYCLES 10000u           /* 프레임 끝 2.5 ms 가 수직 귀선 (MAME vblank 2500 µs) */

/* DIP 스위치(프로필로 정함) */
#define S15_DIP_COL80 0x01                 /* 1 = 80열 (8255 포트 B bit4) */
#define S15_DIP_KOREAN 0x02                /* 1 = 한국어 (PSG 포트 A bit4) */
#define S15_DIP_VRES400 0x04               /* 1 = 세로 400 (PSG 포트 A bit7) */

typedef struct Spc15 {
    Z80 cpu;

    uint8_t ram[65536];

    uint8_t vram[0xE000];                  /* I/O 주소 0x2000~0xFFFF (인덱스 = 주소 - 0x2000): 속성 0x2000, 글자 0x3000, 그래픽 청 0x4000 적 0x8000 녹 0xC000 */
    uint8_t pcg[3][0x800];                 /* PCG 3면 (256자 x 8바이트) */

    int ram_sel;                           /* 1 = 0x0000~0x7FFF 읽기가 RAM (I/O 0x1E00 쓰기), 0 = ROM (I/O 0x1D00 쓰기) */
    uint8_t dip;                           /* S15_DIP_* */

    /* MC6845 CRTC */
    uint8_t crtc_idx;
    uint8_t crtc[32];
    uint8_t pal[3];                        /* 팔레트 레지스터 3개 (0x1000, 0x1100, 0x1200) */
    uint8_t prio;                          /* 우선순위 (0x1300) */
    int dbl;                               /* 더블 액세스 모드: 쓰기가 RGB 3면에 복제됨 */

    /* i8255: 포트 A 출력 = 프린터 데이터, 포트 B 입력, 포트 C 출력 */
    uint8_t ppi_a, ppi_c, ppi_ctrl;

    /* AY-3-8910 */
    PSG psg;
    uint8_t psg_sel;
    uint8_t psg_reg[16];
    uint8_t joy;                           /* 눌림 = 1: bit0 위 1 .. (MAME 배치: bit0~3, 5~6) */

    uint8_t kbd[10];                       /* 키보드 행. 눌림 = 1 (MAME) — 부팅 트레이스로 확인할 것 */
    uint32_t kbd_reads[10];

    int motor;                             /* 카세트 모터: PSG 포트 B bit7 하강마다 토글 */
    int tape_in;                           /* 카세트 입력 레벨 (8255 포트 B bit1) */
    uint8_t cass_out;
    uint8_t fdc_ctl;                       /* SD-1500A 제어 레지스터(0x0C00)에 마지막으로 쓴 값 */
    /* 카세트 재생·녹음 진행 (SPC-1000 과 같은 신호 규격 — ROM SAVE 출력의 펄스 폭으로 확인: 0 = 높음 ~915 + 낮음 ~1000, 1 = 높음 ~1750 + 낮음 ~1830 T) */
    uint8_t tape_mon_on;
    int tape_phase, tape_left, tape_cur;
    uint64_t tape_bit;                     /* 지금 재생 중인 비트 번호 */
    uint32_t rec_bits;
    int rec_level, rec_acc_n;
    uint8_t rec_acc;
    uint64_t rec_rise;

    uint16_t kj_latch, kj_addr;            /* X1 한자 ROM 장치(선택 사항, 0E80~0E82): 주소 래치·현재 주소 */
    uint8_t kj_eksel;

    uint64_t frame_count;
    uint32_t frame_pos;                    /* 프레임 안 T-state */
    int irq_pending_frames;

    /* ---- 여기서부터는 상태 저장에 넣지 않음 (ROM·시험 훅). 상태 덩이 = 이 앞의 바이트 (S15_STATE_SIZE) ---- */
    uint8_t ipl[32768];                    /* ipl.rom */
    uint8_t basic[32768];                  /* basic.rom */
    uint8_t font[32768];                   /* ss150 영문 8K | ss151 초성 | ss152 중성 | ss153 종성 */
    int roms_loaded;                       /* 비트마다: 1 ipl, 2 basic, 4 font */
    struct SpcFdd *fdd;                    /* SD-1500A 디스크 카드의 uPD765A (0 = 없음). 상태는 브리지가 따로 저장 */
    const uint8_t *tape;                   /* 재생할 이미지 (프런트엔드 버퍼, 0 = 없음) */
    uint32_t tape_len;
    int tape_fmt;                          /* 0 = .cas(16바이트 머리 + MSB 먼저 비트열), 1 = .tap(바이트 하나 = 비트 하나 '0'/'1') */
    uint8_t rec_buf[1024];                 /* 녹음: 모인 바이트 (프런트엔드가 가져감) */
    int rec_n;
    const uint8_t *kanji;                  /* X1 한자 ROM 이미지 128 KB (프런트엔드 버퍼, 0 = 장치 없음). 형식은 spc15_set_kanji */
    uint32_t kanji_n;

    /* 시험 훅 */
    void (*on_io)(void *user, int is_write, uint16_t port, uint8_t v);
    void *on_io_user;
    void (*on_mem_write)(void *user, uint16_t addr, uint8_t v, uint16_t pc);   /* 메모리 쓰기마다 (0 = 안 부름) */
    void *on_mem_user;
} Spc15;
#define S15_STATE_SIZE offsetof(Spc15, ipl)    /* 상태 저장 덩이 크기: CPU·RAM·VRAM·장치 상태 (ROM·훅 제외) */

void spc15_init(Spc15 *s, uint8_t dip);
void spc15_reset(Spc15 *s);
/* which: 0 ipl.rom, 1 basic.rom, 2 font(32 KB = ss150~153 이어 붙인 것). 크기가 맞아야 1 */
int  spc15_load_rom(Spc15 *s, int which, const uint8_t *data, size_t size);
/* X1 한자 ROM 장치(실제 SPC-1500 에는 없는 선택 장치 — X1 게임의 일본어 글자용). 포트 0E80·0E81 = 주소 낮은·높은 바이트 래치, 0E82 bit0 의 0→1 = 래치를 현재 주소로,
 * 0E80·0E81 읽기 = 현재 주소의 왼쪽·오른쪽 바이트(0E81 을 읽으면 래치가 1 늘어남 = 다음 줄). 주소 A: 글자 칸 g = A>>4, 줄 = A&15.
 * 이미지(128 KB, 4096 칸 x 32바이트): 칸 g 의 바이트 g*32 + 0..15 = 왼쪽 8점 16줄, +16..31 = 오른쪽 8점 16줄. 칸 번호는 게임의 JIS→주소 변환(dome 0D39)대로
 * 비한자 g = 16+(hi-21h)*96+(lo-20h), 한자 g = 400h+(hi-30h)*96+(lo-20h). tools/msxkanji2x1.py 가 MSX KANJI.rom 에서 만든다. size 가 131072 가 아니면 0 */
int  spc15_set_kanji(Spc15 *s, const uint8_t *data, size_t size);
int  spc15_step(Spc15 *s);                 /* 명령 1개 + 장치 진행. 소요 T-state */
void spc15_run_frame(Spc15 *s);
void spc15_key(Spc15 *s, int row, int bit, int down);
/* 카세트: 이미지를 꽂고(처음부터) 빼기 (data = 0), 위치(파일 바이트 번호), 녹음된 바이트 가져가기 */
void spc15_tape_insert(Spc15 *s, const uint8_t *data, uint32_t len);
uint32_t spc15_tape_pos_bytes(const Spc15 *s);
void spc15_tape_set_pos_bytes(Spc15 *s, uint32_t pos);
int  spc15_tape_take_rec(Spc15 *s, uint8_t *out, int cap);

#endif
