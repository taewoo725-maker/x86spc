#!/usr/bin/env python3
# 만든이: KimTaeWoo
# 7z 읽기 시험용 파일 만들기: 방법 Copy·LZMA·LZMA2, 비고체 1 폴더에 파일 둘 (+ 빈 파일 하나) → build/szt/*.7z
import lzma, struct, sys, os, zlib

def num(n):
    return bytes([0xFF]) + struct.pack('<Q', n)          # 항상 9 바이트 꼴(읽기 시험에 충분)

def build(method, files):
    data = b''.join(c for _, c in files if c)
    if method == 'copy':
        packed, coder = data, b'\x01\x00'               # 00 = Copy
    elif method == 'lzma':
        f = [{'id': lzma.FILTER_LZMA1, 'dict_size': 1 << 16, 'lc': 3, 'lp': 0, 'pb': 2}]
        packed = lzma.compress(data, format=lzma.FORMAT_RAW, filters=f)
        props = bytes([(2 * 5 + 0) * 9 + 3]) + struct.pack('<I', 1 << 16)
        coder = bytes([0x23, 3, 1, 1, 5]) + props
    else:
        f = [{'id': lzma.FILTER_LZMA2, 'dict_size': 1 << 16}]
        packed = lzma.compress(data, format=lzma.FORMAT_RAW, filters=f)
        coder = bytes([0x21, 0x21, 1, 0x10 - 0x10 + 0x0C])   # 사전 크기 코드 12 (64 KB 이상)
    nonempty = [(n, c) for n, c in files if c]
    h = bytearray(b'\x01')                                # Header
    h += b'\x04\x06' + num(0) + b'\x01' + b'\x09' + num(len(packed)) + b'\x00'   # MainStreamsInfo, PackInfo
    h += b'\x07\x0B\x01\x00' + b'\x01' + coder + b'\x0C' + num(len(data)) + b'\x0A\x01' + struct.pack('<I', zlib.crc32(data)) + b'\x00'
    h += b'\x08\x0D' + num(len(nonempty))                   # SubStreamsInfo: 폴더 하나에 파일 여럿
    if len(nonempty) > 1:                                   # 스트림이 하나면 크기·CRC 는 폴더 것을 씀(7-Zip 도 생략)
        h += b'\x09' + b''.join(num(len(c)) for _, c in nonempty[:-1])
        h += b'\x0A\x01' + b''.join(struct.pack('<I', zlib.crc32(c)) for _, c in nonempty)
    h += b'\x00\x00'
    # FilesInfo
    h += b'\x05' + num(len(files))
    empty = bytes(1 if not c else 0 for _, c in files)
    ev = bytearray((len(files) + 7) // 8)
    for i, b in enumerate(empty):
        if b: ev[i // 8] |= 0x80 >> (i % 8)
    h += b'\x0E' + num(len(ev)) + bytes(ev)
    if any(empty):
        h += b'\x0F' + num(1) + b'\x80'                    # 빈 스트림은 모두 빈 파일(폴더 아님)
    names = b'\x00' + b''.join(n.encode('utf-16le') + b'\x00\x00' for n, _ in files)
    h += b'\x11' + num(len(names)) + names
    h += b'\x00\x00'
    body = packed
    nh = bytes(h)
    sh = struct.pack('<QQI', len(body), len(nh), zlib.crc32(nh))
    return b'7z\xBC\xAF\x27\x1C\x00\x04' + struct.pack('<I', zlib.crc32(sh)) + sh + body + nh

if __name__ == '__main__':
    out = sys.argv[1] if len(sys.argv) > 1 else 'build/szt'
    os.makedirs(out, exist_ok=True)
    import random
    random.seed(7)
    a = (b'SPC-1000 7z test line\r\n' * 300) + bytes(random.randrange(256) for _ in range(500))
    b = bytes(range(256)) * 40
    for m in ('copy', 'lzma', 'lzma2'):
        open(f'{out}/{m}.7z', 'wb').write(build(m, [('a.txt', a), ('empty.bin', b''), ('sub.d88', b)]))
    open(f'{out}/one.7z', 'wb').write(build('lzma2', [('only.d88', a + b)]))
    print('ok')
