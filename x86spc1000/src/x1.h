/* 만든이: KimTaeWoo */
/* x86spc - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/*
 * x1.h - 샤프 X1 / X1 turbo 머신 (docs/10_X1코어.md)
 *
 * X1 turbo 를 기준 구현으로 하고, 일반 X1(model = X1_MODEL_X1)은 turbo 에서 새 기능(확장 RAM·한자 ROM·DMA·SIO·FM)을 뺀 하위호환 모드다.
 * 코어는 SPC-1000/1500 코어와 같은 틀(독립 구조체 + Z80 콜백)로, 근거는 MAME x1.cpp(BSD-3)와 X1 IPL ROM 분석이다.
 *   Z80A 4 MHz, RAM 64 KB, IPL ROM 4 KB(0x0000, 1D00 쓰기로 보임·1E00 쓰기로 숨김), 60 Hz.
 *   I/O: 0x0FF8~0FFC MB8877 FDC, 0x1000~12xx 팔레트, 0x13xx 우선순위, 0x14~17xx PCG, 0x18xx MC6845, 0x1900 보조 CPU(키보드·카세트·시계),
 *        0x1A00~1A03 8255, 0x1B00/1C00 AY-3-8910, 0x1D00/1E00 IPL 뱅크, 0x1FA0~ Z80 CTC, 0x2000~ 속성·글자·그래픽 RAM.
 *   인터럽트: Z80 IM 2 데이지 체인 — 키보드(보조 CPU) > CTC 0~3. 벡터는 보조 CPU E4 명령으로 받은 값 / CTC 벡터 + 채널*2.
 * 보조 CPU(80C49)는 덤프가 없어 명령·응답 버퍼로 흉내 낸다 (MAME 와 같음).
 */
#ifndef X1_MACHINE_H
#define X1_MACHINE_H

#include <stddef.h>
#include <stdint.h>

#include "psg.h"
#include "z80.h"
#include "../third_party/nuked-opm/opm.h"

#define X1_FM_BUF 2048                         /* 한 프레임에 OPM 샘플은 약 1050개(4 MHz / 64 / 60 Hz). 넉넉히 */
#define X1_CPU_HZ 4000000u
/* YM2151 클럭 = CPU 클럭(4 MHz) 고정: CPU T-state 하나에 OPM 클럭 하나. MAME 는 MAIN_CLOCK/8 = 2 MHz 로 적었으나 CZ-8BS1 은 CPU 와 같은 4 MHz 로 알고 있어 4 MHz 로 함 (확인 못 함 — 음 높이가 한 옥타브 다르면 이것) */
#define X1_LINES 262
#define X1_FRAME_CYCLES 66667u                 /* CRTC 가 아직 안 정해졌을 때의 기본 프레임 (4 MHz / 60 Hz) */

#define X1_MODEL_X1 0
#define X1_MODEL_TURBO 1

typedef struct X1Ctc {
    uint8_t ctrl, tc;
    uint16_t cnt;
    uint32_t pre;
    uint8_t run, wait_tc, wait_trg;
} X1Ctc;

/* Z80 DMA (turbo, I/O 1F80~1F8F). 포트 A→B(또는 B→A) 한 블록을 옮김: FDC 데이터(0FFB)와 메모리 사이가 주 용도, RDY = FDC DRQ */
typedef struct X1Dma {
    uint8_t follow[8], nfollow, fpos;          /* 다음 바이트들이 무엇인지 (레지스터 번호 순서) */
    uint8_t dir_a_to_b;                        /* WR0 D2: 1 = A → B */
    uint16_t a_addr, b_addr, len;              /* 프로그램한 값 */
    uint16_t a_cur, b_cur, cnt;                /* 지금 값 (LOAD 로 올림) */
    uint8_t a_io, b_io, a_mode, b_mode;        /* 포트 종류(1 = I/O), 주소 방식(0 감소 1 증가 2 고정) */
    uint8_t enabled;
    uint8_t rd_mask, rd_pos;                   /* 읽기 마스크(0xBB 다음 바이트: D0 상태 D1·D2 바이트 카운터 D3·D4 A 주소 D5·D6 B 주소)와 다음에 줄 항목 (0.13.7) */
    uint8_t int_en, int_end, int_sav, vec;     /* 인터럽트: WR3 D5 허용, 제어 바이트 D1 블록 끝 / D5 상태가 벡터를 바꿈, 벡터 바이트 */
} X1Dma;

typedef struct X1 {
    Z80 cpu;
    uint8_t model;                             /* X1_MODEL_* */

    uint8_t ram[65536];
    uint8_t avram[0x800];                      /* 속성 (I/O 0x2000~27FF, 0x2800~ 은 같은 것) */
    uint8_t tvram[0x800];                      /* 글자 코드 (I/O 0x3000~37FF) */
    uint8_t kvram[0x800];                      /* turbo: 한자 상위 (I/O 0x3800~3FFF) */
    uint8_t gram[2][3][0x4000];                /* 그래픽 [뱅크][B,R,G] (I/O 0x4000~: B 0x4000, R 0x8000, G 0xC000) */
    uint8_t pcg[3][0x800];                     /* PCG 3면 (B,R,G) 256자 x 8줄 */

    uint8_t ram_bank;                          /* 0 = IPL ROM 이 0x0000~7FFF 에 보임, 0x10 = RAM (1D00 쓰기 → 0, 1E00 쓰기 → 0x10) */
    uint8_t cart_idx[3];                       /* ROM 카드 읽기 주소 (24 비트: I/O 0E00 = 상위, 0E01 = 가운데, 0E02 = 하위). MAME x1.cpp rom_w */
    uint8_t ex_bank;                         /* turbo 0B00: bit4 = 0 이면 0x0000~FFFF 전체가 64 KB 뱅크(bit0~3)로 바뀜 (0 = 기본 RAM). 리셋 때 0x10 */
    uint8_t kanji[0x20000];                   /* 한자 ROM 4096자 x 32바이트 (앞 16 = 왼쪽 8열 16줄, 뒤 16 = 오른쪽). kanji4+kanji2 = 앞 2048자(왼·오른쪽), kanji3+kanji1 = 뒤 2048자 */
    uint16_t kanji_latch, kanji_addr; uint8_t kanji_eksel;   /* 포트 0E80~0E83 (turbo): 주소 래치·확정 주소·선택 */
    /* turbo 하드디스크 (SASI, I/O 0FD0~0FD3). 드라이브 0~3 = ID0 LUN0·1, ID1 LUN0·1. 이미지는 프런트엔드 버퍼(256바이트 섹터, 평면) */
    uint32_t hd_secs[4]; uint8_t hd_dirty, dip;   /* hd_secs = 256바이트 섹터 수 (0 = 없음) */
    uint8_t *hd_mem[4];                        /* 메모리 이미지(헤드리스·시험용). 프런트엔드는 hd_io 콜백으로 파일에 바로 읽고 씀 */
    int (*hd_io)(void *user, int drive, uint32_t lba, uint8_t *buf256, int write); void *hd_user;   /* 섹터 한 개 읽기/쓰기, 성공 0 */
    uint8_t sasi_buf[256]; uint16_t sasi_bi;   /* 데이터 단계의 섹터 버퍼·위치 */
    uint8_t sasi_phase, sasi_id, sasi_cmd[16], sasi_cmd_n, sasi_sense, sasi_stat, sasi_lun;
    uint32_t sasi_pos, sasi_left;              /* 데이터 단계: 이미지 안 바이트 위치·남은 바이트 */
    uint8_t sasi_tmp[16]; uint8_t sasi_tmp_n, sasi_tmp_i;   /* 짧은 응답(요청 센스 4바이트)·SPECIFY 쓰기 자리 */
    uint8_t ex_io;                             /* 1 = 확장 그래픽 쓰기 모드 (8255 포트 C bit5 가 1→0 일 때 켜지고, 아무 I/O 읽기로 꺼짐) */

    uint8_t crtc_idx, crtc[32];
    uint8_t pal[3];                            /* 팔레트 B(1000) R(1100) G(1200) */
    uint8_t pri, scrn;                         /* 우선순위(1300), turbo SCRN(1FD0): bit4 그래픽 접근 뱅크, bit3 표시 뱅크, bit5 한자 고속 */
    uint8_t ppi_ctrl, io_sys, io_switch, hres320;
    uint8_t ppi_a;                             /* 포트 A 출력 래치 (프린터 데이터 — 출력 포트라 읽으면 쓴 값) */

    PSG psg;
    uint8_t psg_sel, psg_reg[16];
    uint8_t joy;                               /* 눌림 = 1: bit0 위 1 아래 2 왼쪽 3 오른쪽, bit5 단추 A, bit6 단추 B (PSG R14 은 눌림 = 0) */

    /* 보조 CPU */
    uint8_t sub_cmd, sub_val[6], sub_len, sub_ptr, sub_obf, sub_ki;
    uint8_t key_vec;                           /* E4 로 받은 키보드 인터럽트 벡터 (0 = 키 인터럽트 없음) */
    uint8_t key_mod;                           /* 눌린 보조키 (눌림 = 1): bit0 CTRL 1 SHIFT 2 KANA 3 CAPS 4 GRAPH */
    uint16_t key_code;                         /* 지금 눌린 키의 X1 코드 (0 = 없음), bit 8 = 숫자패드·기능 키 */
    uint8_t gamekey[3];                        /* E3 게임 키 (눌림 = 1) */
    uint8_t rtc[6];                            /* 일, 월<<4|요일, 년, 시, 분, 초 (BCD) */
    uint8_t cmt_cmd, cmt_test, cmt_motor;      /* E9 xx 카세트 명령 (01 정지 02 재생 03·05 빨리감기 04·06 되감기 0A 녹음) */
    uint8_t tape_in;                           /* 지금 카세트 입력 레벨 (8255 포트 B bit1) */
    uint64_t tape_pos;                         /* 재생 위치 (샘플 번호) */
    uint64_t tape_acc;                         /* 시간 누적 (T-state x 샘플 속도 % CPU 클럭) */

    X1Dma dma;

    /* Z80 CTC */
    X1Ctc ctc[8];                              /* 0~3 본체 CTC (1FA0~), 4~7 FM 보드(CZ-8BS1) CTC (0704~0707, turbo) */
    uint8_t ctc_vec, ctcy_vec;                 /* 본체·FM 보드 CTC 의 인터럽트 벡터 */
    uint16_t irq_pend;                        /* 대기 중 인터럽트 원: bit0 키보드, bit1~4 CTC 0~3, bit5 DMA (turbo) */
    int irq_cur;                               /* 지금 /INT 를 올린 원 번호 (-1 = 없음) */

    /* MB8877 */
    uint8_t fdc_trk, fdc_sec, fdc_cmd, fdc_data, fdc_stat, fdc_drv, fdc_side, fdc_motor;
    uint8_t fdc_cyl[4];                        /* 드라이브마다 헤드 위치 */
    uint8_t fdc_buf[8192];
    int fdc_n, fdc_i, fdc_mode;                /* mode: 0 없음 1 섹터 읽기 2 섹터 쓰기 3 주소 읽기 4 트랙 읽기 */
    int fdc_multi;
    uint32_t fdc_wr_off;                       /* 쓰기 중인 섹터 데이터 위치 */
    uint8_t fdc_t1, fdc_idx;
    int8_t fdc_dir;                            /* 마지막 스텝 방향 (+1 안쪽) */
    uint8_t *disk[4];                          /* D88 이미지 (프런트엔드 버퍼, 0 = 없음) */
    uint32_t disk_len[4];
    uint8_t disk_wp[4], disk_dirty[4];
    uint64_t fdc_ready;                        /* 이 시각(T-state) 전에는 DRQ 없음 */
    uint64_t fdc_busy_until;                   /* 타입 I 명령(복원·시크·스텝)이 끝나는 시각: 그 전에는 BUSY */
    uint64_t fdc_slot;                         /* 지금 바이트의 DRQ 가 선 시각 (CPU 가 제때 안 읽으면 LOST DATA) */
    uint8_t fdc_lost;                          /* 이번 명령에서 데이터를 놓침 (상태 bit2) */
    uint64_t fdc_last;                         /* FDC 를 마지막으로 만진 T-state (0 = 아직) */

    uint64_t frame_count;
    uint32_t frame_pos;
    uint32_t cpl256;                           /* 한 줄의 CPU T-state x 256 (CRTC R0·문자 클럭에서 계산) */
    uint32_t frame_len;                        /* 한 프레임의 T-state (CRTC 전체 줄 수 x 한 줄) */

    /* ---- ROM·시험 훅 (상태 저장에 넣지 않음) ---- */
    uint8_t exram[15][65536];                 /* turbo 확장 RAM 뱅크 1~15 (상태 저장에 넣지 않음) */
    const uint8_t *cart; uint32_t cart_len;    /* ROM 카드 내용 (프런트엔드 버퍼, 0 = 없음). 상태 저장에 넣지 않음 */
    /* turbo FM 보드(CZ-8BS1, YM2151 = Nuked OPM): I/O 0700·0701 + 두 번째 CTC 0704~0707. 첫 접근 때 켜짐(fm_on), 그 뒤 CPU T-state 마다 한 클럭씩(OPM_CLOCK_HZ = CPU 와 같은 4 MHz). 상태 저장에 넣지 않음 */
    opm_t opm; uint8_t fm_on, fm_present; uint32_t fm_clk; int fm_n;     /* fm_present: 보드가 꽂혀 있음 (기본 1, x1_set_fm). 0 이면 0700~0707 은 없는 장치처럼 (읽기 0, 쓰기 무시) */
    int32_t fm_l[X1_FM_BUF], fm_r[X1_FM_BUF];  /* 이번 프레임에 나온 OPM 샘플(62.5 kHz) — x1_fm_render 가 프런트엔드 샘플 수로 줄여서 가져감 */
    uint8_t ipl[0x8000];                     /* ipl.rom (4 KB 를 앞에, 나머지 0xFF) */
    uint8_t ank8[0x800], ank16[0x1000];        /* ank8.rom (256 x 8), ank16.rom (256 x 16) */
    int roms_loaded;                           /* 비트: 1 ipl, 2 ank8, 4 ank16, 8 = IPL 이 32 KB (turbo) */
    uint8_t ipl_miss;                          /* 1 = 4 KB IPL 인데 ROM 0x1000~7FFF 를 읽음 (turbo IPL ROM 의 루틴을 부르는 turbo 전용 게임: 32 KB ipl.rom 필요) */
    const uint8_t *tape;                       /* 카세트 이미지 (.tap: 8000 Hz 1비트 파형, 바이트 안은 MSB 먼저. 프런트엔드 버퍼, 0 = 없음) */
    uint32_t tape_cap, tape_dirty;             /* 녹음: 버퍼 용량(바이트, 0 = 쓸 수 없음)·기록해서 바뀜 */
    uint32_t tape_len, tape_off, tape_rate;    /* 길이·데이터 시작 위치·샘플 속도 */
    void (*on_io)(void *user, int is_write, uint16_t port, uint8_t v);
    void *on_io_user;
    void (*on_mem_write)(void *user, uint16_t addr, uint8_t v, uint16_t pc);
    void *on_mem_user;
} X1;
#define X1_STATE_SIZE offsetof(X1, exram)

void x1_init(X1 *x, int model);
void x1_reset(X1 *x);
void x1_nmi_reset(X1 *x);                  /* NMI 리셋: Z80 NMI → 0066h (RAM·장치 그대로) */
void x1_ipl_reset(X1 *x);                  /* IPL 리셋: CPU 만 리셋 + IPL ROM 0000h 에 다시 매핑 (RAM·장치 그대로) */
void x1_cmt_cmd(X1 *x, uint8_t cmd);       /* 데이터 레코더 명령: 1 정지, 2 재생, 3 빨리감기, 4 되감기 (소프트웨어 명령 E9 와 같은 뜻) */
uint8_t x1_get_joy2(void);                 /* 시험용: 지금 조이스틱 2 값 */
void x1_set_joy2(uint8_t v);               /* 조이스틱 2 = PSG 포트 B (R15). 비트 배치는 joy 와 같음 */
/* which: 3~6 = kanji1~4.rom (각 32768 바이트, turbo 한자 ROM — 넷이 다 있으면 roms_loaded bit 4 비트 0x10)
 * which: 0 ipl.rom (4096 또는 32768 바이트), 1 ank8.rom (2048), 2 ank16.rom (4096). 성공 1 */
int  x1_load_rom(X1 *x, int which, const uint8_t *data, size_t size);
/* ROM 카드 (MAME x1_cart 와 같은 읽기 방식): I/O 0E00·0E01·0E02 에 24 비트 주소를 쓰고 0E03 을 읽으면 그 바이트. 카드가 없으면 0 (MAME).
 * 카드 범위를 넘으면 FF (MAME generic_slot 가정 — 규격 확인 못 함). data 는 호출한 쪽 버퍼를 그대로 씀, 0 = 빼기 */
void x1_cart_insert(X1 *x, const uint8_t *data, uint32_t len);
/* FM 보드(turbo): 이번 프레임에 나온 OPM 샘플(62.5 kHz 스테레오)을 n 개로 줄여(구간 평균) l·r 에 더한다 (gain = 256 이 1배). 켜지지 않았으면 0 을 돌려주고 아무것도 안 함.
 * 부르고 나면 쌓인 샘플은 비워진다 — 프레임마다 한 번 */
int  x1_fm_render(X1 *x, int n, int32_t *l, int32_t *r, int gain);
/* FM 보드를 꽂음(1)/뺌(0). 빼면 칩·CTC 상태를 지우고 0700~0707 이 없는 장치처럼 됨 (FM 이 켜져 있으면 안 도는 소프트용). 소프트가 다시 감지하려면 호출한 쪽이 다시 켤 것 */
void x1_set_fm(X1 *x, int present);
int  x1_step(X1 *x);                           /* 명령 1개 + 장치 진행. 소요 T-state */
void x1_run_frame(X1 *x);                     /* CRTC 한 프레임(수직 한 바퀴)만큼 */
void x1_run_cycles(X1 *x, uint32_t cycles);    /* T-state 만큼 (프런트엔드 박자: 한 프레임 = 66,667 → 소리 800 샘플) */
/* 디스크: D88 이미지를 드라이브 d(0~3)에 꽂기 (data 는 호출한 쪽 버퍼를 그대로 씀, 쓰면 같은 버퍼가 바뀜) / 빼기 (data = 0) */
void x1_disk_insert(X1 *x, int d, uint8_t *data, uint32_t len, int wp);
/* 키보드: code = X1 글자 코드(0x20~0x7E, 0x0D 등), mods = 보조키 눌림 비트. 눌렀다 뗌 */
void x1_key(X1 *x, int code, int down);
void x1_set_mods(X1 *x, int mods);
void x1_gamekey(X1 *x, int port, int bit, int down);
/* 카세트: .tap 을 꽂고(처음부터) 빼기 (data = 0). 형식: 새 'TAPE' 머리(속도 0x1C, 데이터 0x28~) 또는 옛 형식(앞 4바이트가 속도). 성공 1 */
int  x1_tape_insert(X1 *x, const uint8_t *data, uint32_t len);
int  x1_hd_insert(X1 *x, int drive, uint8_t *data, uint32_t len);   /* 메모리 하드디스크 이미지 (평면 또는 끝에 VHD 꼬리 512바이트). len = 0 이면 뺌. 성공 1 */
void x1_hd_attach(X1 *x, int drive, uint32_t secs256, int (*io)(void *, int, uint32_t, uint8_t *, int), void *user);   /* 콜백 방식(파일) 하드디스크. secs256 = 0 이면 뺌 */
/* 아날로그 녹음을 1비트로 바꾼 .tap(속도 8000 Hz 보다 높음)은 펄스 폭이 ±25~50 µs 흔들려 IPL 이 체크섬을 못 맞춤. 펄스(한 주기 = 높음+낮음)를
 * 다시 세어 0(≈250 µs)·1(≈500 µs)로 가르고 이상적인 8000 Hz 파형으로 제자리에서 다시 만든다. 새 길이를 돌려줌 (8000 Hz 이하·형식 오류는 그대로 len) */
uint32_t x1_tape_regen(uint8_t *data, uint32_t len);
uint64_t x1_tape_bits(const X1 *x);            /* 전체 샘플 수 */
void x1_tape_set_cap(X1 *x, uint32_t cap);     /* 녹음할 수 있는 버퍼 용량 (insert 뒤에 부름) */
void x1_tape_set_pos(X1 *x, uint64_t sample);
void x1_set_time(X1 *x, int year, int mon, int day, int wday, int hour, int min, int sec);

#endif
