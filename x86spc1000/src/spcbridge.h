/* 만든이: KimTaeWoo */
/* 도와준이: Lee.J.H */
/* x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/*
 * spcbridge.h - SPC 머신을 x86MSX에서 물려받은 프런트엔드에 붙이는 다리 (docs/03 §3 X3)
 *
 * 프런트엔드(kernel/fe*.inc)는 MSX 구조체의 VDP 프레임버퍼·키 행렬·프레임 함수를 쓴다.
 * SPC 모드에서는 spc_run_frame() 이 spcbridge_run_frame() 으로 가서 Spc 를 한 프레임 돌리고,
 * MC6847 화면을 VDP 프레임버퍼(팔레트 번호, 가로 2배)로 내보낸다. 키는 (행, 비트) = (키보드 라인, 비트).
 * 프런트엔드가 기계 인터페이스로 정리되면(X3 후반) 이 다리는 사라진다.
 */
#ifndef SPC_BRIDGE_H
#define SPC_BRIDGE_H

#include "spcfront.h"

/* ROM(32 KB)과 내부 문자 ROM(512 B, 없으면 0)으로 SPC 기계를 켠다. 성공 1 */
int  spcbridge_setup(SpcFront *m, const uint8_t *rom, uint32_t rom_n, const uint8_t *font, uint32_t font_n);
void spcbridge_reset(SpcFront *m);
void spcbridge_run_frame(SpcFront *m);
void spcbridge_key(SpcFront *m, int row, int bit, int down);
int  spcbridge_active(const SpcFront *m);
/* 프런트엔드가 테이프를 꽂았다(spc_tape_insert): 새 이미지를 처음부터 재생·녹음하도록 */
void spcbridge_tape_insert(SpcFront *m);

/* 디스크(FDD) 확장 카드 (docs/04). setup 은 spcbridge_setup 뒤에, 카드 펌웨어 4096 바이트로 */
int  spcbridge_fdd_setup(SpcFront *m, const uint8_t *rom, uint32_t rom_n);
int  spcbridge_fdd_present(const SpcFront *m);
int  spcbridge_disk_insert(SpcFront *m, int d, uint8_t *data, uint32_t size, int wp);   /* 모양을 못 알아보면 0 */
int  spcbridge_disk_insert_d88(SpcFront *m, int d, uint8_t *data, uint32_t size);       /* D88 파일 그대로(섹터 크기 섞임 가능, 읽기 전용). SPC-1500 SD-1500A 만 */
void spcbridge_disk_eject(SpcFront *m, int d);
int  spcbridge_disk_dirty(const SpcFront *m, int d);
void spcbridge_disk_clean(SpcFront *m, int d);
int  spcbridge_fdd_busy(const SpcFront *m);          /* 모터가 돌고 있음 (표시등·가속) */

/* VDP-UNIT (TMS9928A 확장 카드, docs/05). setup 은 spcbridge_setup 뒤에 */
int  spcbridge_vdp_setup(SpcFront *m);
int  spcbridge_vdp_present(const SpcFront *m);  /* 카드가 지금 꽂혀 있음 */
int  spcbridge_vdp_exists(void);                /* 기종 프로필에 VDP-UNIT 이 있음 (꽂고 빼기 가능) */
void spcbridge_vdp_user(int on);                /* 사용자가 VDP-UNIT 을 꽂음(1)/뺌(0). 프로필에 없으면 기억만 함 */
void spcbridge_set_display(int mode);           /* 0 자동, 1 본체(MC6847), 2 카드 */
int  spcbridge_get_display(void);
int  spcbridge_card_shown(void);                /* 지금 카드 화면을 내보내는 중 */

/* 상태 저장 (spcstate.c): which 0 = 본체(Spc), 1 = 디스크 카드(SpcFdd), 2 = VDP 카드. 기계가 없으면 0 */
/* 덩이의 판: 구조체 배치 지문(크기·칸 위치). 저장 때 쓰고, 불러올 때 같아야 함 */
uint32_t spcbridge_st_ver(int which);
int  spcbridge_st_get(const SpcFront *m, int which, const void **p, uint32_t *n);
/* 불러오기: 크기가 맞아야 함(아니면 0). 포인터(ROM·테이프·디스크 버퍼·콜백)는 지금 것을 유지 */
int  spcbridge_st_put(SpcFront *m, int which, const uint8_t *p, uint32_t n);
void spcbridge_st_missing(SpcFront *m, int which);   /* 상태에 그 덩이가 없을 때 (카드는 새로 리셋) */

#endif
