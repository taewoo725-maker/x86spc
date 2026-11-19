#!/usr/bin/env python3
# 만든이: KimTaeWoo
# x86spc - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE)
"""X1 turbo 시험용 부팅 하드디스크 이미지 만들기 (LSX-Dodgers HDD 부팅, ld-hddboot/ldhdd_boot.asm 과 같은 구조).
   사용법: mkx1hd.py MKLDHD.d88 out.hdf [MB | base.img]
   base.img(MBR 파티션 + FAT 가 이미 있는 평면 이미지)를 주면 그 내용은 그대로 두고 앞부분의 IPL·LD 만 덮어씀(파티션 표 0x1BE~0x1FF 는 base 것을 유지).
   MKLDHD.d88 (LSX-Dodgers 디스크, FAT12 512바이트 섹터) 안의 LD.BIN 을 꺼내 IPL 머리 + 이동 코드 뒤에 붙인 평면 이미지(256바이트 섹터).
   LSX-Dodgers·LD-hdd 는 사용자가 따로 받은 자료이며 이 도구가 저장소에 넣지는 않는다."""
import struct
import sys


def d88_sectors(path):
    b = open(path, 'rb').read()
    offs = [struct.unpack('<I', b[0x20 + 4 * i:0x24 + 4 * i])[0] for i in range(164)]
    secs = {}
    for t, o in enumerate(offs):
        if not o:
            continue
        p = o
        c, h, r, n, ns = struct.unpack('<BBBBH', b[p:p + 6])
        for _ in range(ns):
            c, h, r, n, ns2, den, dd, st, dl = struct.unpack('<BBBBHBBB5xH', b[p:p + 16])
            secs[(c, h, r)] = b[p + 16:p + 16 + dl]
            p += 16 + dl
    return secs


def read_fat12_file(path, want):
    secs = d88_sectors(path)
    spt, heads = 9, 2

    def lsec(n):                                            # 논리 섹터 → (실린더, 면, 레코드 1~9)
        c, rem = divmod(n, spt * heads)
        h, r = divmod(rem, spt)
        return secs[(c, h, r + 1)]
    boot = lsec(0)
    bps = struct.unpack('<H', boot[11:13])[0]; spc = boot[13]; rsv = struct.unpack('<H', boot[14:16])[0]; nfat = boot[16]
    nroot = struct.unpack('<H', boot[17:19])[0]; spf = struct.unpack('<H', boot[22:24])[0]
    fat = b''.join(lsec(rsv + i) for i in range(spf))
    root_start = rsv + nfat * spf
    root_secs = (nroot * 32 + bps - 1) // bps
    root = b''.join(lsec(root_start + i) for i in range(root_secs))
    data_start = root_start + root_secs
    for i in range(0, len(root), 32):
        e = root[i:i + 32]
        if e[:11] == (want.upper().split('.')[0].ljust(8) + want.upper().split('.')[1].ljust(3)).encode():
            cl = struct.unpack('<H', e[26:28])[0]; size = struct.unpack('<I', e[28:32])[0]
            out = b''
            while 2 <= cl < 0xFF8:
                for s in range(spc):
                    out += lsec(data_start + (cl - 2) * spc + s)
                v = struct.unpack('<H', fat[cl * 3 // 2:cl * 3 // 2 + 2])[0]
                cl = (v >> 4) if cl & 1 else (v & 0xFFF)
            return out[:size]
    raise SystemExit('LD.BIN 을 못 찾음')


def ipl_sector(ld_bin):
    ipl_top = 0x0000
    ld_img = 0x0200
    ipl_size = 0xF000
    entry = 0x0021
    fcb = bytes([0x01]) + b'LSX-DodgersHD' + b'Sys' + bytes([0x20]) + struct.pack('<HHH', ipl_size, ipl_top, entry) + bytes(5) + bytes(3)
    assert len(fcb) == 32
    code = bytes([
        0x00,                                               # 0020 B_PT1FD0
        0xF3,                                               # di
        0x31, 0x00, 0x00,                                   # ld sp,0
        0xD9,                                               # exx
        0x2A, ld_img + 5 & 0xFF, ld_img + 5 >> 8,           # ld hl,(LD_H_ENTRY)
        0xD9,                                               # exx
        0xED, 0x5B, ld_img + 1 & 0xFF, ld_img + 1 >> 8,     # ld de,(LD_H_TOP)
        0x2A, ld_img + 3 & 0xFF, ld_img + 3 >> 8,           # ld hl,(LD_H_END)
        0xB7,                                               # or a
        0xED, 0x52,                                         # sbc hl,de
        0x4D, 0x44,                                         # ld c,l / ld b,h
        0x21, ld_img + 7 & 0xFF, ld_img + 7 >> 8,           # ld hl,LD_DATA_TOP
        0x09,                                               # add hl,bc
        0xEB, 0x09, 0xEB,                                   # ex de,hl / add hl,bc / ex de,hl
        0x1B, 0x2B,                                         # dec de / dec hl
        0xED, 0xB8,                                         # lddr
        0xD9,                                               # exx
        0xE9,                                               # jp (hl)
    ])
    img = bytearray(ld_img + len(ld_bin))
    img[:32] = fcb
    img[32:32 + len(code)] = code
    img[ld_img:ld_img + len(ld_bin)] = ld_bin
    return bytes(img)


def main():
    if len(sys.argv) < 3:
        raise SystemExit(__doc__)
    ld = read_fat12_file(sys.argv[1], 'LD.BIN')
    ipl = ipl_sector(ld)
    arg = sys.argv[3] if len(sys.argv) > 3 else '10'
    if arg.isdigit():
        total = int(arg) * 1024 * 1024
        if len(ipl) > total:
            raise SystemExit('이미지가 너무 작음')
        img = bytearray(total)
        img[:len(ipl)] = ipl
    else:
        img = bytearray(open(arg, 'rb').read())
        if len(ipl) > 0x1BE and len(ipl) > 64 * 512:
            raise SystemExit('IPL 이 너무 큼')
        pt = bytes(img[0x1BE:0x200])
        img[:len(ipl)] = ipl
        img[0x1BE:0x200] = pt                                # 파티션 표는 base 것
    open(sys.argv[2], 'wb').write(img)
    print('LD.BIN %d 바이트, 이미지 %d 바이트 → %s' % (len(ld), len(img), sys.argv[2]))


if __name__ == '__main__':
    main()
