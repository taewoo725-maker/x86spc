/* 만든이: KimTaeWoo */
/* 도와준이: Lee.J.H */
/* x86spc - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/* spcvdp.c - SPC-1000 VDP-UNIT (TMS9928A 확장 카드). 설명은 spcvdp.h */
#include "spcvdp.h"

unsigned spcvdp_access_count;                                   /* 시험용: 카드 포트(C800/C801) 접근 횟수 (VDP 를 쓰는 프로그램을 가려냄) */
static uint8_t vu_rd(void *user, int mode)
{
    VDP *v = (VDP *)user;
    spcvdp_access_count++;
    return mode ? vdp_read_status(v) : vdp_read_data(v);
}

static void vu_wr(void *user, int mode, uint8_t val)
{
    VDP *v = (VDP *)user;
    spcvdp_access_count++;
    if (mode) vdp_write_ctrl(v, val); else vdp_write_data(v, val);
}

static void vu_tick(void *user, int what, int line)
{
    VDP *v = (VDP *)user;
    if (what == 0) { vdp_frame_start(v); return; }
    if (line < 256) { vdp_line_start(v, line); vdp_line_end(v, line); }
    if (line < VDP_H) vdp_render_line(v, line);
    if (line + 1 == v->lines) vdp_frame_end(v);                 /* 표시 영역 끝: F 플래그 (게임이 상태 레지스터를 읽어 기다림) */
}

void spcvdp_reset(VDP *v)
{
    vdp_reset(v);
    vdp_frame_start(v);
}

void spcvdp_attach(Spc *s, VDP *v)
{
    vdp_init(v, 0);                                             /* TMS9918A: VRAM 16 KB, 고정 팔레트 */
    spcvdp_reset(v);
    s->vdp_rd = vu_rd;
    s->vdp_wr = vu_wr;
    s->vdp_tick = vu_tick;
    s->vdp_user = v;
}
