/* 만든이: KimTaeWoo */
/* 도와준이: Lee.J.H */
/* x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/*
 * spcfront.h - MSX1 기계 (설계서 §4.2, §4.3, §4.6, §5)
 */
#ifndef X86SPC_MACHINE_H
#define X86SPC_MACHINE_H

#include "z80.h"
#include "vdp.h"
#include "profile.h"
#include "psg.h"

#define SPC_LINES_NTSC   262
#define SPC_LINES_PAL    313
#define SPC_TPL          228            /* 라인당 T-state */
#define SPC_ROM_BIG      (16u << 20)  /* 4.0.129: ASCII16-X·Yamanooto 롬 상한 */
#define SPC_IO_CHAIN     6            /* 포트 하나에 걸 수 있는 장치 수 */
#define SPC_ROM_MAX      (2u << 20)   /* 3.4.4: 2 MiB (Game World 126 Games) */
enum { SPC_CH_PSG, SPC_CH_PSG2, SPC_CH_SCC, SPC_CH_MM, SPC_CH_MA, SPC_CH_PCM, SPC_CH_MS, SPC_CH_SFG, SPC_CH_MMX, SPC_CH_MIDI, SPC_CH_KEY, SPC_CH_IO, SPC_CH_N };   /* 차례 = 믹서 띠 차례 (칩 → 고정 KBD·I-O). 새 칩은 SPC_CH_MIDI 앞에 */   /* KEY = 키 클릭 (PSG 와 같은 소리줄, 음량만 따로) */   /* 3.6.7: PSG2 = Joyrex */   /* 3.4.5: MIDI = 소프트웨어 음원 */   /* 3.3.3 pan·lvl 번호 */
#define SPC_CART_SLOTS   5          /* 3.6.7: 5칸 (슬롯 하나를 넷으로 나누면 1-0~1-3 + 다른 슬롯) */
#define SPC_INT_CART     SPC_CART_SLOTS      /* 3.1.0: 기종 내장 장치를 카트리지처럼 (내장 PAC) */
#define SPC_INT_N        3                   /* 3.6.8: 기종 내장 카트리지 자리 수 (PAC·SFG·IDE·SCC·FM-PAC …) */
#define SPC_CART_ALL     (SPC_CART_SLOTS + SPC_INT_N)
#define SPC_MRAM_MAX     (4096u * 1024u)

typedef struct {
    uint8_t *data;
    uint32_t size;
} RomImage;

typedef struct SpcFront {
    Z80 cpu;                            /* SPC 본체 Z80 의 틀 (spcbridge 가 콜백을 건다) */
    VDP vdp;                            /* 화면: 팔레트 번호 프레임 버퍼 (VDP-UNIT 카드도 같은 구조) */
    MachineProfile prof;                /* 기종 이름·제조사 (machine.c) */
    uint8_t spc_on;                     /* 1 = SPC 기계 (src/spcbridge.c 가 구동) */

    const uint8_t *rd[8];               /* 프런트엔드가 메모리를 읽어 보는 8 KiB 블록 표 (BASIC 붙여넣기·시험) */
    uint8_t *wr[8];

    /* 카세트 테이프 (.cas/.tap/.wav → 비트열) */
    uint8_t *tape;                      /* 버퍼 (프런트엔드가 줌, NULL = 테이프 없음) */
    uint32_t tape_size, tape_cap, tape_pos;
    int tape_dirty, tape_motor;

    uint8_t kbd[16];                    /* 키 매트릭스(SPC 키보드 라인), 눌림 = 0 */
    uint32_t kbd_row_reads[11];         /* 키보드 라인을 Z80 이 읽은 횟수 (입력 층이 키를 한 번은 읽힐 때까지 유지) */
    uint8_t joy[2];                     /* 조이스틱 포트 1·2 (비트 0 위 1 아래 2 왼쪽 3 오른쪽 4 버튼A 5 버튼B) — 조이스틱은 나중에 */

    /* 소리: PSG 가 만든 이번 프레임 소리 + 믹서 */
    PSG psg;
    int stereo;
    int8_t pan[SPC_CH_N];
    int ch_vol[SPC_CH_N];               /* 소리 채널마다 음량 0~100 */
    int16_t out_l[PSG_FRAME_MAX], out_r[PSG_FRAME_MAX];
    uint16_t lvl[SPC_CH_N];             /* 이번 프레임 음원별 최대 진폭 (믹서 계기) */
    uint8_t chip_act;                   /* 이번 프레임 소리를 내는 음원 비트 */

    uint32_t rtc_now;                   /* PC 시계 (1980-01-01 0시부터 초) */
    uint64_t frame;                     /* 프레임 번호 */
} SpcFront;

#define SPC_ERR_ROM_MISSING  (-1)
#define SPC_ERR_ROM_SIZE     (-2)
#define SPC_ERR_PROFILE      (-3)

/* 프로필과 ROM 이미지(영역 번호별, RAM 영역은 비워 둠)로 기계를 구성. 성공 0 */

/* 카트리지 슬롯 n(0부터)에 꽂기/빼기 (다음 리셋부터 BIOS가 인식). 성공 0 */
/* 일반 ROM 카트리지의 시작 블록을 정한다 (0 = 0x0000, 2 = 0x4000, 4 = 0x8000; 롬 DB의 <start>) */
/* 카트리지 슬롯 확장(0 없음, 1 슬롯 1, 2 슬롯 2). 성공 0, 나눌 수 없는 슬롯이면 -1. 다음 리셋부터 */
/* 카트리지 슬롯 n에 메모리 매퍼 RAM(kb KiB). 기종에 매퍼가 이미 있으면 -1 */
/* 카트리지 슬롯 n에 디스크 인터페이스(디스크 ROM + FDC, kind 64/65)를 꽂는다. 성공 0 */
/* 카세트 테이프 넣기 (buf 크기 cap, 지금 내용 size). 빼기는 buf = NULL */
void spc_tape_insert(SpcFront *m, uint8_t *buf, uint32_t size, uint32_t cap);
void spc_reset(SpcFront *m);                 /* 하드 리셋: RAM 지움 */
void spc_soft_reset(SpcFront *m);            /* 소프트 리셋: RAM 유지 */
void spc_run_frame(SpcFront *m);
/* 상태 저장 (2.10): YM2413 레지스터 읽기, 덮어쓴 상태의 슬롯 표·YM2413 되살리기 */
/* PC 시계를 RTC에 (1980-01-01 0시부터 초). 2.14 */
void spc_rtc_set(SpcFront *m, uint32_t secs);
/* MSX-AUDIO 켜기·끄기 (2.14) */
/* 소리 채널 표 (본체가 가진 음원). 프런트엔드 믹서는 이 표로 이름·기본 음량·좌우 가능을 그림 */
typedef struct {
    const char *key;                    /* 설정 파일 이름 (예전 믹서 ini 키 그대로) */
    const char *name, *short_name;      /* 띠 이름 (긴 → 짧은) */
    const char *full;                   /* 전체 이름 (설명 줄·속성 ▶ 사운드) */
    uint8_t def_vol, pan_ok, fixed;     /* 기본 음량, 좌우 조절 가능, 늘 보이는 채널 */
    int8_t act_bit;                     /* chip_act 비트 (-1 = 없음) */
} SpcChInfo;
extern const SpcChInfo spc_ch_info[SPC_CH_N];
int spc_ch_present(const SpcFront *m, int ch);               /* 그 칩이 이 기계에 있음 (꽂힘·켜짐) */
int spc_ch_active(const SpcFront *m, int ch);                /* 이번 프레임 칩 레지스터가 소리를 내는 상태 (음량과 무관) */
extern uint32_t spc_snd_epoch;                      /* 리셋·전원·카트리지 빼기 횟수 (믹서가 "쓰인 채널"을 지우는 때) */
/* MSX 쪽 MIDI OUT 단자 (바이트의 출처) — 예전 mididev.h 에서 옮김 */
enum { MDP_MSXMIDI = 0, MDP_SFG = 1, MDP_MM = 2, MDP_N = 3, MDP_ANY = 255 };
#define MIDI_T_SFG 0x80000000u                      /* 본체 midi_t 비트 31 = SFG 가 보낸 바이트 */
#define MIDI_T_MM  0x40000000u                      /* 비트 30 = Music Module 이 보낸 바이트 */
#define MIDI_T_SRC (MIDI_T_SFG | MIDI_T_MM)
extern int spc_midi_int_vol;                 /* 3.7.0: 믹서 내장 MIDI 음량 0~100 (Note On 세기) */
extern uint32_t spc_midi_int_bytes;           /* 3.7.0: 내장 MIDI로 보낸 바이트 수 */
extern unsigned long spc_midi_drop;               /* 5.2.158 진단: 가득 차서 버린 MIDI 바이트 */
extern int spc_fw_turbor;                           /* 3.4.0: 1 = turbo R 펌웨어 롬(종류 27·68)을 붙임 (기종을 불러올 때 봄) */     /* 3.3.4: ADPCM 샘플 RAM (없으면 NULL) */
uint32_t spc_rtc_secs(int year, int mon, int day, int hour, int min, int sec);
uint32_t spc_rtc_time(const SpcFront *m);                    /* 8.0.43: MSX가 지금 보는 시각(1980-01-01부터 초). MSX에서 바꾼 만큼 포함 */
/* PAL(50 Hz)이면 1 (2.14): TMS9929A 기종, 또는 V99x8 R#9 NT 비트. force: 0 자동, 1 60 Hz, 2 50 Hz */
int spc_is_pal(const SpcFront *m);
/* 기종(config.ini)이 정한 내장 장치가 이 기계에 있나 — 실행 중 코드(본체·프런트엔드)는 m->prof.* 를 직접 보지 않고 이것만 묻는다 (MDEV_*).
 * 기종 깃발을 읽는 곳은 spcfront.c 의 dev_on() 한 곳. 새 내장 장치 = 여기 번호 하나 + dev_on 에 한 줄. (슬롯 배치 subslotted·ext_slot·region 은 기종 데이터라 그대로) */
enum { MDEV_S1990, MDEV_TRTIMER, MDEV_F4, MDEV_F4_INV, MDEV_TRPAUSE, MDEV_PCM, MDEV_MIDI, MDEV_MIDI_HW, MDEV_MATSU, MDEV_OPLL, MDEV_PAL_VDP, MDEV_Y8950, MDEV_MOON, MDEV_CMOS_BAT, MDEV_N };
int spc_dev(const SpcFront *m, int d);
/* MSX-MIDI 있음을 프런트엔드가 정함 (기종 GT 의 "내장 MIDI" 설정·외장 MSX-MIDI 카트). I/O 사슬은 부른 쪽이 spc_io_rebuild */
int spc_frame_lines(const SpcFront *m);
void spc_key(SpcFront *m, int row, int bit, int pressed);
extern int spc_vdp_cmd_timing;                 /* 3.2.15: 1 = VDP 명령 시간 흉내 (기본), 0 = 바로 끝 */

/* 0x0000-0xFFFF 읽기 (디버그용, 부작용 없음) */
static inline uint8_t spc_peek(const SpcFront *m, uint16_t a) { return m->rd[a >> 13][a & 0x1FFF]; }

uint8_t spc_mem_read(SpcFront *m, uint16_t a);                /* 3.7.1: CPU가 보는 메모리 */
void spc_mem_write(SpcFront *m, uint16_t a, uint8_t v);

#endif
