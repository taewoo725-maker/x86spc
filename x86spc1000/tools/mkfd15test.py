#!/usr/bin/env python3
# 만든이: KimTaeWoo
# x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE)
"""
mkfd15test.py - SPC-1500(SD-1500A) 부팅 시험 디스크 (320 KB, 40 실린더 x 2 면 x 16 섹터 x 256 바이트, 원시 섹터 순서).
IPL ROM 의 'F' 부팅 규약 (docs/08 §6.12): 논리 섹터 0 = 부트 섹터 — [0]=01, [0E..10]="SYS", [12]=읽을 바이트 수(2), [14]=적재 주소(2),
[16]=실행 주소(2), [1E]=시작 논리 섹터(2). 논리 섹터 n = 파일 오프셋 n*256 (트랙 = 실린더*2+면, 트랙당 16섹터).
적재되는 프로그램은 텍스트 화면(I/O 0x3000~)에 "FDD BOOT OK" 를 쓰고 멈춘다.
사용법: mkfd15test.py out.dsk
"""
import struct, sys

LOAD = 0x2000
msg = b"FDD BOOT OK\0"
code = bytes([0x01, 0x00, 0x30,                       # ld bc,3000h
              0x21, 0, 0,                             # ld hl,msg (아래서 채움)
              0x7E, 0xB7, 0x28, 0x06, 0xED, 0x79,     # loop: ld a,(hl) / or a / jr z,done / out (c),a
              0x23, 0x03, 0x18, 0xF6,                 # inc hl / inc bc / jr loop
              0x18, 0xFE])                            # done: jr $
code = bytearray(code)
struct.pack_into("<H", code, 4, LOAD + len(code))
payload = bytes(code) + msg

img = bytearray([0xE5]) * (40 * 2 * 16 * 256)
boot = bytearray(256)
boot[0] = 1
boot[0x0E:0x11] = b"SYS"
struct.pack_into("<HHHH", boot, 0x12, len(payload), LOAD, LOAD, 0)
struct.pack_into("<H", boot, 0x1E, 1)
img[0:256] = boot
img[256:256 + len(payload)] = payload
open(sys.argv[1], "wb").write(img)
print("wrote", sys.argv[1], len(img))
