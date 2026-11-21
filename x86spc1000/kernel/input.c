/* 만든이: KimTaeWoo */
/* 도와준이: Lee.J.H */
/* x86spc - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/*
 * input.c - 키 입력 처리 (설계서 §4.6)
 *
 * 0.10.8: MSX(DPC-200) BIOS 가 키를 3프레임마다 읽는다는 가정(고정 3프레임 규칙)을 없앰. SPC-1000·SPC-1500·X1·X1 turbo 는
 * 실기 스캔 주기를 문서에서 못 찾았으므로(MAME 소스에도 없음) 숫자를 정하지 않고, 에뮬레이트된 기계가 **실제로 그 키 행을 읽었는지**
 * (kbd_row_reads, 아래 "읽힘")를 보고 판단한다. SPC-1500 BASIC 은 한 프레임에 행당 약 59번 읽어 사실상 바로 읽힘.
 *   1. 누른 키는 최소 1프레임, 그 키의 행이 한 번은 읽힌 뒤에 뗌 (안 읽혀도 20프레임이면 뗌) — 빠른 뗌은 그 키만 미룸
 *   2. 같은 키를 다시 누를 때는 뗀 상태가 1프레임 이상 지났고 그 행이 한 번은 읽힌 뒤 (안 읽혀도 6프레임이면 허용)
 *   3. 서로 다른 일반 키의 새 누름: 앞 키와 같은 프레임이 아니고 앞 키의 행이 한 번은 읽힌 뒤 (안 읽혀도 6프레임이면 허용)
 *      (같은 읽기 구간에 두 키가 새로 눌리면 매트릭스 순서로 읽혀 순서가 바뀜). Shift/Ctrl/Alt 는 글자를 만들지 않으므로 예외.
 *      MSX 시절의 "8행 키는 예외" 는 없앰 (읽힘을 직접 보므로 필요 없음)
 *   X1·X1 turbo: 키는 서브 CPU 가 읽으므로 다리(x1bridge)가 프레임마다 모든 행을 읽은 것으로 셈 → 1프레임 뒤 바로 통과.
 * 조건이 안 되면 INPUT_DEFER를 돌려 그 바이트부터 다음 프레임에 다시 처리한다 (순서 보존).
 */
#include "input.h"
#include <string.h>

#define KEY_MIN_FRAMES 1                /* 최소 누름·뗌 프레임 (화면 한 번) */
#define KEY_ORDER_CAP  6                /* 행이 안 읽혀도 새 키·다시 누름을 허용하는 프레임 (BIOS 가 읽지 않는 중: 디스크 접근 등) */

void input_init(Input *in)
{
    memset(in, 0, sizeof *in);
    keymap_init(&in->ks);
    in->last_new_press = (uint64_t)0 - KEY_MIN_FRAMES;
    in->last_new_row = -1;
    for (int k = 0; k < 256; k++) in->release_frame[k] = (uint64_t)0 - KEY_MIN_FRAMES;
}

static int is_modifier(int key)
{
    return key == 0x2A || key == 0x36 || key == 0x1D || key == 0x9D || key == 0x38 || key == 0xB8 || key == 0xAA || key == 0xB6;
}

static int min_frames(const Input *in, int key) { (void)in; (void)key; return KEY_MIN_FRAMES; }

/* 그 행이 유효한 키보드 행이면 1 (읽힘 횟수를 볼 수 있음) */
static int row_ok(const SpcFront *m, int r) { return r >= 0 && r < (int)(sizeof m->kbd_row_reads / sizeof m->kbd_row_reads[0]); }

/* 눌린 뒤 최소 프레임이 지났고, 그 키가 있는 행을 Z80 이 한 번은 읽었어야 뗄 수 있다 (디스크를 읽는 동안처럼 인터럽트가 오래 막혀
 * BIOS 가 키보드를 못 읽으면 짧게 누른 글자가 사라지던 것). 안 읽혀도 20프레임이 지나면 뗌 */
static int release_ok(const Input *in, const SpcFront *m, int key)
{
    if (m->frame - in->press_frame[key] < (uint64_t)min_frames(in, key)) return 0;
    int row = in->press_row[key];
    if (row < 0 || row > 10) return 1;
    return m->kbd_row_reads[row] != in->press_reads[key] || m->frame - in->press_frame[key] >= 20;
}

/* 기계 종류(MSX/SPC)가 바뀌었으면 키 표를 그 기계용으로 다시 만든다 */
static void sync_machine(Input *in, int spc_on)
{
    if (in->spc == spc_on) return;
    in->spc = spc_on;
    keymap_spc(spc_on);
    keymap_init(&in->ks);
}

int input_byte(Input *in, const SpcFront *m, uint8_t c)
{
    sync_machine(in, m->spc_on);
    if (c == 0xE0) { in->e0 = 1; return INPUT_OK; }
    if (c == 0xE1) { in->e1 = 5; return INPUT_OK; }     /* Pause 시퀀스 무시 */
    if (in->e1) { in->e1--; return INPUT_OK; }
    if (c == 0xFA || c == 0xFE || c == 0xEE || c == 0x00 || c == 0xFF) { in->e0 = 0; return INPUT_OK; }
    int key = (c & 0x7F) | (in->e0 ? 0x80 : 0);
    int press = !(c & 0x80);
    uint64_t now = m->frame;

    if (press && in->release_pending[key])
        return INPUT_DEFER;             /* 규칙 2: 미뤄 둔 뗌이 먼저 (자동 반복으로 오인하지 않도록) */
    if (press && !in->ks.held[key]) {
        uint64_t since_rel = now - in->release_frame[key];
        if (since_rel < (uint64_t)min_frames(in, key)) return INPUT_DEFER;
        { int rr = keymap_press_row(&in->ks, key);                         /* 규칙 2: 뗀 상태가 한 번은 읽힌 뒤 (안 읽혀도 KEY_ORDER_CAP 프레임이면) */
          if (row_ok(m, rr) && m->kbd_row_reads[rr] == in->release_reads[key] && since_rel < KEY_ORDER_CAP) return INPUT_DEFER; }
        if (!is_modifier(key)) {                                            /* 규칙 3: 앞 키와 같은 프레임이 아니고, 앞 키의 행이 한 번은 읽힌 뒤 */
            uint64_t since = now - in->last_new_press;
            if (since < KEY_MIN_FRAMES) return INPUT_DEFER;
            if (row_ok(m, in->last_new_row) && m->kbd_row_reads[in->last_new_row] == in->last_new_reads && since < KEY_ORDER_CAP) return INPUT_DEFER;
        }
    }
    in->e0 = 0;

    if (press) {
        if (!in->ks.held[key]) {
            in->press_frame[key] = now;
            { int r_ = keymap_press_row(&in->ks, key), ok_ = r_ >= 0 && r_ < (int)(sizeof m->kbd_row_reads / sizeof m->kbd_row_reads[0]); in->press_row[key] = (int8_t)(ok_ ? r_ : -1); in->press_reads[key] = ok_ ? m->kbd_row_reads[r_] : 0; }   /* 읽기 횟수 배열 크기(13)까지 — X1 숫자패드(11행)·F6~F10(12행)도 읽혔을 때 뗌 */
            if (!is_modifier(key)) { int r2 = in->press_row[key]; in->last_new_press = now; in->last_new_row = (int8_t)r2; in->last_new_reads = r2 >= 0 ? m->kbd_row_reads[r2] : 0; }
        }
        keymap_event(&in->ks, key, 1);                  /* 이미 눌린 키(자동 반복)는 무시됨 */
    } else if (in->ks.held[key] && !release_ok(in, m, key)) {
        in->release_pending[key] = 1;                   /* 규칙 1 */
    } else {
        keymap_event(&in->ks, key, 0);
        in->release_frame[key] = now;
        { int r3 = keymap_press_row(&in->ks, key); in->release_reads[key] = row_ok(m, r3) ? m->kbd_row_reads[r3] : 0; }
    }
    return INPUT_OK;
}

void input_frame(Input *in, SpcFront *m)
{
    sync_machine(in, m->spc_on);
    for (int k = 0; k < 256; k++)
        if (in->release_pending[k] && release_ok(in, m, k)) {
            in->release_pending[k] = 0;
            keymap_event(&in->ks, k, 0);
            in->release_frame[k] = m->frame;
            { int r4 = keymap_press_row(&in->ks, k); in->release_reads[k] = row_ok(m, r4) ? m->kbd_row_reads[r4] : 0; }
        }
    keymap_matrix(&in->ks, m->kbd);
}
