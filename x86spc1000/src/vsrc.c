/* 만든이: KimTaeWoo */
/* 도와준이: Lee.J.H */
/* x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/* vsrc.c - 5.2.19: 화면 소스 표 (vsrc.h) */
#include "vsrc.h"
#include "spcbridge15.h"
#include "x1bridge.h"
#include "x1bridge.h"

static int vdp_present(const SpcFront *m) { (void)m; return 1; }
static int s15_present(const SpcFront *m) { (void)m; return s15b_on() || x1b_on(); }      /* 640x400 RGB 줄 그리기: SPC-1500 과 X1 이 같은 경로 */
static int v9_present(const SpcFront *m) { (void)m; return 0; }
static int v2_present(const SpcFront *m) { (void)m; return 0; }
static int v2_active(const SpcFront *m) { (void)m; return 0; }
static int v9_active(const SpcFront *m) { (void)m; return 0; }

const VSrcInfo spc_vsrc[VSRC_N] = {
    [VSRC_VDP]   = { "VDP",   "MSX (VDP)",       vdp_present, vdp_present, 0, 0 },
    [VSRC_V9990] = { "V9990", "V9990 (Gfx9000)", v9_present,  v9_active,   0, 1 },
    [VSRC_V9968] = { "V9968", "V9968 (cartridge)", v2_present, v2_active, 0, 1 },
    [VSRC_SPC1500] = { "SPC1500", "SPC-1500 (MC6845)", s15_present, s15_present, 1, 9 },   /* 있으면 늘 이쪽 (자동 선택 우선순위 9) */
};

int spc_vsrc_pick(const SpcFront *m, int pref)
{
    if (pref >= 0 && pref < VSRC_N && spc_vsrc[pref].present(m)) return pref;
    int best = VSRC_VDP;
    for (int i = 0; i < VSRC_N; i++)
        if (spc_vsrc[i].present(m) && spc_vsrc[i].active(m) && spc_vsrc[i].prio > spc_vsrc[best].prio) best = i;
    return best;
}
