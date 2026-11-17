/* 만든이: KimTaeWoo */
/* x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
/* d88.c - 설명은 d88.h. D88 파일: 머리 0x2B0 바이트(이름·쓰기 방지·크기·트랙 위치표 164개 x 4) 뒤에 섹터마다
 *   16 바이트 머리(C,H,R,N, 섹터 수(2), 밀도, 삭제, 상태, 예약 5, 데이터 길이(2)) + 데이터 */
#include "d88.h"

#include <string.h>

int d88_to_raw(const uint8_t *in, uint32_t n, uint8_t *out, uint32_t cap, uint32_t *outn)
{
    enum { HDR = 0x2B0, TRACKS = 164, SEC = 256, SPT = 16 };
    if (n < HDR) return 0;
    int ntrk = 0;
    for (int pass = 0; pass < 2; pass++) {              /* 1차: 트랙 수 알아내고 검사, 2차: 복사 */
        if (pass == 1) {
            if (ntrk > 40 && (ntrk & 1)) ntrk++;
            if (ntrk <= 0 || (uint64_t)ntrk * SPT * SEC > cap) return 0;
            memset(out, 0, (size_t)ntrk * SPT * SEC);
        }
        for (int t = 0; t < TRACKS; t++) {
            const uint8_t *e = in + 0x20 + 4 * t;
            uint32_t p = (uint32_t)e[0] | (uint32_t)e[1] << 8 | (uint32_t)e[2] << 16 | (uint32_t)e[3] << 24;
            if (!p) continue;
            if (p < HDR || p > n || n - p < 16) return 0;
            uint32_t ns = (uint32_t)in[p + 4] | (uint32_t)in[p + 5] << 8;
            for (uint32_t k = 0; k < ns; k++) {
                if (p > n || n - p < 16) return 0;
                uint32_t len = (uint32_t)in[p + 14] | (uint32_t)in[p + 15] << 8;
                int r = in[p + 2];
                if (in[p + 3] != 1 || len != SEC || r < 1 || r > SPT || n - p - 16 < len) return 0;
                if (pass == 0) { if (t + 1 > ntrk) ntrk = t + 1; }
                else memcpy(out + ((size_t)t * SPT + (size_t)(r - 1)) * SEC, in + p + 16, SEC);
                p += 16 + len;
            }
        }
    }
    *outn = (uint32_t)ntrk * SPT * SEC;
    return 1;
}
