/* 만든이: KimTaeWoo */
/* 도와준이: Lee.J.H */
/* x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/*
 * spcfdd.h - SPC-1000 디스크(FDD) 확장 카드 (docs/04_FDD분석)
 *
 * 카드는 본체와 따로 도는 작은 컴퓨터다:
 *   서브 Z80A 4 MHz + 펌웨어 ROM 4 KB(sd725a.bin, 0x0000) + RAM 16 KB(0x4000~0x7FFF)
 *   I/O: F8 = 모터(쓰기 bit0)/TC(읽기), FA·FB = uPD765A, FC~FF = 8255
 *   인터럽트: uPD765A INT -> 서브 Z80 IRQ, 버스값 0xCF (IM 0, RST 08h)
 * 본체 쪽은 확장 슬롯 포트 0xC000 + 오프셋(0~2)으로 8255 의 반대편을 본다 (MAME 와 ROM 호출 코드로 확정):
 *   오프셋 0 쓰기 = 카드 포트 A 입력(본체 -> 카드 데이터), 오프셋 1 읽기 = 카드 포트 B 출력(카드 -> 본체 데이터)
 *   오프셋 2 쓰기 = 제어선(bit7 명령 시작, bit4 데이터 유효, bit5 읽기 요청, bit6 읽기 확인) = 카드 포트 C 아래 4비트(>>4)
 *   오프셋 2 읽기 = 상태선 = 카드 포트 C 위 4비트(>>4): bit0 데이터 있음, bit1 받을 준비, bit2 확인
 * 본체와는 명령 바이트로만 이야기하므로 펌웨어를 그대로 실행하고 FDC 와 디스크 이미지만 에뮬레이션한다.
 */
#ifndef SPC_FDD_H
#define SPC_FDD_H

#include <stddef.h>
#include <stdint.h>

#include "z80.h"

#define SPCFDD_ROM_SIZE 4096
#define SPCFDD_RAM_SIZE 16384

typedef struct {
    uint8_t *data;              /* 디스크 이미지 (프런트엔드 버퍼, 0 = 없음) */
    uint32_t size;
    int wp;                     /* 쓰기 방지 */
    int tracks, heads, spt, ssize;     /* 모양 (이미지 크기에서 정함) */
    int pcn;                    /* 현재 트랙 */
    int dirty;                  /* 쓰기가 있었음 (프런트엔드가 저장) */
    struct SpcFddMap *map;      /* D88 직접 모드(섹터 크기·번호가 섞인 디스크, 읽기 전용): 섹터 색인표. 0 = 균일한 원시 이미지 */
    int idpos;                  /* READ ID 가 돌려줄 다음 섹터 (D88 직접 모드) */
} SpcFddDrive;

typedef struct SpcFdd {
    Z80 cpu;
    uint8_t rom[SPCFDD_ROM_SIZE];
    uint8_t ram[SPCFDD_RAM_SIZE];
    int rom_loaded;

    /* 8255 (카드 쪽) */
    uint8_t host_data;          /* 본체가 오프셋 0 에 쓴 값 = 카드 포트 A */
    uint8_t host_ctl;           /* 본체가 오프셋 2 에 쓴 값 */
    uint8_t card_portb;         /* 카드가 FD 에 쓴 값 = 본체 오프셋 1 */
    uint8_t card_pc;            /* 카드 포트 C 출력 래치 (위 4비트가 본체에 보임) */

    /* uPD765A */
    int phase;                  /* 0 명령, 1 실행(전송), 2 결과 */
    uint8_t cmd[10];
    int cmd_n, cmd_len;
    uint8_t res[8];
    int res_n, res_i;
    uint8_t buf[1024];          /* 섹터 버퍼 */
    int buf_n, buf_i, buf_write;
    int ex_c, ex_h, ex_r, ex_n, ex_eot, ex_us, ex_op;
    int fmt_left;
    int irq;
    int tc;
    int eot_wait;               /* EOT 섹터를 다 옮긴 뒤 TC 를 기다리는 중 (실제 칩은 섹터 끝까지 TC 를 받아 줌) */
    uint64_t eot_deadline;      /* 이 카드 시계(T-state)까지 TC 가 안 오면 트랙 끝(EN) 오류로 끝냄 */
    uint8_t sis_st0[4]; int sis_pcn[4]; int sis_pending;

    SpcFddDrive drv[2];
    int motor;
    int us_off;                 /* 유닛 번호 기준: 0 = SD-725, 1 = SD-1500A (유닛 1·2 = 드라이브 A·B) */

    uint64_t cycles;            /* 카드가 지금까지 돈 T-state (본체와 맞춤) */
    int trace;                  /* 1 이면 FDC 명령·결과를 stderr 로 (호스트 시험 전용) */
} SpcFdd;

void spcfdd_init(SpcFdd *f);
int  spcfdd_load_rom(SpcFdd *f, const uint8_t *data, size_t size);   /* 정확히 4096 바이트만 */
void spcfdd_reset(SpcFdd *f);
/* 디스크 이미지 넣기/빼기: 크기로 모양을 정함 (320 KB = 40 x 2 x 16 x 256). 못 알아보면 0 */
int  spcfdd_insert(SpcFdd *f, int d, uint8_t *data, uint32_t size, int wp);
void spcfdd_eject(SpcFdd *f, int d);
/* D88 파일 그대로 넣기: 섹터마다 C,H,R,N 과 크기(128~1024)를 따름 — 섞인 크기도 됨. 항상 읽기 전용. 못 알아보면 0 */
int  spcfdd_insert_d88(SpcFdd *f, int d, uint8_t *data, uint32_t size);
/* 본체 쪽 포트 (오프셋 0~3) */
uint8_t spcfdd_host_read(SpcFdd *f, int offset);
void    spcfdd_host_write(SpcFdd *f, int offset, uint8_t v);
/* 본체가 host_cycles 까지 갔으니 카드도 그만큼 돌린다 */
void spcfdd_run(SpcFdd *f, uint64_t host_cycles);

/* SD-1500A: 본체 쪽에서 uPD765A 를 직접 (reg 0 = 주 상태, 1 = 데이터) */
uint8_t spcfdd_fdc_read(SpcFdd *f, int reg);
void    spcfdd_fdc_write(SpcFdd *f, int reg, uint8_t v);
void    spcfdd_fdc_tc(SpcFdd *f);
int     spcfdd_fdc_irq(const SpcFdd *f);
void    spcfdd_fdc_run(SpcFdd *f, uint64_t host_cycles);
int     spcfdd_fdc_ready(const SpcFdd *f);
int     spcfdd_drive_has(const SpcFdd *f, int d);       /* 드라이브 d(0 A, 1 B)에 디스크가 들어 있음 */

#endif
