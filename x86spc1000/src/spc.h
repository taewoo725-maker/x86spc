/* 만든이: KimTaeWoo */
/* 도와준이: Lee.J.H */
/* x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/*
 * spc.h - 삼성 SPC 시리즈 머신 (docs/03_x86spc1000_이식계획 §3, §8)
 *
 * 모델은 SpcProfile(데이터)과 I/O 포트 표(SpcIoEntry[])로 정해진다. 코어 로직에 모델 번호를 박지 않는다.
 * SPC-1500 등 후속 기종은 SpcModel 항목 + 프로필 + 포트 표를 추가하는 방식으로 넣는다.
 *
 * SPC-1000 (docs/02_설계서 §5.4, §14, §16 로 검증):
 *   Z80A 4 MHz, RAM 64 KB, ROM 32 KB(상·하위 미러, IPL 토글), VRAM 8 KB(I/O 매핑), IM 1, FSYNC 가 유일한 IRQ.
 */
#ifndef SPC_MACHINE_H
#define SPC_MACHINE_H

#include <stddef.h>
#include <stdint.h>

#include "psg.h"
#include "z80.h"

typedef enum {
    SPC_MODEL_1000 = 0,
    /* SPC_MODEL_1500: 후속 기종 — 사양 조사 후 추가 */
    SPC_MODEL_COUNT
} SpcModel;

struct Spc;
typedef uint8_t (*SpcIoRead)(struct Spc *s, uint16_t port);
typedef void (*SpcIoWrite)(struct Spc *s, uint16_t port, uint8_t v);

/* 포트 표 한 줄: (port & mask) == value 이면 해당 핸들러. rd/wr 가 0이면 그 방향은 열린 버스(0xFF / 무시) */
typedef struct {
    uint16_t mask, value;
    SpcIoRead rd;
    SpcIoWrite wr;
    const char *name;
} SpcIoEntry;

typedef struct {
    const char *name;
    uint32_t cpu_hz;                /* CPU 클럭 */
    uint32_t cycles_per_frame;      /* 프레임당 T-state (VDG 3.579545 MHz x 2 / (456 x 262) 기준) */
    int lines;                      /* 프레임당 스캔라인 */
    int fsync_line;                 /* FSYNC(IRQ)가 걸리는 라인 */
    uint32_t rom_size;              /* 시스템 ROM 크기 (읽기 전용, 상·하위 미러) */
    const SpcIoEntry *io;           /* I/O 포트 표 */
    int n_io;
} SpcProfile;

typedef struct Spc {
    const SpcProfile *prof;
    Z80 cpu;

    uint8_t ram[65536];
    uint8_t rom[32768];
    uint8_t vram[8192];
    int rom_loaded;
    int ipl;                        /* 1 = 읽기가 ROM (리셋 직후), 0 = RAM. 포트 0xA000 읽기/쓰기마다 토글 */

    uint8_t gmode;                  /* 0x2000: VDG 모드 */
    uint8_t psg_sel;
    uint8_t psg_reg[16];            /* AY-3-8910 레지스터 (읽기용 사본. 소리는 psg 가 만든다) */
    PSG psg;                        /* AY-3-8910 소리 (src/psg.c, 클럭 CPU/2). 프레임 시작에 psg.buf_n = 0, 끝에 psg_sync 후 psg.buf[0..buf_n) 를 가져감 */
    uint8_t kbd[16];                /* 키보드 라인. 눌림 = 비트 0. 10~15는 0xFF */
    uint8_t joy;                    /* 조이스틱 (눌림 = 1): 비트 0 버튼 1, 1 오른쪽, 2 왼쪽, 3 위, 4 아래, 5 버튼 2. PSG 포트 A 읽기에서 0 으로 보임 */
    uint32_t kbd_reads[16];         /* 라인별 읽힌 횟수 (프런트엔드 입력 계층이 "BIOS 가 읽었는지" 판단에 씀) */
    uint8_t cass_out;               /* 0x6000 마지막 쓴 값 */
    int motor;                      /* 카세트 모터: bit1 하강 에지마다 토글 */
    int tape_in;                    /* 카세트 입력 레벨 (PSG R14 bit7) */

    /* ---- 카세트 (docs/02_설계서 §16): 비트 = 낮음 구간 + 높음 구간. 읽기는 상승 에지 뒤 ~1,330 T 에 샘플 ---- */
    const uint8_t *tape;            /* 재생할 이미지 (프런트엔드 버퍼, 0 = 없음) */
    uint32_t tape_len;
    int tape_fmt;                   /* SPC_TAPE_CAS: 16바이트 머리 + MSB 먼저 비트열, SPC_TAPE_TAP: 바이트 하나 = 비트 하나(0x30/0x31) */
    uint64_t tape_bit;              /* 지금 재생 중인 비트 번호 */
    int tape_phase;                 /* 0 낮음, 1 높음 */
    int tape_left;                  /* 이 구간에 남은 T-state */
    int tape_cur;                   /* 지금 비트 값 */
    /* 녹음: 모터가 켜져 있는 동안 0x6000 bit0 의 높음 폭으로 비트를 해독해 바이트로 모은다 */
    uint8_t rec_buf[1024];
    int rec_n;                      /* rec_buf 에 모인 바이트 수 (프런트엔드가 가져가면 줄어듦) */
    uint8_t rec_acc;
    int rec_acc_n;
    uint64_t rec_rise;
    int rec_level;
    uint32_t rec_bits;              /* 지금까지 녹음한 비트 수 */

    uint8_t tape_mon_on;            /* 재생 신호가 소리(click)를 켜 둔 상태 */
    uint64_t frame_count;
    int line;
    int line_budget;

    struct SpcFdd *fdd;             /* 디스크(FDD) 확장 카드 (0 = 없음). 포트 0xC000~ 가 이 카드로 감 */

    /* VDP-UNIT (TMS9928A 확장 카드, src/spcvdp.c): 확장 슬롯 주소 비트 11(0xC800~)이 켜지면 이 카드. mode 0 = VRAM 포트(짝수), 1 = 레지스터 포트(홀수).
     * vdp_tick: what 0 = 새 프레임, 1 = 줄 하나가 끝남(line = 그 줄 번호) */
    uint8_t (*vdp_rd)(void *user, int mode);
    void    (*vdp_wr)(void *user, int mode, uint8_t v);
    void    (*vdp_tick)(void *user, int what, int line);
    void    *vdp_user;

    /* 디버그·시험 훅 (X5의 트레이스 비교용) */
    void (*on_io)(void *user, int is_write, uint16_t port, uint8_t v);
    void *on_io_user;
} Spc;

/* 프로필 얻기 */
const SpcProfile *spcm_profile(SpcModel m);

void spcm_init(Spc *s, SpcModel m);
void spcm_reset(Spc *s);
int  spcm_load_rom(Spc *s, const uint8_t *data, size_t size);   /* 프로필의 rom_size 와 같을 때만 1 */

int  spcm_step(Spc *s);                      /* 명령 1개 + 장치 진행. 소요 T-state */
void spcm_run_frame(Spc *s);
void spcm_key(Spc *s, int line, int bit, int down);

/* 디스크(FDD) 확장 카드를 확장 슬롯(0xC000~)에 꽂는다 (0 = 뺌). 카드 시계를 본체에 맞춘다 */
void spcm_attach_fdd(Spc *s, struct SpcFdd *f);

/* 카세트: 이미지를 꽂고(처음부터) 빼기. 포맷은 spcm_tape_detect 가 이미지 내용으로 알아냄 */
enum { SPC_TAPE_CAS = 0, SPC_TAPE_TAP = 1 };
#define SPC_CAS_HEADER 16
void spcm_tape_insert(Spc *s, const uint8_t *data, uint32_t len);
int  spcm_tape_detect(const uint8_t *data, uint32_t len);       /* SPC_TAPE_* */
uint32_t spcm_tape_pos_bytes(const Spc *s);                      /* 지금 위치 (파일 바이트 번호, 이미지 머리 포함) */
void spcm_tape_set_pos_bytes(Spc *s, uint32_t pos);
/* 녹음된 바이트를 가져간다 (최대 cap 바이트, 반환 = 복사한 수). 모터가 꺼지면 남은 비트를 0으로 채워 마저 내놓는다 */
int  spcm_tape_take_rec(Spc *s, uint8_t *out, int cap);

#endif
