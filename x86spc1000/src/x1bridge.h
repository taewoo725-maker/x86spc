/* 만든이: KimTaeWoo */
/* x86spc - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/*
 * x1bridge.h - X1 / X1 turbo 머신(src/x1.c)을 프런트엔드(SpcFront)에 붙이는 다리 (docs/10_X1코어.md).
 * SPC-1500 다리(spcbridge15.c)와 같은 모양. 화면은 640x400 RGB 를 줄 단위로(x1b_row), 키는 SPC-1500 과 같은 가상 매트릭스
 * (행 0~9)에 숫자패드용 행 10·11 을 더한 것을 매 프레임 읽어 X1 키 코드로 바꾼다. 디스크 드라이브는 4 대 중 A·B 두 대만 연결.
 */
#ifndef X1_BRIDGE_H
#define X1_BRIDGE_H

#include "spcfront.h"

/* ROM(ipl.rom 4 KB 또는 32 KB, ank8.rom 2 KB, ank16.rom 4 KB)으로 X1(model 0) 또는 X1 turbo(model 1)를 켠다. 성공 1. ank 가 0 이면 비워 둠 */
/* turbo 하드디스크 (SASI): 파일을 열어 둔 플랫폼의 512바이트 섹터 읽기·쓰기를 256바이트 섹터로 이어 줌. secs512 = 512바이트 섹터 수 */
int  x1b_hd_attach(int unit, uint32_t secs512, int (*rd)(int, uint32_t, uint8_t *), int (*wr)(int, uint32_t, const uint8_t *));
void x1b_hd_eject(int unit);
void x1b_set_fm(int present);                              /* turbo FM 보드 꽂기(1)/빼기(0) */
int  x1b_fm_present(void);                                 /* X1 turbo 이고 FM 보드가 꽂혀 있으면 1 */
void x1b_cart_insert(const uint8_t *data, uint32_t len);   /* ROM 카드 꽂기 (data 는 프런트엔드 버퍼를 그대로 씀), 0 = 빼기 */
void x1b_hd_dip(int hd_boot);                                       /* 1 = DIP 스위치를 "자동 부팅 = SASI 하드"로 (켠 뒤 적용), 0 = 5" 2D */
int  x1b_is_turbo(void);
void x1b_set_dip(int v);                                             /* DIP 를 값으로 (다시 켜야 적용) */
int  x1b_dip(void);                                                /* 시험용: 지금 DIP 값 */
int  x1b_kanji(int which, const uint8_t *d, uint32_t n);                 /* turbo 한자 ROM: which 3 = kanji1 … 6 = kanji4 (각 32768 바이트), x1b_setup 뒤에 */
int  x1b_setup(SpcFront *m, int model, const uint8_t *ipl, uint32_t ipl_n, const uint8_t *ank8, uint32_t a8_n, const uint8_t *ank16, uint32_t a16_n);
void x1b_off(void);
int  x1b_on(void);
int  x1b_model(void);
void x1b_reset(SpcFront *m);
void x1b_tape_insert(SpcFront *m);
/* WAV(PCM 8·16비트, 아무 표본 속도) → X1 .tap('TAPE' 머리 + 8000 Hz 1비트 파형)을 out 에 만듦. 돌려줌: 바이트 수 (0 = 못 읽음) */
uint32_t x1b_wav_to_tap(const uint8_t *wav, uint32_t n, uint8_t *out, uint32_t max);
void x1b_run_frame(SpcFront *m);
/* 장치 상태 (화면 "X1 장치 상태" 용, 읽기만) */
typedef struct {
    int on, turbo;
    int ipl_kb;                    /* 로드된 IPL ROM 크기 (4 또는 32, 0 = 없음) */
    int ank8, ank16;               /* 1 = ank8.rom / ank16.rom 이 올라와 있음 */
    int kanji;                     /* turbo 한자 ROM 올라온 개수 (0~4) */
    int rom_at_0000;               /* 1 = 0000h~7FFFh 에 IPL ROM 이 보임, 0 = RAM */
    int ex_bank_on, ex_bank;       /* turbo 확장 RAM(EMM 뱅크) 선택 여부와 뱅크 번호 */
    int ex_banks, ex_kb;           /* 확장 RAM 뱅크 수·용량 (X1 은 0) */
    int dip;                       /* 1FF0 DIP 값 (X1 은 -1) */
    int cols, lines;               /* CRTC 가 지금 내고 있는 글자 열 수·화면 줄 수 */
    int fast_pcg;                  /* turbo 고속 PCG */
    int hd[4];                     /* turbo 하드 0~3: 256바이트 섹터 수 (0 = 없음) */
} X1Status;
void x1b_status(X1Status *s);
int x1b_inputs(uint8_t gk[3], uint8_t *joy1, uint8_t *joy2, uint16_t *keycode);   /* 시험용: 코어가 보는 입력 (게임 키 3바이트·조이스틱 1·2·키 코드) */
void x1b_nmi_reset(void);      /* 앞면 패널 NMI 리셋 (X1 전 기종) */
void x1b_ipl_reset(void);      /* 앞면 패널 IPL 리셋 (X1 turbo) */
void x1b_cmt_cmd(int cmd);     /* 데이터 레코더 버튼: 1 정지, 2 재생, 3 빨리감기, 4 되감기 */
int x1b_cmt_mode(void);        /* 지금 상태 (0 테이프 없음, 1 정지, 2 재생, 3~6 감는 중, 0A 녹음) */
void x1b_set_keymode(int v);   /* 조이스틱 → 키 입력: 0 끔, 1 방향키 + Space·Enter, 2 숫자패드 8 2 4 6 + Space·Enter */
void x1b_row(int y, uint32_t *line640);
uint32_t x1b_frame_id(void);

int  x1b_fdd_present(void);
/* 디스크: raw = 256 B x 16 섹터 2D/2DD 원시 이미지(읽기 전용으로 D88 로 바꿔 넣음), d88 = 파일 그대로(쓰면 같은 버퍼가 바뀜) */
int  x1b_disk_insert(int d, uint8_t *data, uint32_t size, int wp);
int  x1b_disk_insert_d88(int d, uint8_t *data, uint32_t size);
int  x1b_is_d88(const uint8_t *data, uint32_t size);      /* D88 머리의 디스크 크기가 파일 크기와 같은가 */
int  x1b_disk_is_2hd(int d);                                         /* D88 형식: -1 없음, 1 = 2HD(26섹터×256B), 0 = 2D 등 */
void x1b_disk_eject(int d);
int  x1b_disk_dirty(int d);
void x1b_disk_clean(int d);
int  x1b_fdd_busy(void);

int  x1b_st_get(const void **p, uint32_t *n);
int  x1b_st_put(SpcFront *m, const uint8_t *p, uint32_t n);
uint32_t x1b_st_ver(void);

#endif
