#!/usr/bin/env python3
"""X1 카세트 .tap(8000Hz 1비트 파형) -> 프로그램 바이너리.

X1 IPL ROM 의 카세트 로더(0x0564~0x0630)를 따라 만든 디코더.
 - 파형의 '높은 구간' 하나가 비트 하나: 길이 2샘플 이상 = 1, 1샘플 = 0
 - 블록 = 파일럿(0 을 N개, 1 을 N개; 헤더 N=40, 본문 N=20) + 시작펄스 1개 +
          (8비트(MSB 먼저) + 펄스 1개) x 바이트수 + 16비트 체크섬(1 인 비트 수, 상위 바이트 먼저)
 - 헤더 128바이트: +0 종류(01=기계어), +1.. 이름, +0x12 크기, +0x14 적재주소, +0x16 실행주소
사용: python x1tap2bin.py game.tap out.bin   (적재/실행 주소는 표준출력)
"""
import sys, itertools


def load_bits(path):
    """.tap(새 형식 'TAPE' / 옛 형식 = 앞 4바이트가 샘플레이트) 또는 .wav -> 8000Hz 1비트 샘플 목록"""
    d = open(path, 'rb').read()
    if d[:4] == b'RIFF':
        return wav_bits(d)
    if d[:4] == b'TAPE':
        rate = int.from_bytes(d[0x1c:0x20], 'little')
        data = d[0x28:]
    else:
        rate = int.from_bytes(d[0:4], 'little')
        data = d[4:]
    if rate != 8000:
        raise SystemExit('X1 .tap 이 아니거나 8000Hz 가 아닙니다: %d' % rate)
    return [(b >> (7 - i)) & 1 for b in data for i in range(8)]


def wav_bits(d):
    """PCM .wav -> 8000Hz 1비트 (0 기준, 작은 이력 폭)"""
    import struct
    fmt = None
    pos = 12
    data = b''
    while pos + 8 <= len(d):
        cid, sz = d[pos:pos + 4], struct.unpack_from('<I', d, pos + 4)[0]
        if cid == b'fmt ':
            fmt = struct.unpack_from('<HHIIHH', d, pos + 8)
        elif cid == b'data':
            data = d[pos + 8:pos + 8 + sz]
        pos += 8 + sz + (sz & 1)
    if not fmt or fmt[0] != 1:
        raise SystemExit('PCM .wav 만 지원합니다')
    _, ch, rate, _, ba, bits = fmt
    step = bits // 8
    n = len(data) // ba
    out = []
    lvl = 0
    thr = 0.05 * (1 << (bits - 1)) if bits > 8 else 6
    for k in range(int(n * 8000 / rate)):
        i = int(k * rate / 8000) * ba
        v = int.from_bytes(data[i:i + step], 'little', signed=(bits > 8))
        if bits == 8:
            v -= 128
        if v > thr:
            lvl = 1
        elif v < -thr:
            lvl = 0
        out.append(lvl)
    return out


def pulses(bits):
    """높은 구간 길이 -> 1/0 문자열"""
    out = []
    i, n = 0, len(bits)
    while i < n:
        if bits[i]:
            j = i
            while j < n and bits[j]:
                j += 1
            out.append('1' if j - i >= 2 else '0')
            i = j
        else:
            i += 1
    return ''.join(out)


def find_pilots(s):
    """(시작위치, 0 개수, 1 개수) 목록: 0 이 18개 이상 이어지고 바로 1 이 18개 이상"""
    res = []
    p = 0
    for k, grp in itertools.groupby(s):
        l = len(list(grp))
        res.append((k, p, l))
        p += l
    for a, b in zip(res, res[1:]):
        if a[0] == '0' and b[0] == '1' and a[2] >= 18 and b[2] >= 18:
            yield a[1], a[2], b[2]


def read_block(s, start, zeros, ones, nbytes):
    """파일럿 뒤의 데이터. 로더는 (N 개 1 + 1 + 1) 펄스를 소비한 뒤 바이트를 읽는다."""
    n = 40 if zeros >= 40 else 20          # 로더가 요구하는 파일럿 길이
    p = start + zeros + n + 2
    data = []
    for k in range(nbytes + 2):
        data.append(int(s[p + 9 * k:p + 9 * k + 8], 2))
    cnt = sum(bin(x).count('1') for x in data[:nbytes]) & 0xFFFF
    chk = data[nbytes] << 8 | data[nbytes + 1]
    return bytes(data[:nbytes]), cnt == chk, cnt, chk


def files(path):
    """테이프의 모든 파일: [(헤더 128바이트, 본문, 본문체크섬OK)]"""
    s = pulses(load_bits(path))
    pil = list(find_pilots(s))
    out = []
    i = 0
    while i + 1 < len(pil):
        hdr, _, _, _ = read_block(s, *pil[i], 128)
        size = hdr[0x12] | hdr[0x13] << 8
        body, ok, _, _ = read_block(s, *pil[i + 1], size)
        out.append((hdr, body, ok))
        i += 2
    return out


def main():
    if len(sys.argv) < 3:
        print(__doc__)
        return 1
    s = pulses(load_bits(sys.argv[1]))
    pil = list(find_pilots(s))
    if len(pil) < 2:
        raise SystemExit('파일럿을 찾지 못했습니다')
    hdr, ok, _, _ = read_block(s, *pil[0], 128)
    name = bytes(hdr[1:18]).decode('ascii', 'replace').strip()
    size = hdr[0x12] | hdr[0x13] << 8
    load = hdr[0x14] | hdr[0x15] << 8
    exe = hdr[0x16] | hdr[0x17] << 8
    print('헤더: 종류=%02X 이름=%r 크기=%d 적재=%04X 실행=%04X (헤더 체크섬 %s)' % (hdr[0], name, size, load, exe, 'OK' if ok else '확인 안 함'))
    body, ok2, cnt, chk = read_block(s, *pil[1], size)
    print('본문: %d 바이트, 체크섬 %s (%04X/%04X)' % (len(body), 'OK' if ok2 else '불일치', cnt, chk))
    open(sys.argv[2], 'wb').write(body)
    return 0 if ok2 else 2


if __name__ == '__main__':
    sys.exit(main())
