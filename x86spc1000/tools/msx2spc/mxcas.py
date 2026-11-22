#!/usr/bin/env python3
# 만든이: KimTaeWoo
# mxcas.py - MSX 카세트 이미지(.cas)에서 BLOAD 바이너리(헤더 FE 시작 끝 실행)를 꺼낸다. 사용: mxcas.py <.cas 또는 .zip> [출력 접두]
import sys, zipfile, struct, io
HDR = bytes.fromhex('1fa6debacc137d74')

def load(path):
    if path.lower().endswith('.zip'):
        z = zipfile.ZipFile(path)
        n = [x for x in z.namelist() if x.lower().endswith('.cas')][0]
        return z.read(n), n
    return open(path, 'rb').read(), path

def files(d):
    """CAS 블록 헤더(8바이트 경계, 1F A6 DE BA CC 13 7D 74) 로 나눈 뒤 파일 머리(10 ASCII, D0 BIN, EA BASIC)와 본문을 모은다"""
    pos = []; i = 0
    while True:
        i = d.find(HDR, i)
        if i < 0: break
        pos.append(i); i += 8
    blocks = [d[pos[k] + 8: (pos[k + 1] if k + 1 < len(pos) else len(d))] for k in range(len(pos))]
    out = []; cur = None
    for b in blocks:
        if len(b) >= 16 and b[:10] in (b'\xd0' * 10, b'\xd3' * 10, b'\xea' * 10):
            cur = {'type': b[0], 'name': b[10:16], 'data': b''}; out.append(cur)
        elif cur is not None:
            cur['data'] += b
    return out

def binary(f):
    d = f['data']
    if len(d) < 7 or d[0] != 0xFE: return None
    start, end, run = struct.unpack('<HHH', d[1:7])
    body = d[7:7 + (end - start + 1)]
    return start, end, run, body

if __name__ == '__main__':
    d, name = load(sys.argv[1])
    fs = files(d)
    print(name, len(d), '바이트,', len(fs), '파일')
    for k, f in enumerate(fs):
        b = binary(f) if f['type'] == 0xD0 else None
        print(' #%d 종류 %02X 이름 %r 크기 %d' % (k, f['type'], f['name'], len(f['data'])), end='')
        if b:
            print('  BLOAD %04X-%04X 실행 %04X (본문 %d)' % (b[0], b[1], b[2], len(b[3])))
            if len(sys.argv) > 2: open('%s_%d.bin' % (sys.argv[2], k), 'wb').write(b[3])
        else: print()
