/* 만든이: KimTaeWoo */
/* 도와준이: Lee.J.H */
/* x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/* status.c - 5.2.37: 상태 아이콘 선언 (status.h 설명). 값은 5.2.36 까지 fe.c read_leds 와 같음 */
#include "status.h"
#include "media.h"
#include "psg.h"
#include <string.h>

const SpcStatusDecl spc_status_decl[MS_N] = {
    [MS_CAPS]  = { "CAPS",  "CAPS",  0,        "CAPS"  },
    [MS_KANA]  = { "KANA",  "KANA",  "HANGUL", "KANA"  },
    [MS_FDD1]  = { "FDD1",  "FDD",   0,        "FDD1"  },
    [MS_FDD2]  = { "FDD2",  "FDD",   0,        "FDD2"  },
    [MS_CAS]   = { "CAS",   "CAS",   0,        "CAS"   },
    [MS_HD]    = { "HD",    "HD",    0,        "HD"    },
    [MS_SLOT1] = { "SLOT1", "CART",  0,        "SLOT1" },
    [MS_SLOT2] = { "SLOT2", "CART",  0,        "SLOT2" },
    [MS_SLOT3] = { "SLOT3", "CART",  0,        "SLOT3" },
    [MS_SLOT4] = { "SLOT4", "CART",  0,        "SLOT4" },
    [MS_SLOT5] = { "SLOT5", "CART",  0,        "SLOT5" },
    [MS_CPU]   = { "CPU",   "Z80",   "R800",   "CPU"   },
    [MS_V9990] = { "V9990", "V9990", 0,        "V9990" },
    [MS_NET]   = { "NET",   "NET",   0,        "NET"   },     /* 네트워크 카드. 연결됐나(주소를 받았나)는 호스트가 아는 것이라 fe 가 더함 */
};

void spc_status(SpcFront *m, uint8_t st[MS_N], uint8_t alt[MS_N])
{
    memset(st, 0, MS_N); memset(alt, 0, MS_N);
    if (m->spc_on) {                                                    /* x86spc1000: SPC-1000 에는 카세트와 CPU 만 있음 (CAPS·한글 표시등·드라이브·슬롯·V9990·네트워크 없음) */
        for (int k = 0; k < MS_N; k++) st[k] = SS_NONE;
        st[MS_CAPS] = SS_OFF; st[MS_KANA] = SS_OFF;
        st[MS_FDD1] = SS_OFF; st[MS_FDD2] = SS_OFF;                     /* 디스크 드라이브 A·B (컨트롤러 에뮬레이션은 아직 — 표시등만) */
        st[MS_CAS] = !m->tape ? SS_OFF : m->tape_motor ? SS_BUSY : SS_ON;
        st[MS_CPU] = SS_ON;
        return;
    }
    for (int k = 0; k < MS_N; k++) st[k] = SS_NONE;                     /* SPC 가 아니면 (MSX 는 없음) 표시 없음 */
}
