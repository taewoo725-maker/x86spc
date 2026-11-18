#!/usr/bin/env python3
"""X1 게임 디스크(.d88 / 원시 .2d, 256바이트x16섹터 표준 형식) -> SPC-1500 부팅 디스크(.dsk, 320KB 원시).
X1 IPL 부트 섹터 형식은 SPC-1500 과 같다(+0 = 01, +0E..10 = "SYS", +12 크기, +14 적재, +16 실행, +1E 시작 섹터).
SPC-1500 IPL 은 "SYS" 가 대문자여야 하므로 고치고, 흔한 X1 관용구를 SPC-1500 용으로 바꾼다:
  - 그래픽 지우기(8255 PC5 로 더블 액세스): PC5 가 이미 1 이면 0->1 에지가 없어 더블 액세스가 안 켜짐 -> 먼저 내렸다 올림
사용: python x1disk2spc1500.py game.d88|game.2d [out.dsk]"""
import os
import struct
import sys


def read_raw(path):
    d = open(path, 'rb').read()
    if path.lower().endswith('.d88'):
        offs = [struct.unpack_from('<I', d, 0x20 + 4 * i)[0] for i in range(164)]
        raw = bytearray(b'\xE5' * (80 * 16 * 256))
        n = 0
        for t, o in enumerate(offs):
            if not o:
                continue
            p = o
            secs = 0
            while p + 16 <= len(d):
                c, h, r, nn, ns, dens, dd, st = struct.unpack_from('<BBBBHBBB', d, p)
                ln = struct.unpack_from('<H', d, p + 14)[0]
                if ln != 256 or not 1 <= r <= 16 or t >= 80:
                    raise SystemExit('이 도구는 256바이트 x 16섹터 표준 디스크만 지원합니다 (트랙 %d R=%d 길이 %d)' % (t, r, ln))
                raw[(t * 16 + r - 1) * 256:(t * 16 + r) * 256] = d[p + 16:p + 16 + ln]
                p += 16 + ln
                secs += 1
                if secs >= ns:
                    break
            n = max(n, t + 1)
        return bytes(raw[:n * 16 * 256])
    if len(d) % 4096:
        raise SystemExit('원시 디스크 크기가 이상합니다: %d' % len(d))
    return d


def convert(src, dst):
    raw = bytearray(read_raw(src))
    log = []
    b = raw[:256]
    if b[0] != 1 or bytes(b[0x0E:0x11]).upper() != b'SYS':
        raise SystemExit('X1 부팅 디스크가 아닙니다 (부트 섹터 머리 %s)' % bytes(b[:0x20]).hex(' '))
    raw[0x0E:0x11] = b'SYS'
    size, load, exe, start = struct.unpack_from('<H', b, 0x12)[0], struct.unpack_from('<H', b, 0x14)[0], struct.unpack_from('<H', b, 0x16)[0], struct.unpack_from('<H', b, 0x1E)[0]
    log.append('부트: 이름 %r 적재 %04X 크기 %X 실행 %04X 시작 섹터 %d' % (bytes(b[1:0x0E]).decode('ascii', 'replace').strip(), load, size, exe, start))
    # 그래픽 지우기 관용구:  LD BC,1A03 / LD A,0B / OUT (C),A / DEC A / OUT (C),A   ->  ... LD A,0A / OUT / INC A / OUT
    pat = bytes([0x01, 0x03, 0x1A, 0x3E, 0x0B, 0xED, 0x79, 0x3D, 0xED, 0x79])
    new = bytes([0x01, 0x03, 0x1A, 0x3E, 0x0A, 0xED, 0x79, 0x3C, 0xED, 0x79])
    a, e = start * 256, start * 256 + size
    n = 0
    i = raw.find(pat, a, e)
    while i >= 0:
        raw[i:i + len(pat)] = new
        n += 1
        i = raw.find(pat, i + len(pat), e)
    if n:
        log.append('패치: 더블 액세스(그래픽 지우기) %d 곳' % n)
    open(dst, 'wb').write(bytes(raw))
    log.append('-> %s (%d 바이트)' % (dst, len(raw)))
    return log


def main():
    if len(sys.argv) < 2:
        print(__doc__)
        return 1
    src = sys.argv[1]
    dst = sys.argv[2] if len(sys.argv) > 2 else os.path.splitext(src)[0] + '_spc1500.dsk'
    for line in convert(src, dst):
        print(line)
    return 0


if __name__ == '__main__':
    sys.exit(main())
