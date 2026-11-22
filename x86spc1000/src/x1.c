/* 만든이: KimTaeWoo */
/* x86spc - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/* x1.c - 샤프 X1 / X1 turbo 머신. 설명은 x1.h. 근거: MAME x1.cpp(BSD-3) + X1 IPL ROM 분석(docs/09_X1변환_인계서.md) */
#include "x1.h"

#ifndef EXBANK_TOP
#define EXBANK_TOP 0x8000u  /* 하위 0000~7FFF 만 뱅크 (64 KB 통째로 바꾸면 X-DOS 로더가 폭주 — 실험 확인) */    /* 0B00 확장 뱅크가 바꾸는 주소 범위 끝(시험용 가설: X-DOS 는 스택·코드가 있는 상위를 그대로 두고 하위만 바꿔야 돌아감) */
#endif

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

/* ------------------------------------------------------------------ 인터럽트 (보조 CPU 키보드 > CTC 0~3) */
/* 원 번호: 0 키보드, 1~4 CTC(본체) 0~3, 5 DMA, 6~9 CTC(FM 보드 CZ-8BS1) 0~3. 우선순위(MAME x1turbo_daisy): 키보드 > FM CTC > 본체 CTC > DMA */
static const uint16_t irq_bit[10] = { 0x01, 0x02, 0x04, 0x08, 0x10, 0x20, 0x40, 0x80, 0x100, 0x200 };
static const uint8_t irq_order[10] = { 0, 6, 7, 8, 9, 1, 2, 3, 4, 5 };
static int ctc_src(int ch) { return ch < 4 ? 1 + ch : 6 + (ch - 4); }

static void irq_update(X1 *x)
{
    if (x->irq_cur >= 0 && !x->cpu.int_line) {              /* 수락됨: 그 원의 요청을 지움 */
        x->irq_pend &= (uint16_t)~irq_bit[x->irq_cur];
        x->irq_cur = -1;
    }
    /* 아직 수락 전이면 다시 계산: 실제 Z80 은 수락(INTA) 순간에 벡터를 받으므로, 요청이 올라온 뒤 CTC 벡터·제어가 바뀌면 그 값을 따라야 한다.
       (x1tdemo: DI 중 CTC 벡터를 0→08 로 바꿨는데 예전 벡터 00 으로 수락돼 빈 RETI 로 가고 인터럽트가 영영 꺼짐) */
    if (x->cpu.int_line && x->irq_cur < 0) return;          /* 이 모듈이 올린 요청이 아님 */
    if (x->cpu.int_line && !x->irq_pend) { z80_set_int(&x->cpu, 0); x->irq_cur = -1; return; }   /* 수락 전에 요청이 사라짐 */
    for (int k = 0; k < 10; k++) {
        int s = irq_order[k];
        if (!(x->irq_pend & irq_bit[s])) continue;
        if (s == 0) x->cpu.int_vec = x->key_vec;
        else if (s <= 4) x->cpu.int_vec = (uint8_t)((x->ctc_vec & 0xF8) | ((s - 1) << 1));
        else if (s >= 6) x->cpu.int_vec = (uint8_t)((x->ctcy_vec & 0xF8) | ((s - 6) << 1));
        else x->cpu.int_vec = x->dma.int_sav ? (uint8_t)((x->dma.vec & 0xF9) | 0x04) : x->dma.vec;     /* 상태가 벡터를 바꿈: 블록 끝 = bit2:1 = 10 */
        x->irq_cur = s;
        z80_set_int(&x->cpu, 1);
        return;
    }
}

/* ------------------------------------------------------------------ Z80 CTC (포트 1FA0~1FA3, 1FA8~1FAB). ZC0→CH3, ZC1→CH1, ZC2→CH2 트리거 (MAME) */
static void ctc_pulse(X1 *x, int ch);
static void ctc_trigger(X1 *x, int ch)
{
    X1Ctc *c = &x->ctc[ch];
    if (c->wait_tc) return;
    if (c->ctrl & 0x40) {                                   /* 카운터 모드: 트리거마다 한 번 줄임 */
        if (!c->run) return;
        if (c->cnt > 0) c->cnt--;
        if (c->cnt == 0) { c->cnt = c->tc ? c->tc : 256; ctc_pulse(x, ch); }
    } else if (c->wait_trg) {                               /* 타이머 모드: 트리거를 기다리다 시작 */
        c->wait_trg = 0; c->run = 1; c->pre = 0;
    }
}
static void ctc_pulse(X1 *x, int ch)                        /* 채널의 0 도달 (ch 0~3 본체 CTC, 4~7 FM 보드 CTC) */
{
    if (x->ctc[ch].ctrl & 0x80) x->irq_pend |= irq_bit[ctc_src(ch)];
    if (ch >= 4) { if (ch == 4) ctc_trigger(x, 7); return; }    /* FM 보드 CTC: ZC0 → CH3 만 (MAME x1turbo) */
    if (ch == 0) ctc_trigger(x, 3);
    else if (ch == 1) ctc_trigger(x, 1);
    else if (ch == 2) ctc_trigger(x, 2);
}
static void ctc_advance(X1 *x, int cycles)
{
    for (int ch = 0; ch < 8; ch++) {
        X1Ctc *c = &x->ctc[ch];
        if (!c->run || (c->ctrl & 0x40)) continue;
        uint32_t period = (c->ctrl & 0x20) ? 256u : 16u;
        c->pre += (uint32_t)cycles;
        while (c->pre >= period) {
            c->pre -= period;
            if (c->cnt > 0) c->cnt--;
            if (c->cnt == 0) { c->cnt = c->tc ? c->tc : 256; ctc_pulse(x, ch); }
        }
    }
}
static void ctc_write(X1 *x, int ch, uint8_t v)
{
    X1Ctc *c = &x->ctc[ch];
    if (c->wait_tc) {                                       /* 시정수 */
        c->wait_tc = 0; c->tc = v;
        c->cnt = v ? v : 256;
        if (c->ctrl & 0x40) c->run = 1;
        else if (c->ctrl & 0x08) { c->wait_trg = 1; c->run = 0; }
        else { c->run = 1; c->pre = 0; }
        return;
    }
    if (v & 1) {                                            /* 제어 단어 */
        c->ctrl = v;
        if (v & 2) { c->run = 0; c->wait_trg = 0; }
        c->wait_tc = (v & 4) ? 1 : 0;
        if (!(v & 0x80)) x->irq_pend &= (uint16_t)~irq_bit[ctc_src(ch)];
    } else if ((ch & 3) == 0) {
        if (ch == 0) x->ctc_vec = v & 0xF8;                 /* 인터럽트 벡터 (채널 0 으로만) */
        else x->ctcy_vec = v & 0xF8;                        /* FM 보드 CTC 의 벡터 */
    }
}
static uint8_t ctc_read(X1 *x, int ch) { return (uint8_t)x->ctc[ch].cnt; }

/* ------------------------------------------------------------------ FM 보드 (turbo): YM2151 = Nuked OPM, CPU 클럭마다 한 클럭 */
static void fm_init(X1 *x)                                  /* 첫 접근 때 켬 (FM 을 안 쓰는 게임은 비용 없음) */
{
    if (x->fm_on) return;
    OPM_Reset(&x->opm, 0);
    x->fm_on = 1; x->fm_clk = 0; x->fm_n = 0;
}
static void fm_advance(X1 *x, int cycles)
{
    int32_t o[2];
    for (int i = 0; i < cycles; i++) {
        OPM_Clock(&x->opm, o, 0, 0, 0);
        if (++x->fm_clk >= 64) {                            /* 64 클럭 = 샘플 하나 (4 MHz / 64 = 62.5 kHz) */
            x->fm_clk = 0;
            if (x->fm_n < X1_FM_BUF) { x->fm_l[x->fm_n] = o[0]; x->fm_r[x->fm_n] = o[1]; x->fm_n++; }
        }
    }
}
void x1_set_fm(X1 *x, int present)
{
    x->fm_present = present ? 1 : 0;
    if (x->fm_present) return;
    x->fm_on = 0; x->fm_n = 0; x->fm_clk = 0;
    memset(&x->ctc[4], 0, 4 * sizeof x->ctc[0]); x->ctcy_vec = 0;
    x->irq_pend &= (uint16_t)~(irq_bit[6] | irq_bit[7] | irq_bit[8] | irq_bit[9]);
    if (x->irq_cur >= 6) { x->irq_cur = -1; z80_set_int(&x->cpu, 0); }
}
int x1_fm_render(X1 *x, int n, int32_t *l, int32_t *r, int gain)
{
    if (!x->fm_on) return 0;
    int m = x->fm_n;
    for (int j = 0; j < n && m > 0; j++) {                  /* 62.5 kHz → 프런트엔드 샘플 수: 구간 평균 */
        int a = (int)((int64_t)j * m / n), b = (int)((int64_t)(j + 1) * m / n);
        if (b <= a) b = a + 1 > m ? m : a + 1;
        if (a >= m) a = m - 1;
        int64_t sl = 0, sr = 0;
        for (int k = a; k < b; k++) { sl += x->fm_l[k]; sr += x->fm_r[k]; }
        int cnt = b - a > 0 ? b - a : 1;
        l[j] += (int32_t)(sl / cnt * gain / 256);
        r[j] += (int32_t)(sr / cnt * gain / 256);
    }
    x->fm_n = 0;
    return 1;
}

/* ------------------------------------------------------------------ 보조 CPU (포트 1900) */
static void cmt_command(X1 *x, uint8_t cmd)
{
    x->cmt_cmd = cmd;
    if (!x->tape) return;                                   /* 테이프가 없으면 명령 번호만 기억 (MAME) */
    switch (cmd) {
    case 0x01: x->cmt_motor = 0; x->cmt_test = 1; break;    /* 정지 (포트 B bit0 이 한 번 낮아짐) */
    case 0x02: x->cmt_motor = 1; break;                     /* 재생 */
    case 0x03: case 0x04: case 0x05: case 0x06: x->cmt_motor = 0; break;   /* 빨리감기·되감기 (APSS 는 일반 감기와 같게) */
    case 0x0A: x->cmt_motor = 1; break;                     /* 녹음: 포트 C bit0 을 샘플 속도로 테이프에 기록 */
    default: break;
    }
}
void x1_cmt_cmd(X1 *x, uint8_t cmd) { cmt_command(x, cmd); }    /* 프런트엔드의 재생·정지·감기 버튼: 소프트웨어가 보조 CPU 로 내리는 명령(E9)과 같은 경로 */
static void sub_write(X1 *x, uint8_t data)
{
    if (x->sub_cmd == 0xE4) { x->key_vec = data; data = 0; }
    if (x->sub_cmd == 0xE9) { cmt_command(x, data); data = 0; }
    if ((data & 0xF0) == 0xD0) { memset(x->sub_val, 0, sizeof x->sub_val); x->sub_len = 6; }
    switch (data) {
    case 0xE3: for (int i = 0; i < 3; i++) x->sub_val[i] = x->gamekey[i]; x->sub_len = 3; x->sub_ptr = 0; break;
    case 0xE6: {
        uint8_t sh = (uint8_t)(0xE0 | (~x->key_mod & 0x1F));
        if (x->key_code) sh &= (uint8_t)~0x40;
        if (x->key_code & 0x100) sh &= (uint8_t)~0x80;
        x->sub_val[0] = sh; x->sub_val[1] = (uint8_t)(x->key_code & 0xFF);
        x->sub_len = 2; x->sub_ptr = 0;
        break;
    }
    case 0xE8: x->sub_val[0] = x->sub_cmd; x->sub_len = 1; x->sub_ptr = 0; break;
    case 0xEA: x->sub_val[0] = x->cmt_cmd; x->sub_len = 1; x->sub_ptr = 0; break;
    case 0xEB: x->sub_val[0] = (uint8_t)(0x05 | (x->tape ? 0x02 : 0)); x->sub_len = 1; x->sub_ptr = 0; break;   /* bit0 테이프 끝 아님, bit1 테이프 넣음, bit2 기록 가능 */
    case 0xED: x->sub_val[0] = x->rtc[0]; x->sub_val[1] = x->rtc[1]; x->sub_val[2] = x->rtc[2]; x->sub_len = 3; x->sub_ptr = 0; break;
    case 0xEF: x->sub_val[0] = x->rtc[3]; x->sub_val[1] = x->rtc[4]; x->sub_val[2] = x->rtc[5]; x->sub_len = 3; x->sub_ptr = 0; break;
    default: if ((data & 0xF0) == 0xD0) x->sub_ptr = 0; break;
    }
    x->sub_cmd = data;
    x->sub_obf = x->sub_len ? 0x00 : 0x20;
}
static uint8_t sub_read(X1 *x)
{
    if (x->sub_obf) {                                       /* 대기 중: 마지막 값을 번갈아 보임 (MAME) */
        uint8_t v = x->sub_val[x->sub_ki];
        x->sub_ki = (uint8_t)((x->sub_ki + 1) & 1);
        return v;
    }
    if (x->sub_len) x->sub_len--;
    x->sub_obf = x->sub_len ? 0x00 : 0x20;
    uint8_t v = x->sub_val[x->sub_ptr++ & 7];
    if (!x->sub_len) x->sub_ptr = 0;
    return v;
}
static void key_changed(X1 *x)
{
    if (!x->key_vec) return;                                /* E4 로 벡터를 받기 전에는 키 인터럽트 없음 */
    sub_write(x, 0xE6);
    x->irq_pend |= irq_bit[0];
}
void x1_key(X1 *x, int code, int down)
{
    if (down) x->key_code = (uint16_t)code;
    else if (x->key_code == (uint16_t)code) x->key_code = 0;
    else return;
    key_changed(x);
}
void x1_set_mods(X1 *x, int mods)
{
    if (x->key_mod == (uint8_t)mods) return;
    x->key_mod = (uint8_t)mods;
    key_changed(x);
}
void x1_gamekey(X1 *x, int port, int bit, int down)
{
    if (port < 0 || port > 2 || bit < 0 || bit > 7) return;
    if (down) x->gamekey[port] |= (uint8_t)(1u << bit); else x->gamekey[port] &= (uint8_t)~(1u << bit);
}
static uint8_t bcd(int v) { return (uint8_t)(((v / 10) << 4) | (v % 10)); }
void x1_set_time(X1 *x, int year, int mon, int day, int wday, int hour, int min, int sec)
{
    x->rtc[0] = bcd(day); x->rtc[1] = (uint8_t)((mon << 4) | (wday & 15)); x->rtc[2] = bcd(year % 100);
    x->rtc[3] = bcd(hour); x->rtc[4] = bcd(min); x->rtc[5] = bcd(sec);
}

/* ------------------------------------------------------------------ MB8877 FDC (D88 이미지, 명령은 즉시 끝남) */
static uint32_t le32(const uint8_t *p) { return (uint32_t)p[0] | (uint32_t)p[1] << 8 | (uint32_t)p[2] << 16 | (uint32_t)p[3] << 24; }
static int le16(const uint8_t *p) { return p[0] | p[1] << 8; }

static int d88_track(const X1 *x, int d, int cyl, int side, uint32_t *off)
{
    if (!x->disk[d]) return 0;
    int t = cyl * 2 + side;
    if (t < 0 || t >= 164 || x->disk_len[d] < 0x2B0) return 0;
    uint32_t o = le32(x->disk[d] + 0x20 + 4 * t);
    if (!o || (uint64_t)o + 16 > x->disk_len[d]) return 0;
    *off = o;
    return 1;
}
/* 섹터 찾기: idx >= 0 이면 그 번째 섹터, 아니면 R == sec 이고 C == trk 인 것. 데이터 위치·길이·ID 를 돌려줌 */
static int d88_find(const X1 *x, int d, int cyl, int side, int sec, int cc, int idx, uint32_t *doff, int *len, uint8_t id[4], int *del)
{
    uint32_t o;
    if (!d88_track(x, d, cyl, side, &o)) return 0;
    const uint8_t *im = x->disk[d];
    int ns = le16(im + o + 4);
    uint32_t p = o;
    for (int k = 0; k < ns; k++) {
        if (p + 16 > x->disk_len[d]) return 0;
        int sz = le16(im + p + 14);
        if (p + 16 + (uint32_t)sz > x->disk_len[d]) return 0;
        if (idx >= 0 ? k == idx : (im[p + 2] == sec && im[p] == cc)) {
            *doff = p + 16; *len = sz; memcpy(id, im + p, 4); *del = im[p + 7] ? 1 : 0;
            return 1;
        }
        p += 16 + (uint32_t)sz;
    }
    return 0;
}
static void fdc_type1_status(X1 *x)
{
    int d = x->fdc_drv & 3;
    x->fdc_stat = (uint8_t)((x->disk[d] ? 0 : 0x80) | (x->fdc_cyl[d] == 0 ? 0x04 : 0) | ((x->fdc_cmd & 0x08) ? 0x20 : 0));
}
#define FDC_DELAY 2000u
#define FDC_RNF_TIME 200000u                                /* 못 찾을 때 BUSY 인 시간 (약 50 ms; 실제는 5 바퀴 = 1 초) */
static void fdc_start_sector(X1 *x, int write)
{
    int d = x->fdc_drv & 3, len, del; uint32_t off; uint8_t id[4];
    if (!d88_find(x, d, x->fdc_cyl[d], x->fdc_side, x->fdc_sec, x->fdc_trk, -1, &off, &len, id, &del) || len > (int)sizeof x->fdc_buf) {
        x->fdc_mode = 5; x->fdc_stat = 0x01; x->fdc_busy_until = x->cpu.cycles + FDC_RNF_TIME; return;   /* 레코드 없음: 실제 칩은 인덱스 구멍을 몇 바퀴 찾다가 RNF — 그동안 BUSY (복사 방지가 BUSY 를 기다림) */
    }
    x->fdc_i = 0; x->fdc_n = len; x->fdc_lost = 0;
    x->fdc_ready = x->cpu.cycles + FDC_DELAY;               /* 명령 뒤 첫 DRQ 까지는 busy 만 (IPL 이 바로 데이터 포트를 한 번 더미로 읽음) */
    x->fdc_slot = x->fdc_ready;
    if (write) { x->fdc_mode = 2; x->fdc_wr_off = off; x->fdc_stat = 0x03; }
    else { memcpy(x->fdc_buf, x->disk[d] + off, (size_t)len); x->fdc_mode = 1; x->fdc_stat = (uint8_t)(0x03 | (del ? 0x20 : 0)); }
}
static void fdc_command(X1 *x, uint8_t c)
{
    int d = x->fdc_drv & 3;
    int was_active = (x->fdc_cmd & 0x80) && (x->fdc_cmd & 0xF0) != 0xD0;      /* 바로 앞 명령이 타입 II/III 였음 (강제 인터럽트의 상태 결정: 여러 섹터 읽기를 로더가 끊는 경우 포함) */
    x->fdc_cmd = c; x->fdc_mode = 0; x->fdc_multi = 0; x->fdc_t1 = 0;
    x->fdc_busy_until = 0;
    if (!(c & 0x80)) {                                      /* 타입 I */
        int cyl0 = x->fdc_cyl[d];
        if ((c & 0xF0) == 0x00) { x->fdc_cyl[d] = 0; x->fdc_trk = 0; }
        else if ((c & 0xF0) == 0x10) { x->fdc_cyl[d] = x->fdc_data > 82 ? 82 : x->fdc_data; x->fdc_trk = x->fdc_data; }
        else {
            int dir = (c & 0xE0) == 0x40 ? 1 : (c & 0xE0) == 0x60 ? -1 : x->fdc_dir;      /* STEP-IN = 안쪽(트랙 증가), STEP-OUT = 바깥쪽, STEP = 마지막 방향 */
            x->fdc_dir = (int8_t)dir;
            int nc = x->fdc_cyl[d] + dir; if (nc < 0) nc = 0; if (nc > 82) nc = 82;
            x->fdc_cyl[d] = (uint8_t)nc;
            if (c & 0x10) x->fdc_trk = (uint8_t)(x->fdc_trk + dir);
        }
        fdc_type1_status(x); x->fdc_t1 = 1;
        {   /* 실제 칩은 명령 뒤 한동안 BUSY (로더가 "BUSY 가 서길" 기다리기도 함): 기본 1 ms + 이동한 트랙마다 3 ms */
            int moved = x->fdc_cyl[d] > cyl0 ? x->fdc_cyl[d] - cyl0 : cyl0 - x->fdc_cyl[d];
            x->fdc_busy_until = x->cpu.cycles + 600u + (uint64_t)moved * 60u;
        }
        return;
    }
    if ((c & 0xF0) == 0xD0) {                               /* 강제 인터럽트: 타입 II/III 진행 중이었으면 그 상태(BUSY·DRQ 만 꺼짐, TRK00 같은 타입 I 비트는 없음), 쉬고 있었으면 타입 I 상태 */
        if (was_active) x->fdc_stat = (uint8_t)(x->fdc_stat & ~0x03u);
        else { fdc_type1_status(x); x->fdc_t1 = 1; }                  /* 쉬고 있었으면 타입 I 상태(색인 펄스 포함) */
        return;
    }
    if (!x->disk[d]) { x->fdc_stat = 0x80; return; }
    if ((c & 0xE0) == 0x80) { x->fdc_multi = (c & 0x10) != 0; fdc_start_sector(x, 0); return; }   /* 섹터 읽기 */
    if ((c & 0xE0) == 0xA0) {                               /* 섹터 쓰기 */
        if (x->disk_wp[d]) { x->fdc_stat = 0x40; return; }
        x->fdc_multi = (c & 0x10) != 0; fdc_start_sector(x, 1); return;
    }
    if ((c & 0xF0) == 0xC0) {                               /* 주소 읽기: 트랙의 다음 ID */
        int len, del; uint32_t off; uint8_t id[4];
        uint32_t o; int ns = 0;
        if (d88_track(x, d, x->fdc_cyl[d], x->fdc_side, &o)) ns = le16(x->disk[d] + o + 4);
        if (!ns) { x->fdc_stat = 0x10; return; }
        if (!d88_find(x, d, x->fdc_cyl[d], x->fdc_side, 0, 0, x->fdc_idx % ns, &off, &len, id, &del)) { x->fdc_stat = 0x10; return; }
        x->fdc_idx = (uint8_t)(x->fdc_idx + 1);
        x->fdc_buf[0] = id[0]; x->fdc_buf[1] = id[1]; x->fdc_buf[2] = id[2]; x->fdc_buf[3] = id[3]; x->fdc_buf[4] = x->fdc_buf[5] = 0;
        x->fdc_sec = id[0];
        x->fdc_n = 6; x->fdc_i = 0; x->fdc_mode = 3; x->fdc_stat = 0x03; x->fdc_ready = x->cpu.cycles + FDC_DELAY;
        return;
    }
    x->fdc_stat = 0x10;                                      /* 트랙 읽기·쓰기(포맷)는 아직 없음 */
}
#define FDC_BYTE 128u                                       /* 한 바이트 시간 (MFM 250 kbps: 32 µs = 128 T-state) */
#define FDC_LOST 6000u                                      /* DRQ 가 선 지 이만큼(T-state) 지나도 안 읽으면 그 바이트는 놓침 (에뮬레이션 시간 오차 여유 포함) */
static void fdc_finish_sector(X1 *x);
/* CPU 가 데이터를 안 읽는 명령(읽지 않고 BUSY 만 기다리는 로더): 실제 칩은 LOST DATA 로 처리하고 섹터 끝에서 명령을 끝냄. 읽는 쪽이 올 때 밀린 시간만큼 한꺼번에 처리 */
static void fdc_catchup(X1 *x)
{
    if ((x->fdc_mode != 1 && x->fdc_mode != 3) || x->cpu.cycles < x->fdc_ready) return;
    while ((x->fdc_mode == 1 || x->fdc_mode == 3) && x->cpu.cycles - x->fdc_slot > FDC_LOST) {
        x->fdc_lost = 1; x->fdc_i++; x->fdc_slot += FDC_BYTE;
        if (x->fdc_i >= x->fdc_n) {
            if (x->fdc_mode == 1) { x->fdc_multi = 0; x->fdc_mode = 0; x->fdc_stat = 0x04; }   /* 섹터 끝: 다중 섹터여도 여기서 끝냄 */
            else { x->fdc_mode = 0; x->fdc_stat = 0x04; }
            return;
        }
    }
}
static void fdc_finish_sector(X1 *x)
{
    if (x->fdc_multi) {
        x->fdc_sec++;
        fdc_start_sector(x, x->fdc_mode == 2);
        if (x->fdc_mode == 5) { x->fdc_mode = 0; x->fdc_stat = 0x00; }   /* 다중 섹터는 레코드 없음으로 끝나도 정상 종료 */
        return;
    }
    x->fdc_mode = 0; x->fdc_stat = 0;
}
static uint8_t fdc_read(X1 *x, int reg)
{
    x->fdc_last = x->cpu.cycles + 1;
    fdc_catchup(x);
    switch (reg) {
    case 0: {
        if (x->fdc_mode == 5) { if (x->cpu.cycles >= x->fdc_busy_until) { x->fdc_mode = 0; x->fdc_stat = 0x10; } else return 0x01; }   /* 레코드 못 찾는 중 → RNF */
        uint8_t s = x->fdc_stat;
        if (x->fdc_mode && x->cpu.cycles < x->fdc_ready) s = (uint8_t)(s & ~0x02);        /* 아직 DRQ 없음 */
        if (!x->fdc_mode && (x->fdc_t1 || !(x->fdc_cmd & 0x80))) {      /* 타입 I 상태(강제 인터럽트로 끝낸 쉬는 상태 포함) */
            s = (uint8_t)((s & ~0x02) | ((x->cpu.cycles % 800000) < 16000 ? 0x02 : 0));   /* 타입 I: 색인 펄스 */
            if (x->cpu.cycles < x->fdc_busy_until) s |= 0x01;                              /* 아직 이동 중 */
        }
        if (x->disk[x->fdc_drv & 3]) s &= 0x7F;                 /* 디스크 없이 낸 명령이 남긴 NOT READY(bit 7)를 지움: 나중에 디스크를 꽂아도 옛 값이 굳어 있으면 IPL 의 F 키 부팅이 디스크를 못 봄. 지우기만 함 — 디스크가 없는 드라이브에 새로 NOT READY 를 켜면 B 드라이브를 확인하는 게임 100여 개의 동작이 달라졌음(회귀 시험) */
        return s;
    }
    case 1: return x->fdc_trk;
    case 2: return x->fdc_sec;
    case 3:
        if ((x->fdc_mode == 1 || x->fdc_mode == 3) && x->cpu.cycles >= x->fdc_ready) {
            uint8_t v = x->fdc_buf[x->fdc_i++];
            x->fdc_data = v; x->fdc_slot = x->cpu.cycles;
            if (x->fdc_i >= x->fdc_n) { if (x->fdc_mode == 1) fdc_finish_sector(x); else { x->fdc_mode = 0; x->fdc_stat = 0; } }
            return v;
        }
        return x->fdc_data;
    default: return 0xFF;                                   /* 0FFC·0FFD 읽기: FM/MFM 선택 (MAME) — 0xFF */
    }
}
static void fdc_write(X1 *x, int reg, uint8_t v)
{
    x->fdc_last = x->cpu.cycles + 1;
    switch (reg) {
    case 0: fdc_command(x, v); break;
    case 1: x->fdc_trk = v; break;
    case 2: x->fdc_sec = v; break;
    case 3:
        x->fdc_data = v;
        if (x->fdc_mode == 2 && x->cpu.cycles >= x->fdc_ready) {
            x->fdc_buf[x->fdc_i++] = v;
            if (x->fdc_i >= x->fdc_n) {
                int d = x->fdc_drv & 3;
                memcpy(x->disk[d] + x->fdc_wr_off, x->fdc_buf, (size_t)x->fdc_n);
                x->disk_dirty[d] = 1;
                fdc_finish_sector(x);
            }
        }
        break;
    case 4: x->fdc_drv = v & 3; x->fdc_side = (v >> 4) & 1; x->fdc_motor = (v >> 7) & 1; break;
    default: break;
    }
}
void x1_disk_insert(X1 *x, int d, uint8_t *data, uint32_t len, int wp)
{
    if (d < 0 || d > 3) return;
    x->disk[d] = data; x->disk_len[d] = data ? len : 0; x->disk_wp[d] = (uint8_t)wp; x->disk_dirty[d] = 0;
}

/* ------------------------------------------------------------------ 화면 타이밍 (HD6845: 문자 클럭 = 42.954545 MHz / 24 (640점) 또는 / 48 (320점)) */
static void timing_update(X1 *x)
{
    int r0 = x->crtc[0] ? x->crtc[0] : 0x6F;                                         /* 가로 전체 문자 수 - 1 */
    int vt = x->crtc[0] ? (x->crtc[4] + 1) * (x->crtc[9] + 1) + x->crtc[5] : 258;     /* 세로 전체 줄 수 (아직 안 정해졌으면 기본) */
    /* 수평 주파수는 늘 15.7 kHz(한 줄 62.6 µs): 80열(R0 = 0x6F, 112문자)은 문자 클럭 1.79 MHz, 40열(R0 = 0x37, 56문자)은 0.895 MHz.
     * MAME 처럼 8255 포트 C bit6 으로 정하면 1942 가 R0 = 0x6F 인 채 bit6 을 켜 둬 한 줄이 두 배로 길어져 PCG 쓰기 루프(한 줄 시간에 맞춘 것)가 어긋남 → R0 로 정함 */
    uint64_t clk_div = (r0 + 1) < 80 ? 48u : 24u;
    uint64_t cpl = (uint64_t)(r0 + 1) * X1_CPU_HZ * 256u * clk_div / 42954545u;
    if (cpl < 256u * 100u) cpl = 256u * 100u;
    x->cpl256 = (uint32_t)cpl;
    x->frame_len = (uint32_t)((uint64_t)vt * cpl / 256u);
    if (x->frame_len < 1000u) x->frame_len = X1_FRAME_CYCLES;
}

/* ------------------------------------------------------------------ 화면 메모리·PCG */
static int pcg_cell(const X1 *x)                            /* PCG 가 가리키는 칸: 속성 bit5 가 선 첫 칸 (0x7FF 0x3FF 0x5FF 0x1FF), 없으면 0x3FF */
{
    static const int cand[4] = { 0x7FF, 0x3FF, 0x5FF, 0x1FF };
    for (int i = 0; i < 4; i++) if (x->avram[cand[i]] & 0x20) return cand[i];
    return 0x3FF;
}
static int vpos_now(const X1 *x) { return (int)((uint64_t)x->frame_pos * 256u / x->cpl256); }
/* 일반 모드의 PCG 접근은 빔이 훑는 칸·줄에 걸림 (MAME get_pcg_addr): 가로 칸 = 줄 안 위치 * (R0+1) / 줄 길이 */
static int beam_cell(const X1 *x, int ysz)
{
    int cols = x->crtc[1] ? x->crtc[1] : 80;
    int hbeam = (int)(((uint64_t)x->frame_pos * 256u % x->cpl256) * (uint64_t)((x->crtc[0] ? x->crtc[0] : 0x6F) + 1) / x->cpl256);   /* 줄 안 위치 → 문자 번호 */
    int vbeam = vpos_now(x) / ysz;
    return (hbeam + vbeam * cols + (((x->crtc[12] << 8) & 0x3F00) | x->crtc[13])) & 0x7FF;
}
static uint8_t pcg_read(X1 *x, uint16_t port)
{
    int addr = (port & 0x300) >> 8;
    int ysz = (x->crtc[9] + 1) < 8 ? (x->crtc[9] + 1) : 8; if (ysz < 1) ysz = 1;
    int cell = beam_cell(x, ysz);
    int idx = x->tvram[cell] * 8 + (vpos_now(x) & (ysz - 1));
    if (x->scrn & 0x20) {                                   /* 0.13.1: 고속 모드는 읽기도 쓰기처럼 줄을 포트 주소로 */
        int pc = pcg_cell(x);
        int kc = x->model == X1_MODEL_TURBO && (x->roms_loaded & 0xF00) == 0xF00 && (x->kvram[0x7FF] & 0x80) && !(x->avram[pc] & 0x20) ? 0x7FF : pc;   /* 한자 칸(Advanced Fantasian: 7FF 칸에 한자 코드를 쓰고 1400~140F 를 읽어 16줄 글꼴을 가져감) */
        if (x->model == X1_MODEL_TURBO && (x->roms_loaded & 0xF00) == 0xF00 && (x->kvram[kc] & 0x80) && addr == 0) {
            uint8_t kv = x->kvram[kc];
            return x->kanji[(((x->tvram[kc] | (kv << 8)) & 0xFFF) * 32 + ((kv & 0x40) ? 16 : 0) + (port & 15)) & 0x1FFFF];
        }
        idx = x->tvram[pc] * 8 + ((port & 0xE) >> 1);
    }
    if (addr == 0) return x->ank8[idx & 0x7FF];
    return x->pcg[addr - 1][idx & 0x7FF];
}
static void pcg_write(X1 *x, uint16_t port, uint8_t v)
{
    int addr = (port & 0x300) >> 8;
    if (addr == 0) return;
    int idx;
    if (x->scrn & 0x20) idx = x->tvram[pcg_cell(x)] * 8 + ((port & 0xE) >> 1);        /* 고속 모드: 줄은 포트 주소 */
    else {
        int ys = x->crtc[9] + 1; ys = ys > 8 ? ys - 8 : ys; if (ys < 1) ys = 1;
        idx = x->tvram[beam_cell(x, ys)] * 8 + (vpos_now(x) & (ys - 1));
    }
    x->pcg[addr - 1][idx & 0x7FF] = v;
}
static void vram_write(X1 *x, uint16_t port, uint8_t v)
{
    if (port < 0x3000) x->avram[port & 0x7FF] = v;
    else if (port < 0x4000) { if (x->model == X1_MODEL_TURBO && (port & 0x800)) x->kvram[port & 0x7FF] = v; else x->tvram[port & 0x7FF] = v; }
    else x->gram[(x->scrn >> 4) & 1][(port - 0x4000) >> 14][port & 0x3FFF] = v;
}
static uint8_t vram_read(const X1 *x, uint16_t port)
{
    if (port < 0x3000) return x->avram[port & 0x7FF];
    if (port < 0x4000) return (x->model == X1_MODEL_TURBO && (port & 0x800)) ? x->kvram[port & 0x7FF] : x->tvram[port & 0x7FF];
    return x->gram[(x->scrn >> 4) & 1][(port - 0x4000) >> 14][port & 0x3FFF];
}
/* 확장 그래픽 쓰기 (8255 포트 C bit5 1→0 뒤): 어떤 포트든 쓰기가 그래픽 면에 가고, 면 선택은 포트 주소 범위 (MAME ex_gfxram_w) */
static void ex_gfx_write(X1 *x, uint16_t port, uint8_t v)
{
    int mask = port < 0x4000 ? 7 : port < 0x8000 ? 6 : port < 0xC000 ? 5 : 3, b = (x->scrn >> 4) & 1;
    if (mask & 1) x->gram[b][0][port & 0x3FFF] = v;
    if (mask & 2) x->gram[b][1][port & 0x3FFF] = v;
    if (mask & 4) x->gram[b][2][port & 0x3FFF] = v;
}

/* ------------------------------------------------------------------ 8255 (1A00~1A03) */
static uint8_t ppi_portb(X1 *x)
{
    int vpos = vpos_now(x), rows = x->crtc[9] + 1;
    int vblank_line = x->crtc[6] * rows, vsync_line = x->crtc[7] * rows;
    uint8_t v = (uint8_t)(x->ram_bank | x->sub_obf | (vpos < vsync_line ? 0x00 : 0x04) | (vpos < vblank_line ? 0x80 : 0x00));
    v |= 0x01;
    if (x->tape_in) v |= 0x02;                              /* 카세트 읽기 데이터 */
    if (x->cmt_test) { x->cmt_test = 0; v &= (uint8_t)~0x01; }
    return v;
}
static void ppi_portc(X1 *x, uint8_t v)
{
    if ((v & 0x40) != x->hres320) { x->hres320 = v & 0x40; timing_update(x); }
    if (!(v & 0x20) && (x->io_switch & 0x20)) x->ex_io = 1;     /* PC5 1→0: 확장 그래픽 쓰기 모드 */
    x->io_switch = v & 0x20;
    x->io_sys = v;
}
static uint8_t ppi_read(X1 *x, int reg)
{
    switch (reg & 3) {
    case 0: return x->ppi_a;                                /* 출력으로 설정된 포트 A 를 읽으면 마지막에 쓴 값 (리셋 직후 0) */
    case 1: return ppi_portb(x);
    case 2: return (uint8_t)((x->io_sys & 0x9F) | x->hres320 | (~x->io_switch & 0xFF));
    default: return x->ppi_ctrl;
    }
}
static void ppi_write(X1 *x, int reg, uint8_t v)
{
    switch (reg & 3) {
    case 0: x->ppi_a = v; break;
    case 2: ppi_portc(x, v); break;
    case 3:
        if (v & 0x80) { x->ppi_ctrl = v; x->ppi_a = 0; ppi_portc(x, 0); }
        else {
            int bit = (v >> 1) & 7;
            uint8_t c = x->io_sys;
            if (v & 1) c |= (uint8_t)(1u << bit); else c &= (uint8_t)~(1u << bit);
            ppi_portc(x, c);
        }
        break;
    default: break;
    }
}

/* ------------------------------------------------------------------ PSG (1B00 데이터, 1C00 주소) */
static uint8_t x1_joy2_state;                               /* 조이스틱 2 (눌림 = 1, 조이스틱 1 과 같은 비트 배치). 입력이라 상태 파일에는 넣지 않음 */
void x1_set_joy2(uint8_t v) { x1_joy2_state = v; }
uint8_t x1_get_joy2(void) { return x1_joy2_state; }
static uint8_t psg_data_read(X1 *x)
{
    int r = x->psg_sel & 15;
    if (r == 14) return (uint8_t)~x->joy;                   /* 포트 A 입력: 조이스틱 1 (눌림 = 0) */
    if (r == 15) return (uint8_t)~x1_joy2_state;            /* 포트 B 입력: 조이스틱 2 (MAME x1 드라이버: P1 = 포트 A, P2 = 포트 B) */
    return x->psg_reg[r];
}
static void psg_data_write(X1 *x, uint8_t v)
{
    int r = x->psg_sel & 15;
    x->psg_reg[r] = v;
    if (r < 14) { psg_sync(&x->psg, x->cpu.cycles); psg_write(&x->psg, (uint8_t)r, v); }
}

/* ------------------------------------------------------------------ Z80 DMA (turbo) */
static uint8_t cb_mem_read(void *ctx, uint16_t a);
static void cb_mem_write(void *ctx, uint16_t a, uint8_t v);
enum { DF_READMASK = 20, DF_A_LO = 1, DF_A_HI, DF_LEN_LO, DF_LEN_HI, DF_B_LO, DF_B_HI, DF_TIMING_A, DF_TIMING_B, DF_MASK, DF_MATCH, DF_INTCTL, DF_PULSE, DF_VECTOR };
static uint8_t io_read_normal(X1 *x, uint16_t port);
static void io_write_normal(X1 *x, uint16_t port, uint8_t v);
static void dma_write(X1 *x, uint8_t b)
{
    X1Dma *d = &x->dma;
    if (d->fpos < d->nfollow) {                              /* 앞서 예고된 값 바이트 */
        switch (d->follow[d->fpos++]) {
        case DF_A_LO: d->a_addr = (uint16_t)((d->a_addr & 0xFF00) | b); break;
        case DF_A_HI: d->a_addr = (uint16_t)((d->a_addr & 0x00FF) | b << 8); break;
        case DF_LEN_LO: d->len = (uint16_t)((d->len & 0xFF00) | b); break;
        case DF_LEN_HI: d->len = (uint16_t)((d->len & 0x00FF) | b << 8); break;
        case DF_B_LO: d->b_addr = (uint16_t)((d->b_addr & 0xFF00) | b); break;
        case DF_B_HI: d->b_addr = (uint16_t)((d->b_addr & 0x00FF) | b << 8); break;
        case DF_VECTOR: d->vec = b; break;
        case DF_READMASK: d->rd_mask = b; d->rd_pos = 0; break;   /* 0.13.7: 읽기 마스크 */
        case DF_INTCTL:                                      /* 인터럽트 제어: D1 블록 끝, D5 상태가 벡터를 바꿈, D3 펄스 제어 바이트, D4 벡터 바이트가 따라옴 */
            d->int_end = (uint8_t)((b >> 1) & 1); d->int_sav = (uint8_t)((b >> 5) & 1);
            if (b & 0x08) d->follow[d->nfollow++] = DF_PULSE;
            if (b & 0x10) d->follow[d->nfollow++] = DF_VECTOR;
            break;
        default: break;                                      /* 타이밍·마스크·일치 값은 쓰지 않음 */
        }
        return;
    }
    d->nfollow = d->fpos = 0;
    if (!(b & 0x80)) {
        if (b & 3) {                                         /* WR0: 방향·전송 방식, A 주소·길이 */
            d->dir_a_to_b = (uint8_t)((b >> 2) & 1);
            if (b & 0x08) d->follow[d->nfollow++] = DF_A_LO;
            if (b & 0x10) d->follow[d->nfollow++] = DF_A_HI;
            if (b & 0x20) d->follow[d->nfollow++] = DF_LEN_LO;
            if (b & 0x40) d->follow[d->nfollow++] = DF_LEN_HI;
        } else if ((b & 7) == 4) {                           /* WR1: 포트 A 설정 */
            d->a_io = (uint8_t)((b >> 3) & 1); d->a_mode = (uint8_t)(((b >> 4) & 3) > 1 ? 2 : ((b >> 4) & 3));
            if (b & 0x40) d->follow[d->nfollow++] = DF_TIMING_A;
        } else if ((b & 7) == 0) {                           /* WR2: 포트 B 설정 */
            d->b_io = (uint8_t)((b >> 3) & 1); d->b_mode = (uint8_t)(((b >> 4) & 3) > 1 ? 2 : ((b >> 4) & 3));
            if (b & 0x40) d->follow[d->nfollow++] = DF_TIMING_B;
        }
        return;
    }
    if ((b & 3) == 0) {                                      /* WR3: 마스크·일치 */
        d->int_en = (uint8_t)((b >> 5) & 1);                 /* D5 = 인터럽트 허용 */
        if (b & 0x08) d->follow[d->nfollow++] = DF_MASK;
        if (b & 0x10) d->follow[d->nfollow++] = DF_MATCH;
    } else if ((b & 3) == 1) {                               /* WR4: 포트 B 주소 */
        if (b & 0x04) d->follow[d->nfollow++] = DF_B_LO;
        if (b & 0x08) d->follow[d->nfollow++] = DF_B_HI;
        if (b & 0x10) d->follow[d->nfollow++] = DF_INTCTL;
    } else if ((b & 7) == 2) {                               /* WR5: 준비 신호·자동 재시작 (쓰지 않음) */
    } else if ((b & 3) == 3) {                               /* WR6: 명령 */
        switch (b) {
        case 0x83: d->enabled = 0; break;                    /* DMA 끔 */
        case 0x87: d->enabled = 1; break;                    /* DMA 켬 */
        case 0xCF: d->a_cur = d->a_addr; d->b_cur = d->b_addr; d->cnt = 0; break;   /* LOAD (바이트 카운터를 0 으로) */
        case 0xC3: d->enabled = 0; x->irq_pend &= (uint16_t)~irq_bit[5]; break;   /* 리셋 (인터럽트 대기도 지움) */
        case 0xAB: d->int_en = 1; break;                     /* 인터럽트 허용 (WR3 D5 가 아니라 이 명령으로 켜는 게임: skugyokd 등) */
        case 0xAF: d->int_en = 0; x->irq_pend &= (uint16_t)~irq_bit[5]; break;    /* 인터럽트 금지 */
        case 0x8B: x->irq_pend &= (uint16_t)~irq_bit[5]; break;   /* 상태 바이트 재초기화: 인터럽트 대기를 지움 (turbo IPL 은 DI 로 DMA 를 쓰고 이걸로 정리) */
        case 0xBB: d->follow[d->nfollow++] = DF_READMASK; break;   /* 읽기 마스크 지정: 다음 바이트가 마스크 (레지스터가 아님) */
        case 0xA7: d->rd_pos = 0; break;                     /* 읽기 순서를 처음부터 */
        case 0xD3: break;                                    /* 계속 */
        default: break;
        }
    }
}
static int dma_ready(const X1 *x, const X1Dma *d)           /* RDY: FDC 데이터 레지스터와 오갈 때는 FDC 의 DRQ */
{
    uint16_t io_addr = d->a_io ? d->a_cur : (d->b_io ? d->b_cur : 0);
    if (io_addr == 0x0FD0) return x->sasi_phase >= 2;                              /* SASI: REQ 가 서 있는 단계(명령·데이터·상태·메시지)에서 준비 — turbo IPL 은 명령 바이트도 DMA 로 보냄 */
    if ((io_addr & 0xFFF8) == 0x0FF8 && (io_addr & 7) == 3) {
        if (x->cpu.cycles < x->fdc_ready) return 0;
        return d->dir_a_to_b == (d->a_io ? 1 : 0) ? (x->fdc_mode == 1 || x->fdc_mode == 3) : (x->fdc_mode == 2);
    }
    return 1;
}
static void dma_run(X1 *x)
{
    X1Dma *d = &x->dma;
    int n = 0;
    while (d->enabled && n < 1024 && dma_ready(x, d)) {
        uint8_t v;
        if (d->dir_a_to_b) {
            v = d->a_io ? io_read_normal(x, d->a_cur) : cb_mem_read(x, d->a_cur);
            if (d->b_io) io_write_normal(x, d->b_cur, v); else cb_mem_write(x, d->b_cur, v);
        } else {
            v = d->b_io ? io_read_normal(x, d->b_cur) : cb_mem_read(x, d->b_cur);
            if (d->a_io) io_write_normal(x, d->a_cur, v); else cb_mem_write(x, d->a_cur, v);
        }
        if (d->a_mode == 1) d->a_cur++; else if (d->a_mode == 0) d->a_cur--;
        if (d->b_mode == 1) d->b_cur++; else if (d->b_mode == 0) d->b_cur--;
        n++;
        {   /* 블록 길이가 N(≠0)이면 N + 1 바이트를 옮기고 끝(+ 블록 끝 인터럽트). **길이 0 은 개수로 끝나지 않음**: CPU 가 끌 때까지 RDY(FDC DRQ)가 있는 동안 계속 (MAME 도 같음) */
            int fin = d->len && d->cnt == d->len;
            d->cnt++;
            if (fin) { d->enabled = 0; if (d->int_en && d->int_end) x->irq_pend |= irq_bit[5]; break; }
        }
        x->cpu.extra += 4;                                   /* 버스를 쓰는 시간 (대략) */
    }
}

/* ------------------------------------------------------------------ 메모리·I/O 콜백 */
static uint8_t cb_mem_read(void *ctx, uint16_t a)
{
    X1 *x = (X1 *)ctx;
    if (!(x->ex_bank & 0x10) && a < EXBANK_TOP) return (x->ex_bank & 15) ? x->exram[(x->ex_bank & 15) - 1][a] : x->ram[a];   /* turbo 확장 뱅크: 64 KB 통째로 (MAME x1turbo_mem_r) */
    if (a < 0x8000 && x->ram_bank == 0) { if (a >= 0x1000 && !(x->roms_loaded & 8)) x->ipl_miss = 1; return x->ipl[a]; }
    return x->ram[a];
}
static void cb_mem_write(void *ctx, uint16_t a, uint8_t v)
{
    X1 *x = (X1 *)ctx;
    if (!(x->ex_bank & 0x10) && a < EXBANK_TOP && (x->ex_bank & 15)) x->exram[(x->ex_bank & 15) - 1][a] = v;
    else x->ram[a] = v;
    if (x->on_mem_write) x->on_mem_write(x->on_mem_user, a, v, x->cpu.pc);
}
/* ---- 한자 ROM 포트 (turbo): 0E80/0E81 = 주소 래치 하위/상위, 0E82 bit0 0→1 = 확정, 0E80/0E81 읽기 = 왼쪽/오른쪽 바이트 (MAME x1.cpp kanji_r/w·jis_convert 와 같음) */
static uint16_t kanji_jis(int a)
{
    if (a >= 0x0E00 && a <= 0x0E9F) return (uint16_t)((0x0E0 + (((a - 0x0E00) & 0xFF) >> 3)) << 4);      /* 숫자 */
    if (a >= 0x0F00 && a <= 0x109F) return (uint16_t)((0x4C0 + (((a - 0x0F00) & 0x1FF) >> 3)) << 4);      /* 소문자 */
    if (a >= 0x1100 && a <= 0x129F) return (uint16_t)((0x2C0 + (((a - 0x1100) & 0x1FF) >> 3)) << 4);      /* 대문자 */
    if (a >= 0x0100 && a <= 0x01FF) return (uint16_t)((0x040 + (((a - 0x0100) & 0xFF) >> 3)) << 4);       /* 문장 부호 */
    if (a >= 0x0500 && a <= 0x06FF) return (uint16_t)((0x240 + (((a - 0x0500) & 0x1FF) >> 3)) << 4);      /* 수학 기호 */
    if (a >= 0x0300 && a <= 0x04FF) return (uint16_t)((0x440 + (((a - 0x0300) & 0x1FF) >> 3)) << 4);      /* 괄호 */
    return 0;
}
static uint8_t kanji_read(X1 *x, int off)
{
    uint8_t v = x->kanji[(kanji_jis(x->kanji_addr & 0xFFF0) + off * 0x10 + (x->kanji_addr & 0xF)) & 0x1FFFF];
    if (off == 1) x->kanji_latch++;
    return v;
}
static void kanji_write(X1 *x, int off, uint8_t v)
{
    if (off == 0) x->kanji_latch = (uint16_t)((x->kanji_latch & 0xFF00) | v);
    else if (off == 1) x->kanji_latch = (uint16_t)((x->kanji_latch & 0x00FF) | (v << 8));
    else if (off == 2) { if (!(x->kanji_eksel & 1) && (v & 1)) x->kanji_addr = x->kanji_latch; x->kanji_eksel = v & 1; }
}
/* ---- SASI 하드디스크 (turbo): 폴링 드라이버(LD-hdd sasi_poll.asm)와 eX1 sasi.cpp 의 규칙.
 * 0FD0 데이터, 0FD1 쓰기=선택 해제·읽기=상태(bit0 REQ 1 BSY 2 I/O 3 C/D 4 MSG), 0FD2 버스 리셋, 0FD3 쓰기=선택(ID 비트마스크, 선택 시작) */
enum { SP_FREE = 0, SP_SELWAIT, SP_CMD, SP_DIN, SP_DOUT, SP_STATUS, SP_MSG };
static uint8_t sasi_status(const X1 *x)
{
    switch (x->sasi_phase) {
    case SP_SELWAIT: return 0x02;                          /* BSY (선택 응답) */
    case SP_CMD:     return 0x0B;                          /* C/D BSY REQ */
    case SP_DIN:     return 0x07;                          /* I/O BSY REQ */
    case SP_DOUT:    return 0x03;                          /* BSY REQ */
    case SP_STATUS:  return 0x0F;
    case SP_MSG:     return 0x1F;
    default:         return 0x00;
    }
}
static int sasi_drive(const X1 *x) { return (x->sasi_id * 2 + ((x->sasi_cmd[1] >> 5) & 1)) & 3; }
static int hd_xfer(X1 *x, int d, uint32_t lba, uint8_t *buf, int write)      /* 섹터(256바이트) 한 개: 메모리 이미지 또는 콜백 */
{
    if (d < 0 || d > 3 || lba >= x->hd_secs[d]) return -1;
    if (x->hd_mem[d]) { if (write) { memcpy(x->hd_mem[d] + (size_t)lba * 256, buf, 256); x->hd_dirty = 1; } else memcpy(buf, x->hd_mem[d] + (size_t)lba * 256, 256); return 0; }
    if (!x->hd_io) return -1;
    if (write) x->hd_dirty = 1;
    return x->hd_io(x->hd_user, d, lba, buf, write);
}
static void sasi_finish(X1 *x, uint8_t status, uint8_t sense) { x->sasi_stat = status; x->sasi_sense = sense; x->sasi_phase = SP_STATUS; }
static void sasi_exec(X1 *x)                               /* 명령 6바이트가 모임 */
{
    int d = sasi_drive(x);
    uint32_t lba = ((uint32_t)(x->sasi_cmd[1] & 0x1F) << 16) | ((uint32_t)x->sasi_cmd[2] << 8) | x->sasi_cmd[3];
    uint32_t nb = x->sasi_cmd[4] ? x->sasi_cmd[4] : 256;   /* 길이 0 = 256 섹터 */
    uint32_t cap = x->hd_secs[d];
    int op = x->sasi_cmd[0];
    x->sasi_lun = (uint8_t)((x->sasi_cmd[1] >> 5) & 7);
    if (op == 0x03) {                                      /* 요청 센스: 4바이트, 읽고 나면 센스 코드 지움 */
        x->sasi_tmp[0] = x->sasi_sense; x->sasi_tmp[1] = (uint8_t)((x->sasi_lun << 5) | ((cap ? (cap - 1) >> 16 : 0) & 0x1F));
        x->sasi_tmp[2] = (uint8_t)(cap ? (cap - 1) >> 8 : 0); x->sasi_tmp[3] = (uint8_t)(cap ? cap - 1 : 0);
        x->sasi_tmp_n = 4; x->sasi_tmp_i = 0; x->sasi_left = 4; x->sasi_pos = 0xFFFFFFFFu; x->sasi_sense = 0; x->sasi_phase = SP_DIN; return;
    }
    if (!cap) { sasi_finish(x, 0x02, 0x04); return; }      /* 드라이브 없음: 확인 필요(준비 안 됨) */
    if (op == 0x08 || op == 0x0A) {
        if (lba + nb > cap) { sasi_finish(x, 0x02, 0x21); return; }   /* 잘못된 블록 주소 */
        x->sasi_pos = lba; x->sasi_left = nb * 256u; x->sasi_bi = op == 0x08 ? 256 : 0; x->sasi_phase = op == 0x08 ? SP_DIN : SP_DOUT; return;
    }
    if (op == 0x0C) { x->sasi_tmp_n = 10; x->sasi_tmp_i = 0; x->sasi_left = 10; x->sasi_pos = 0xFFFFFFFEu; x->sasi_phase = SP_DOUT; return; }   /* 드라이브 파라미터: 10바이트 받음 */
    sasi_finish(x, 0x00, 0x00);                            /* 00 TUR·01 되감기·04 포맷·0B 탐색·그 밖: 성공 */
}
static uint8_t sasi_read(X1 *x, int reg)
{
    if (reg == 1) return sasi_status(x);
    if (reg != 0) return 0xFF;
    if (x->sasi_phase == SP_DIN) {
        uint8_t v;
        if (x->sasi_pos == 0xFFFFFFFFu) v = x->sasi_tmp[x->sasi_tmp_i++];
        else {
            if (x->sasi_bi >= 256) { if (hd_xfer(x, sasi_drive(x), x->sasi_pos, x->sasi_buf, 0)) memset(x->sasi_buf, 0, 256); x->sasi_pos++; x->sasi_bi = 0; }
            v = x->sasi_buf[x->sasi_bi++];
        }
        if (--x->sasi_left == 0) x->sasi_phase = SP_STATUS;
        return v;
    }
    if (x->sasi_phase == SP_STATUS) { x->sasi_phase = SP_MSG; return x->sasi_stat; }
    if (x->sasi_phase == SP_MSG) { x->sasi_phase = SP_FREE; return 0x00; }
    return 0xFF;
}
static void sasi_write(X1 *x, int reg, uint8_t v)
{
    if (reg == 2) { x->sasi_phase = SP_FREE; return; }       /* 버스 리셋 */
    if (reg == 1) {                                         /* 선택 해제: 응답했으면 명령 단계로 */
        if (x->sasi_phase == SP_SELWAIT) { x->sasi_phase = SP_CMD; x->sasi_cmd_n = 0; }
        return;
    }
    if (reg == 3 || (reg == 0 && x->sasi_phase == SP_FREE)) {   /* 선택 시작: v = 대상 ID 비트마스크 */
        if (x->sasi_phase != SP_FREE) return;
        for (int id = 0; id < 2; id++)
            if ((v & (1u << id)) && (x->hd_secs[id * 2] || x->hd_secs[id * 2 + 1])) { x->sasi_id = (uint8_t)id; x->sasi_stat = 0; x->sasi_phase = SP_SELWAIT; return; }
        return;                                             /* 아무도 응답 안 함 → BSY 안 섬(시간 초과) */
    }
    if (reg != 0) return;
    if (x->sasi_phase == SP_CMD) {
        x->sasi_cmd[x->sasi_cmd_n++ & 15] = v;
        if (x->sasi_cmd_n >= 6) sasi_exec(x);
    } else if (x->sasi_phase == SP_DOUT) {
        if (x->sasi_pos == 0xFFFFFFFEu) { x->sasi_tmp[x->sasi_tmp_i++ & 15] = v; }      /* SPECIFY 파라미터는 버림 */
        else {
            x->sasi_buf[x->sasi_bi++] = v;
            if (x->sasi_bi >= 256) { hd_xfer(x, sasi_drive(x), x->sasi_pos, x->sasi_buf, 1); x->sasi_pos++; x->sasi_bi = 0; }
        }
        if (--x->sasi_left == 0) sasi_finish(x, 0x00, 0x00);
    }
}
int x1_hd_insert(X1 *x, int drive, uint8_t *data, uint32_t len)
{
    if (drive < 0 || drive > 3) return 0;
    if (len >= 512 && !memcmp(data + len - 512, "conectix", 8)) len -= 512;      /* 고정 VHD: 꼬리 512바이트 */
    x->hd_mem[drive] = len >= 256 ? data : 0; x->hd_secs[drive] = len >= 256 ? len / 256u : 0;
    x->sasi_phase = SP_FREE;
    return len >= 256 || !data;
}
void x1_hd_attach(X1 *x, int drive, uint32_t secs256, int (*io)(void *, int, uint32_t, uint8_t *, int), void *user)
{
    if (drive < 0 || drive > 3) return;
    x->hd_mem[drive] = 0; x->hd_secs[drive] = secs256; x->hd_io = io; x->hd_user = user;
    x->sasi_phase = SP_FREE;
}
/* DMA 주소 카운터를 읽을 때 보이는 값. 길이를 정한 블록은 다음 주소(alpha: 읽은 값을 그대로 다음 원본으로 씀), 길이 0(DRQ 가 끝날 때까지) 블록은 마지막으로 옮긴 주소
 * (legkage: 읽은 값 + 1 을 다음 버퍼로 씀). 두 게임이 모두 맞는 쪽으로 정함 — 실제 칩의 동작을 문서로 확인한 것은 아님 */
static uint16_t dma_cnt_addr(const X1Dma *d, uint16_t cur, uint8_t mode)
{
    if (d->len == 0 && d->cnt) return (uint16_t)(mode == 1 ? cur - 1 : mode == 0 ? cur + 1 : cur);
    return cur;
}
static uint8_t io_read_normal(X1 *x, uint16_t port)
{
    if (x->model == X1_MODEL_TURBO && (port & 0xFFFC) == 0x0FD0) return sasi_read(x, port & 3);
    if ((port & 0xFFF8) == 0x0FF8) return fdc_read(x, port & 7);
    if (port >= 0x2000) return vram_read(x, port);
    switch (port >> 8) {
    case 0x07:                                               /* turbo FM 보드: 0700·0701 YM2151, 0704~0707 CTC (MAME x1turbo) */
        if (x->model != X1_MODEL_TURBO || !x->fm_present) return 0;
        if ((port & 0xFE) == 0x00) {
            fm_init(x);
            return OPM_Read(&x->opm, 1);                     /* 0.13.1: 0700·0701 어느 쪽을 읽어도 상태 레지스터(bit7 = busy). 전에는 0700 의 bit7 을 1 로 고정해서 busy 를 0700 에서 기다리는 게임(ReBirth)이 영원히 기다렸음 */
        }
        if ((port & 0xFC) == 0x04) return ctc_read(x, 4 + (port & 3));
        return 0;
    case 0x0B: return x->model == X1_MODEL_TURBO ? (uint8_t)(x->ex_bank & 0x3F) : 0;
    case 0x0E:
        if (port == 0x0E03) {                                /* ROM 카드 읽기 (MAME rom_r) */
            if (!x->cart) return 0;
            uint32_t a = (uint32_t)x->cart_idx[0] << 16 | (uint32_t)x->cart_idx[1] << 8 | x->cart_idx[2];
            return a < x->cart_len ? x->cart[a] : 0xFF;
        }
        return x->model == X1_MODEL_TURBO && (port & 0xFE) == 0x80 ? kanji_read(x, port & 1) : 0;
    case 0x14: case 0x15: case 0x16: case 0x17: return pcg_read(x, port);
    case 0x19: return sub_read(x);
    case 0x1A: return ppi_read(x, port & 3);
    case 0x1B: return psg_data_read(x);
    case 0x1F:
        if ((port & 0xFC) == 0xA0 || (port & 0xFC) == 0xA8) return ctc_read(x, port & 3);
        if (x->model == X1_MODEL_TURBO && (port & 0xFF) == 0xF0) return x->dip;        /* turbo DIP 스위치: bit0 인터레이스, bit1~3 자동 부팅 장치(0 5" 2D … 7 SASI 하드, MAME 와 같음) */
        if (x->model == X1_MODEL_TURBO && (port & 0xF0) == 0x80) {                    /* DMA 읽기: 마스크로 고른 항목을 차례로 (상태 → 바이트 카운터 → A 주소 → B 주소), 마스크를 안 정했으면 상태만 */
            X1Dma *d = &x->dma;
            uint8_t st = (uint8_t)(d->enabled ? 0x38 : 0x3B);
            uint8_t m = d->rd_mask & 0x7F;
            if (!m || m == 1) return st;
            for (int k = 0; k < 7; k++) {                                              /* rd_pos 다음 비트부터 찾음 */
                int bit = (d->rd_pos + k) % 7;
                if (!(m & (1 << bit))) continue;
                d->rd_pos = (uint8_t)((bit + 1) % 7);
                switch (bit) {
                case 0: return st;
                case 1: return (uint8_t)(d->cnt & 0xFF);
                case 2: return (uint8_t)(d->cnt >> 8);
                case 3: return (uint8_t)(dma_cnt_addr(d, d->a_cur, d->a_mode) & 0xFF);
                case 4: return (uint8_t)(dma_cnt_addr(d, d->a_cur, d->a_mode) >> 8);
                case 5: return (uint8_t)(dma_cnt_addr(d, d->b_cur, d->b_mode) & 0xFF);
                default: return (uint8_t)(dma_cnt_addr(d, d->b_cur, d->b_mode) >> 8);
                }
            }
            return st;
        }
        return 0;
    default: return 0;
    }
}
static uint8_t cb_io_read(void *ctx, uint16_t port)
{   /* (읽기: 확장 쓰기 모드 해제 + 훅) */
    X1 *x = (X1 *)ctx;
    x->ex_io = 0;                                           /* 어떤 I/O 읽기든 확장 쓰기 모드 해제 */
    uint8_t v = io_read_normal(x, port);
    if (x->on_io) x->on_io(x->on_io_user, 0, port, v);
    return v;
}
static void io_write_normal(X1 *x, uint16_t port, uint8_t v)
{
    if (x->model == X1_MODEL_TURBO && (port & 0xFFFC) == 0x0FD0) { sasi_write(x, port & 3, v); return; }
    if ((port & 0xFFF8) == 0x0FF8) { fdc_write(x, port & 7, v); return; }
    if (port >= 0x2000) { vram_write(x, port, v); return; }
    switch (port >> 8) {
    case 0x07:
        if (x->model != X1_MODEL_TURBO || !x->fm_present) break;
        if ((port & 0xFE) == 0x00) { fm_init(x); OPM_Write(&x->opm, port & 1, v); }
        else if ((port & 0xFC) == 0x04) ctc_write(x, 4 + (port & 3), v);
        break;
    case 0x0B: if (x->model == X1_MODEL_TURBO) x->ex_bank = v & 0x3F; break;      /* BMCS(bit4, 0 = 확장 뱅크 사용)·BMNO(bit0~3) */
    case 0x0E:
        if (port >= 0x0E00 && port <= 0x0E02) x->cart_idx[port - 0x0E00] = v;     /* ROM 카드 주소 (MAME rom_w) */
        else if (x->model == X1_MODEL_TURBO && (port & 0xFC) == 0x80) kanji_write(x, port & 3, v);
        break;
    case 0x10: x->pal[0] = v; break;
    case 0x11: x->pal[1] = v; break;
    case 0x12: x->pal[2] = v; break;
    case 0x13: x->pri = v; break;
    case 0x14: case 0x15: case 0x16: case 0x17: pcg_write(x, port, v); break;
    case 0x18:
        if (port == 0x1800) x->crtc_idx = v & 31;
        else if (port == 0x1801) { x->crtc[x->crtc_idx & 31] = v; if (x->crtc_idx == 0 || x->crtc_idx == 4 || x->crtc_idx == 5 || x->crtc_idx == 9) timing_update(x); }
        break;
    case 0x19: sub_write(x, v); break;
    case 0x1A: ppi_write(x, port & 3, v); break;
    case 0x1B: psg_data_write(x, v); break;
    case 0x1C: x->psg_sel = v & 15; break;
    case 0x1D: x->ram_bank = 0; break;
    case 0x1E: x->ram_bank = 0x10; break;
    case 0x1F:
        if ((port & 0xFC) == 0xA0 || (port & 0xFC) == 0xA8) ctc_write(x, port & 3, v);
        else if (x->model == X1_MODEL_TURBO && (port & 0xF0) == 0xD0) x->scrn = v;
        else if (x->model == X1_MODEL_TURBO && (port & 0xF0) == 0x80) dma_write(x, v);     /* Z80 DMA */
        break;
    default: break;
    }
}
static void cb_io_write(void *ctx, uint16_t port, uint8_t v)
{
    X1 *x = (X1 *)ctx;
    if (x->on_io) x->on_io(x->on_io_user, 1, port, v);
    if (x->ex_io) { ex_gfx_write(x, port, v); return; }
    io_write_normal(x, port, v);
}

/* ------------------------------------------------------------------ 카세트 재생 (.tap) */
uint64_t x1_tape_bits(const X1 *x) { return x->tape && x->tape_len > x->tape_off ? (uint64_t)(x->tape_len - x->tape_off) * 8u : 0; }
void x1_tape_set_cap(X1 *x, uint32_t cap) { x->tape_cap = x->tape ? cap : 0; }
int x1_tape_insert(X1 *x, const uint8_t *data, uint32_t len)
{
    x->tape_cap = x->tape_dirty = 0;
    x->tape = 0; x->tape_len = x->tape_off = x->tape_rate = 0; x->tape_pos = x->tape_acc = 0; x->tape_in = 0;
    x->cmt_motor = 0;
    if (!data || len < 8) return data ? 0 : 1;
    uint32_t rate, off;
    if (len >= 0x28 && !memcmp(data, "TAPE", 4)) { rate = le32(data + 0x1C); off = 0x28; }
    else { rate = le32(data); off = 4; }
    if (rate < 1000 || rate > 48000) return 0;
    x->tape = data; x->tape_len = len; x->tape_off = off; x->tape_rate = rate;
    return 1;
}
void x1_tape_set_pos(X1 *x, uint64_t s)
{
    uint64_t n = x1_tape_bits(x);
    x->tape_pos = s < n ? s : n;
    x->tape_acc = 0;
}
/* ---- 파형 정규화 (x1_tape_regen) ---- */
typedef struct { const uint8_t *d; uint64_t n, pos; uint32_t rate; int have; int bit; double us; int pk_have, pk_bit; double pk_us; } RunRd;
static int rr_raw(RunRd *r, int *bit, double *us)
{
    if (r->pk_have) { r->pk_have = 0; *bit = r->pk_bit; *us = r->pk_us; return 1; }
    if (r->pos >= r->n) return 0;
    int b = (r->d[r->pos >> 3] >> (7 - (int)(r->pos & 7))) & 1;
    uint64_t k = 0;
    while (r->pos < r->n && ((r->d[r->pos >> 3] >> (7 - (int)(r->pos & 7))) & 1) == b) { r->pos++; k++; }
    *bit = b; *us = (double)k * 1e6 / r->rate;
    return 1;
}
static void rr_unget(RunRd *r, int bit, double us) { r->pk_have = 1; r->pk_bit = bit; r->pk_us = us; }
static int rr_clean(RunRd *r, int *bit, double *us)       /* 40 µs 보다 짧은 잡음 펄스는 앞뒤 구간에 합침 */
{
    int a; double au;
    if (!rr_raw(r, &a, &au)) return 0;
    for (;;) {
        int b; double bu;
        if (!rr_raw(r, &b, &bu)) break;
        if (bu >= 40.0) { rr_unget(r, b, bu); break; }
        int c; double cu;
        if (rr_raw(r, &c, &cu)) {
            if (c == a) { au += bu + cu; continue; }
            rr_unget(r, c, cu);
        }
        au += bu;
    }
    *bit = a; *us = au;
    return 1;
}
uint32_t x1_tape_regen(uint8_t *data, uint32_t len)
{
    uint32_t rate, off;
    if (len >= 0x28 && !memcmp(data, "TAPE", 4)) { rate = le32(data + 0x1C); off = 0x28; }
    else if (len > 8) { rate = le32(data); off = 4; }
    else return len;
    if (rate <= 8000 || rate > 48000) return len;
    RunRd r = { data + off, (uint64_t)(len - off) * 8u, 0, rate, 0, 0, 0, 0, 0, 0 };
    uint64_t wp = 0;                                         /* 쓴 샘플 수 (8000 Hz) */
    uint8_t *out = data + off;
    int ok = 1;
#define PUTBIT(v) do { uint64_t _i = wp++; if ((_i >> 3) >= (r.pos >> 3) || (_i >> 3) >= (uint64_t)(len - off)) { ok = 0; } \
                       else if (ok) { if (v) out[_i >> 3] |= (uint8_t)(0x80 >> (_i & 7)); else out[_i >> 3] &= (uint8_t)~(0x80 >> (_i & 7)); } } while (0)
    /* 한 비트 = 높음 w + 낮음 w (같은 폭: 0 ≈ 125 µs, 1 ≈ 250 µs). 짝을 한 칸 어긋나게 지으면 폭이 섞이므로, 무음이 아닌 구간마다 짝의 두 폭이 더 비슷한 쪽으로 정렬을 고름 */
    enum { QN = 96, WIN = 64 };
    double q[QN]; int qh = 0, qn = 0, since = 1 << 30;
    int dummy_bit;
    for (;;) {
        while (qn < QN) { double u; if (!rr_clean(&r, &dummy_bit, &u)) break; q[(qh + qn) % QN] = u; qn++; }
        if (!qn || !ok) break;
        double u0 = q[qh];
        if (u0 > 1500.0) {                                   /* 무음·긴 구간: 시간에 비례해 낮음으로 */
            uint64_t k = (uint64_t)(u0 * 8000.0 / 1e6);
            for (uint64_t i = 0; i < k && ok; i++) PUTBIT(0);
            qh = (qh + 1) % QN; qn--; since = 1 << 30;
            continue;
        }
        if (since >= 32) {                                   /* 정렬 점검: 앞쪽 WIN 개 (무음 전까지) */
            int n = 0; while (n < WIN && n < qn && q[(qh + n) % QN] <= 1500.0) n++;
            if (n >= 8) {
                double s0 = 0, s1 = 0;
                for (int i = 0; i + 1 < n; i++) { double d = q[(qh + i) % QN] - q[(qh + i + 1) % QN]; if (d < 0) d = -d; if (i & 1) s1 += d; else s0 += d; }
                if (s1 < s0 * 0.8) { qh = (qh + 1) % QN; qn--; since = 0; continue; }   /* 홀수 정렬이 더 맞음: 반 펄스를 건너뜀 */
            }
            since = 0;
        }
        if (qn < 2) break;
        double u1 = q[(qh + 1) % QN];
        int bit;
        if (u1 > 1500.0) { bit = u0 > 190.0; qh = (qh + 1) % QN; qn--; }           /* 뒤가 긴 무음이면 앞 펄스 하나로 */
        else { bit = (u0 + u1) * 0.5 > 190.0; qh = (qh + 2) % QN; qn -= 2; }
        PUTBIT(0); if (bit) PUTBIT(0);                       /* 한 비트 = 낮음 w + 높음 w (낮음이 먼저: bat.tap 에서 낮음 뒤 높음의 폭이 늘 같음) */
        PUTBIT(1); if (bit) PUTBIT(1);
        since++;
    }
#undef PUTBIT
    if (!ok) return len;                                     /* 안전장치: 읽는 위치를 앞질렀으면 포기 (이론상 일어나지 않음) */
    uint32_t nbytes = (uint32_t)((wp + 7) >> 3);
    if (nbytes < 16) return len;
    for (uint64_t i = wp; i < (uint64_t)nbytes * 8u; i++) out[i >> 3] &= (uint8_t)~(0x80 >> (i & 7));
    if (off == 0x28) { data[0x1C] = 8000 & 255; data[0x1D] = 8000 >> 8; data[0x1E] = data[0x1F] = 0; data[0x20] = (uint8_t)wp; data[0x21] = (uint8_t)(wp >> 8); data[0x22] = (uint8_t)(wp >> 16); data[0x23] = (uint8_t)(wp >> 24); }
    else { data[0] = 8000 & 255; data[1] = 8000 >> 8; data[2] = data[3] = 0; }
    return off + nbytes;
}

static void tape_advance(X1 *x, int cycles)
{
    if (!x->tape) { x->tape_in = 0; return; }
    uint64_t n = x1_tape_bits(x);
    int cmd = x->cmt_cmd;
    if (x->cmt_motor && cmd == 0x0A) {                      /* 녹음: 샘플 속도마다 포트 C bit0 을 기록 */
        x->tape_acc += (uint64_t)cycles * x->tape_rate;
        uint64_t s = x->tape_acc / X1_CPU_HZ; x->tape_acc %= X1_CPU_HZ;
        while (s--) {
            uint32_t bi = x->tape_off + (uint32_t)(x->tape_pos >> 3);
            if (bi >= x->tape_cap) { x->tape_in = 0; return; }              /* 가득 참: 버림 */
            uint8_t *d = (uint8_t *)x->tape;
            while (x->tape_len <= bi) d[x->tape_len++] = 0;
            uint8_t m = (uint8_t)(0x80u >> (x->tape_pos & 7));
            if (x->io_sys & 1) d[bi] |= m; else d[bi] &= (uint8_t)~m;
            x->tape_dirty = 1;
            x->tape_pos++;
        }
        x->tape_in = 0;
        return;
    }
    if (x->cmt_motor) {                                     /* 재생: 샘플 속도로 */
        x->tape_acc += (uint64_t)cycles * x->tape_rate;
        x->tape_pos += x->tape_acc / X1_CPU_HZ; x->tape_acc %= X1_CPU_HZ;
        if (x->tape_pos > n) x->tape_pos = n;
    } else if (cmd >= 3 && cmd <= 6) {                      /* 감기: 16 배속 (MAME 는 16 Hz 마다 1 초) */
        x->tape_acc += (uint64_t)cycles * x->tape_rate * 16u;
        uint64_t s = x->tape_acc / X1_CPU_HZ; x->tape_acc %= X1_CPU_HZ;
        if (cmd == 3 || cmd == 5) { x->tape_pos += s; if (x->tape_pos >= n) { x->tape_pos = n; x->cmt_cmd = 1; } }
        else { if (x->tape_pos <= s) { x->tape_pos = 0; x->cmt_cmd = 1; } else x->tape_pos -= s; }
    }
    if (x->cmt_motor && x->tape_pos < n) {
        uint64_t i = x->tape_pos;
        x->tape_in = (x->tape[x->tape_off + (uint32_t)(i >> 3)] >> (7 - (int)(i & 7))) & 1;
    } else x->tape_in = 0;
}

/* ------------------------------------------------------------------ 공개 */
void x1_init(X1 *x, int model)
{
    memset(x, 0, sizeof *x);
    x->fm_present = 1;                                      /* turbo FM 보드는 꽂혀 있음 (끄려면 x1_set_fm) */
    x->dip = 0x01;                                          /* DIP: 인터레이스 켬, 자동 부팅 장치 = 5" 2D */
    x->model = (uint8_t)model;
    memset(x->ipl, 0xFF, sizeof x->ipl);
    z80_init(&x->cpu);
    x->cpu.ctx = x;
    x->cpu.mem_read = cb_mem_read;
    x->cpu.mem_write = cb_mem_write;
    x->cpu.io_read = cb_io_read;
    x->cpu.io_write = cb_io_write;
    x->cpu.m1_wait = 0;
    x->cpu.int_hold = 1;
    x1_set_time(x, 2026, 11, 19, 4, 12, 0, 0);
    x1_reset(x);
}

void x1_cart_insert(X1 *x, const uint8_t *data, uint32_t len)
{
    x->cart = data && len ? data : 0;
    x->cart_len = x->cart ? len : 0;
    x->cart_idx[0] = x->cart_idx[1] = x->cart_idx[2] = 0;
}
int x1_load_rom(X1 *x, int which, const uint8_t *data, size_t size)
{
    if (which == 0 && (size == 0x1000 || size == 0x8000)) { memset(x->ipl, 0xFF, sizeof x->ipl); memcpy(x->ipl, data, size); x->roms_loaded = (x->roms_loaded & ~8) | 1 | (size == 0x8000 ? 8 : 0); return 1; }
    if (which >= 3 && which <= 6 && size == 0x8000) {          /* 한자 ROM: MAME(x1.cpp init_x1_kanji)와 같은 풀기. raw 순서 kanji4·kanji2·kanji3·kanji1 = 앞 2048자의 왼·오른쪽, 뒤 2048자의 왼·오른쪽 */
        int right = (which == 3 || which == 4), second = (which == 3 || which == 5);
        for (int g = 0; g < 2048; g++)
            for (int i = 0; i < 16; i++) x->kanji[((second ? 2048 : 0) + g) * 32 + (right ? 16 : 0) + i] = data[g * 16 + i];
        x->roms_loaded |= 0x100 << (which - 3);
        return 1;
    }
    if (which == 1 && size == sizeof x->ank8) { memcpy(x->ank8, data, size); x->roms_loaded |= 2; return 1; }
    if (which == 2 && size == sizeof x->ank16) { memcpy(x->ank16, data, size); x->roms_loaded |= 4; return 1; }
    return 0;
}

void x1_reset(X1 *x)
{
    memset(x->ram, 0, sizeof x->ram);
    memset(x->avram, 0, sizeof x->avram); memset(x->tvram, 0, sizeof x->tvram); memset(x->kvram, 0, sizeof x->kvram);
    memset(x->gram, 0, sizeof x->gram); memset(x->pcg, 0, sizeof x->pcg);
    x->ram_bank = 0; x->ex_io = 0; x->ex_bank = 0x10;
    memset(x->crtc, 0, sizeof x->crtc); x->crtc_idx = 0;
    memset(x->pal, 0, sizeof x->pal); x->pri = 0; x->scrn = 0;
    x->ppi_ctrl = x->io_sys = x->io_switch = x->hres320 = 0; x->ppi_a = 0;
    x->psg_sel = 0; memset(x->psg_reg, 0, sizeof x->psg_reg);
    x->sub_cmd = 0; memset(x->sub_val, 0, sizeof x->sub_val); x->sub_len = x->sub_ptr = 0; x->sub_obf = 0x20; x->sub_ki = 0;
    x->key_vec = 0; x->key_code = 0; x->key_mod = 0; memset(x->gamekey, 0, sizeof x->gamekey);
    x->cmt_cmd = 0; x->cmt_test = 0; x->cmt_motor = 0; x->tape_in = 0; x->tape_acc = 0;
    memset(&x->dma, 0, sizeof x->dma);
    memset(x->ctc, 0, sizeof x->ctc); x->ctc_vec = 0; x->ctcy_vec = 0; x->irq_pend = 0; x->irq_cur = -1; x->fm_on = 0;
    x->fdc_trk = x->fdc_sec = x->fdc_cmd = x->fdc_data = x->fdc_stat = x->fdc_drv = x->fdc_side = x->fdc_motor = 0;
    memset(x->fdc_cyl, 0, sizeof x->fdc_cyl); x->fdc_n = x->fdc_i = x->fdc_mode = x->fdc_multi = 0; x->fdc_idx = 0; x->fdc_dir = 1; x->fdc_last = 0; x->fdc_busy_until = 0;
    x->frame_count = 0; x->frame_pos = 0;
    timing_update(x);
    z80_reset(&x->cpu);
    x->cpu.int_hold = 1;
    x->cpu.int_vec = 0xFF;
    psg_reset(&x->psg, x->cpu.cycles);
    psg_set_clock(&x->psg, X1_CPU_HZ);
}

/* 앞면 패널의 NMI 리셋 버튼: Z80 NMI 한 번 → 0066h (X1 전 기종에 있음). RAM·장치는 그대로 */
void x1_nmi_reset(X1 *x) { z80_nmi(&x->cpu); }

/* IPL 리셋 버튼 (X1F·turbo 부터): CPU 만 리셋하고 IPL ROM 을 0000h 에 다시 보이게 함 (MAME ipl_reset: RAM·화면·장치 상태는 그대로,
 * ram_bank = 0 / 확장 뱅크 해제). 처리 중이던 인터럽트 요청은 버림 */
void x1_ipl_reset(X1 *x)
{
    z80_reset(&x->cpu);
    x->cpu.int_hold = 1;
    x->cpu.int_vec = 0xFF;
    x->ram_bank = 0;
    x->ex_bank = 0x10;
    x->irq_pend = 0; x->irq_cur = -1;
}

int x1_step(X1 *x)
{
    int c = z80_step(&x->cpu);
    x->frame_pos += (uint32_t)c;
    ctc_advance(x, c);
    if (x->fm_on) fm_advance(x, c);
    tape_advance(x, c);
    if (x->dma.enabled) dma_run(x);
    if (x->frame_pos >= x->frame_len) { x->frame_pos -= x->frame_len; x->frame_count++; }
    irq_update(x);
    return c;
}

void x1_run_cycles(X1 *x, uint32_t cycles)
{
    uint64_t end = x->cpu.cycles + cycles;
    while (x->cpu.cycles < end) x1_step(x);
}

void x1_run_frame(X1 *x)
{
    uint64_t target = x->frame_count + 1;
    while (x->frame_count < target) x1_step(x);
}
