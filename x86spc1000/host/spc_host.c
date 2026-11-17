/* 만든이: KimTaeWoo */
/* 도와준이: Lee.J.H */
/* x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/*
 * spc_host.c - 호스트 빌드 전용: 프로필 폴더에서 config.ini와 ROM 파일을 읽어 기계 구성
 */
#include "spc_host.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "../src/spcbridge.h"
/* SPC-1000: 프로필 폴더의 spcall.rom (+ MC6847.ROM 글꼴)으로 켠다. 폴더 이름에 SPC 가 들어 있으면 이 길 */
static int host_spc(SpcFront *m, const char *dir, char *err, size_t errlen)
{
    static uint8_t rom[32768 + 1], font[1024];
    char p[512]; size_t rn = 0, fn = 0;
    snprintf(p, sizeof p, "%s/spcall.rom", dir);
    FILE *f = fopen(p, "rb"); if (!f) { snprintf(err, errlen, "cannot open %s", p); return -1; }
    rn = fread(rom, 1, sizeof rom, f); fclose(f);
    snprintf(p, sizeof p, "%s/MC6847.ROM", dir);
    f = fopen(p, "rb"); if (f) { fn = fread(font, 1, sizeof font, f); fclose(f); }
    memset(m, 0, sizeof *m);
    if (!spcbridge_setup(m, rom, (uint32_t)rn, fn ? font : 0, (uint32_t)fn)) { snprintf(err, errlen, "bad SPC ROM"); return -1; }
    for (int c = 0; c < SPC_CH_N; c++) m->ch_vol[c] = spc_ch_info[c].def_vol;
    return 0;
}
int spc_host_init(SpcFront *m, const char *profile_dir, char *err, size_t errlen)
{
    return host_spc(m, profile_dir, err, errlen);   /* SPC-1000 만: 폴더의 spcall.rom 으로 켠다 */
}

void spc_host_free(SpcFront *m)
{
    (void)m;
}
