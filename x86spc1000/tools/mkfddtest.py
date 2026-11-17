#!/usr/bin/env python3
# 만든이: KimTaeWoo
# x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE)
"""FDD 쓰기·읽기 시험 디스크(320 KB raw) 만들기.
   사용법: mkfddtest.py out.dsk [tests/fdd/fddtest.bin]
   - 트랙 0·면 0·섹터 1 = 시험 프로그램(fddtest.asm, 256바이트로 채움).
   - 나머지는 섹터마다 다른 바탕 무늬 — 쓴 범위 밖이 망가졌는지 알아내기 위함.
   - 시험기: build/spcfddw (host/spc_fddwrite.c). 부팅 메뉴에서 C 로 부팅하면 화면 3번째 줄에 결과 글자(P 통과).
"""
import os
import sys

SIZE = 327680            # 40 실린더 x 2 면 x 16 섹터 x 256 바이트


def background(i):
    return (i * 131 + (i >> 8) * 7 + 1) & 0xFF


def build(boot):
    if len(boot) > 256:
        sys.exit('boot sector too large: %d' % len(boot))
    img = bytearray(background(i) for i in range(SIZE))
    img[0:256] = boot.ljust(256, b'\0')
    return img


if __name__ == '__main__':
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    here = os.path.dirname(os.path.abspath(__file__))
    binp = sys.argv[2] if len(sys.argv) > 2 else os.path.join(here, '..', 'tests', 'fdd', 'fddtest.bin')
    with open(binp, 'rb') as f:
        boot = f.read()
    with open(sys.argv[1], 'wb') as f:
        f.write(build(boot))
    print('wrote %s (%d bytes, boot code %d bytes)' % (sys.argv[1], SIZE, len(boot)))
