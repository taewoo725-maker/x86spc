#!/usr/bin/env python3
# 만든이: KimTaeWoo
# x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE)
"""MSX 한자 ROM(KANJI.rom, JIS 제1수준 포함)에서 SPC-1500 에뮬레이터의 X1 한자 ROM 장치용 이미지(x1kanji.rom, 128 KB)를 만든다.
   MSX KANJI.rom : 글자 (hi, lo) 의 32바이트 칸 = 비한자(hi 20h~28h) (hi-20h)*96 + (lo-20h), 한자(hi 30h~) 400h + (hi-30h)*96 + (lo-20h). 칸 안은 8바이트 덩이 네 개 = 왼위·오른위·왼아래·오른아래
                  (글자판 그림으로 확인: 400h 에서 JIS 0x3021 '亜' 줄이 시작하고 줄마다 96칸)
   x1kanji.rom   : 칸 g 의 32바이트 = 왼쪽 8점 16줄 + 오른쪽 8점 16줄. 칸 번호 g: 비한자(hi 21h~28h) = 16 + (hi-21h)*96 + (lo-20h), 한자(hi 30h~4Fh) = 400h + (hi-30h)*96 + (lo-20h)
                  (X1 게임의 JIS → 주소 변환을 dome 의 0D39 루틴에서 읽어 정함. MAME x1.cpp 의 kanji_r 가 같은 칸 구조)
   사용: python msxkanji2x1.py KANJI.rom x1kanji.rom
   MSX ROM 은 사용자가 가진 것을 쓴다(저작권 자료라 저장소에 넣지 않음)."""
import sys


def convert(msx):
    need = (0x4F - 0x20 + 1) * 96 * 32
    if len(msx) < need:
        raise SystemExit('MSX KANJI.rom 이 너무 작습니다 (%d < %d): JIS 제1수준까지 든 판이 필요합니다' % (len(msx), need))
    out = bytearray(131072)
    n = 0
    for hi in list(range(0x21, 0x29)) + list(range(0x30, 0x50)):
        base = (16 + (hi - 0x21) * 96) if hi < 0x29 else (0x400 + (hi - 0x30) * 96)
        for lo in range(0x20, 0x80):
            if lo - 0x20 >= 96:
                break
            src = (((hi - 0x20) * 96 if hi < 0x29 else 0x400 + (hi - 0x30) * 96) + (lo - 0x20)) * 32      # MSX: 비한자는 (hi-20h)*96, 한자는 400h + (hi-30h)*96 (글자판 그림으로 확인)
            b = msx[src:src + 32]
            tl, tr, bl, br = b[0:8], b[8:16], b[16:24], b[24:32]
            g = base + (lo - 0x20)
            out[g * 32:g * 32 + 16] = tl + bl          # 왼쪽 열 16줄
            out[g * 32 + 16:g * 32 + 32] = tr + br     # 오른쪽 열 16줄
            n += 1
    return bytes(out), n


def main():
    if len(sys.argv) < 3:
        print(__doc__)
        return 1
    out, n = convert(open(sys.argv[1], 'rb').read())
    open(sys.argv[2], 'wb').write(out)
    print('%d 글자 -> %s (%d 바이트)' % (n, sys.argv[2], len(out)))
    return 0


if __name__ == '__main__':
    sys.exit(main())
