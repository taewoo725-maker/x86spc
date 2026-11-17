#!/usr/bin/env python3
# 만든이: KimTaeWoo
# x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE)
"""
mkcpmdisk.py - SPC-1000 용 CP/M 2.2 디스크 이미지(320 KB, 40트랙×2면×16섹터×256바이트) 만들기.
meesokim/spc1000 의 CP/M 이식(cpm/ 폴더)이 쓰는 모양(cpmtools 'sd725'):
  seclen 256, 트랙(=cyl*2+head) 80, 트랙당 16섹터, 블록 2048, 디렉터리 128개, 시스템 트랙 3, 스큐 없음.
  섹터 1 = 부트 로더(CB00h 에서 실행), 섹터 2~34 = CCP+BDOS+BIOS (CC00h 부터 33섹터, 로더가 읽어 감).
사용법: mkcpmdisk.py out.dsk --boot boot.bin --cpm cpm22.bin --bios bios.bin [파일.com ...]
  cpm22.bin 은 앞 0x1600 바이트(CCP+BDOS), bios.bin 은 앞 0xB00 바이트만 디스크에 넣음.
"""
import argparse, os, sys

SEC, SPT, TRACKS, BOOTTRK, BLK, NDIR = 256, 16, 80, 3, 2048, 128
SYS_SECTS = 33

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("out"); ap.add_argument("--boot", required=True)
    ap.add_argument("--cpm", required=True); ap.add_argument("--bios", required=True)
    ap.add_argument("files", nargs="*")
    a = ap.parse_intermixed_args()
    total = TRACKS * SPT * SEC
    img = bytearray([0xE5]) * total
    boot = open(a.boot, "rb").read(); cpm = open(a.cpm, "rb").read()[:0x1600]; bios = open(a.bios, "rb").read()
    if len(boot) > SEC: sys.exit("부트 로더가 256바이트보다 큼")
    sysimg = cpm.ljust(0x1600, b"\0") + bios[: SYS_SECTS * SEC - 0x1600]
    sysimg = sysimg.ljust(SYS_SECTS * SEC, b"\0")
    img[0:SEC] = boot.ljust(SEC, b"\0")
    img[SEC:SEC + len(sysimg)] = sysimg
    for o in range(SEC + len(sysimg), BOOTTRK * SPT * SEC): img[o] = 0xE5   # 남은 시스템 트랙
    dirbase = BOOTTRK * SPT * SEC
    dir_blocks = NDIR * 32 // BLK
    nblocks = (total - dirbase) // BLK
    nxt, ent = dir_blocks, 0
    for path in a.files:
        data = open(path, "rb").read()
        base = os.path.basename(path).upper()
        name, _, ext = base.partition(".")
        nm = name[:8].ljust(8).encode() + ext[:3].ljust(3).encode()
        recs = (len(data) + 127) // 128
        data = data.ljust(recs * 128, b"\x1a")
        nb = (len(data) + BLK - 1) // BLK
        if nxt + nb > nblocks: sys.exit("디스크가 가득 참: " + base)
        blocks = list(range(nxt, nxt + nb)); nxt += nb
        for i, b in enumerate(blocks):
            o = dirbase + b * BLK
            img[o:o + BLK] = data[i * BLK:(i + 1) * BLK].ljust(BLK, b"\x1a")
        for ex in range((len(blocks) + 7) // 8 or 1):                 # 블록 번호 1바이트 → 확장 하나에 8블록(=16 KB), 레코드 128
            if ent >= NDIR: sys.exit("디렉터리가 가득 참")
            bl = blocks[ex * 8:(ex + 1) * 8]
            rc = min(128, recs - ex * 128)
            e = bytes([0]) + nm + bytes([ex & 31, 0, ex >> 5, rc]) + bytes(bl).ljust(16, b"\0")
            o = dirbase + ent * 32
            img[o:o + 32] = e; ent += 1
    open(a.out, "wb").write(img)
    print("%s: %d 파일, %d/%d 블록 사용" % (a.out, len(a.files), nxt - dir_blocks, nblocks - dir_blocks))

main()
