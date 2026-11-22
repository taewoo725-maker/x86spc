/* 만든이: KimTaeWoo */
/* 도와준이: Lee.J.H */
/* x86spc - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/* media.c - 5.2.34: 미디어 종류 표 (media.h 설명). 확장자 목록은 4.0.34~5.2.33 fe.c dir_ok/wrong_kind 와 같음 */
#include "media.h"
#include "spcbridge.h"

const MediaKindInfo spc_media_kind[MK_N] = {
    [MK_ROM]   = { "rom",   "rom mx1 mx2 ri",          "bin", 1 },
    [MK_DISK]  = { "disk",  "dsk d88 di1 di2 360 720", "",    1 },   /* d88: SPC-1000 FDD 카드용 (src/d88.c). MSX 기종에서는 열면 읽기 실패 */
    [MK_HD]    = { "hd",    "dsk hdd ide hdi",         "",    0 },
    [MK_TAPE]  = { "tape",  "cas tap wav",                   "",    1 },
    [MK_BASIC] = { "basic", "txt asc bas",             "",    1 },
};

/* 기종별 디스크·카세트 확장자 (롬·하드·BASIC 은 기종과 상관없이 위 표 그대로).
 *   SPC-1000 : 카세트 cas tap wav / 디스크(FDD 카드) dsk d88
 *   SPC-1500 : 카세트 cas tap wav / 디스크(SD-1500A) dsk d88
 *   X1·turbo : 카세트 tap wav (X1 의 테이프 이미지는 .tap) / 디스크 d88 2d dsk */
static int cur_mach = -1;
static const struct { const char *disk, *tape; } mach_media[4] = {
    { "dsk d88",     "cas tap wav" },
    { "dsk d88",     "cas tap wav" },
    { "d88 2d dsk",  "tap wav" },
    { "d88 2d dsk",  "tap wav" },
};
void media_machine(int mach) { cur_mach = mach >= 0 && mach < 4 ? mach : -1; }
const char *media_exts(int kind)
{
    if (cur_mach >= 0) {
        if (kind == MK_DISK) return mach_media[cur_mach].disk;
        if (kind == MK_TAPE) return mach_media[cur_mach].tape;
    }
    return kind >= 0 && kind < MK_N ? spc_media_kind[kind].exts : "";
}

static int lc(int c) { return c >= 'A' && c <= 'Z' ? c + 32 : c; }

int media_ext_in(const char *list, const char *name)
{
    const char *dot = 0;
    if (!list || !name) return 0;
    for (const char *p = name; *p; p++) if (*p == '.') dot = p;
    if (!dot || !dot[1]) return 0;
    const char *e = dot + 1;
    for (const char *w = list; *w; ) {
        while (*w == ' ') w++;
        if (!*w) break;
        int i = 0;
        while (w[i] && w[i] != ' ' && e[i] && lc((unsigned char)e[i]) == w[i]) i++;
        if ((!w[i] || w[i] == ' ') && !e[i]) return 1;
        while (*w && *w != ' ') w++;
    }
    return 0;
}

#define MEDIA_ARC_EXTS "zip 7z arj pma lzh lha lzs"             /* 0.13.2: 파일 창에 보이는 압축 파일 (안을 들여다봄: zipx.c → arcx.c). 전에는 zip 만 보였음 */
int media_shows(int kind, const char *name, int no_zip)
{
    if (kind < 0 || kind >= MK_N) return 0;
    const MediaKindInfo *k = &spc_media_kind[kind];
    return media_ext_in(media_exts(kind), name) || (k->zip && !(no_zip && kind == MK_BASIC) && media_ext_in(MEDIA_ARC_EXTS, name));
}

int media_accepts(int kind, const char *name)
{
    if (kind < 0 || kind >= MK_N) return 0;
    const MediaKindInfo *k = &spc_media_kind[kind];
    if (kind == MK_BASIC) return 1;                             /* BASIC 글 창은 무엇이든 (글로 읽어 봄) */
    if (kind != MK_HD && media_ext_in(MEDIA_ARC_EXTS, name)) return 1;   /* zip 은 안을 보고 다시 고름 */
    return media_ext_in(media_exts(kind), name) || media_ext_in(k->extra, name);
}

int media_kind_guess(const char *name)
{
    static const int order[4] = { MK_ROM, MK_DISK, MK_HD, MK_TAPE };
    for (int i = 0; i < 4; i++) if (media_ext_in(media_exts(order[i]), name)) return order[i];
    return -1;
}

void spc_media_slots(const SpcFront *m, SpcMediaSlots *s)
{
    s->disk = (unsigned char)(m->spc_on && spcbridge_fdd_present(m) ? 2 : 0);  /* 디스크 카드(SD-725)가 있으면 드라이브 2대 */
    s->tape = 1;                                                              /* 카세트 단자 */
}