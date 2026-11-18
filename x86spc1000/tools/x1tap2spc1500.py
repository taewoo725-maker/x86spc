#!/usr/bin/env python3
"""X1 카세트 .tap -> SPC-1500 부팅 디스크(.dsk, 320KB 원시 섹터 순서).
.tap 을 x1tap2bin 으로 풀어서, 0x8000 에 올라가는 작은 시작 코드(램 선택 → 0번지로 복사 → JP 적재/실행주소)와 함께 부트 섹터에 싣는다.
사용: python x1tap2spc1500.py game.tap out.dsk"""
import struct, sys, os
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import x1tap2bin as T

def main():
    if len(sys.argv) == 2:                      # exe 위로 .tap 을 끌어다 놓으면 같은 이름의 .dsk 로
        sys.argv.append(os.path.splitext(sys.argv[1])[0] + '.dsk')
    if len(sys.argv) < 3:
        print(__doc__); return
    s = T.pulses(T.load_bits(sys.argv[1]))
    pil = list(T.find_pilots(s))
    hdr, _, _, _ = T.read_block(s, *pil[0], 128)
    size = hdr[0x12] | hdr[0x13] << 8
    load = hdr[0x14] | hdr[0x15] << 8
    exe = hdr[0x16] | hdr[0x17] << 8
    body, ok, cnt, chk = T.read_block(s, *pil[1], size)
    if not ok:
        raise SystemExit('본문 체크섬 불일치')
    body = bytearray(body)
    # 알려진 패치: 이 X1 코드는 '0번 면' 지우기에서 I/O 0000~3FFF 에 0 을 쓴다(X1 에선 무해, SPC-1500 에선 PSG/뱅크/FDC 를 건드림)
    if body[0xBFE:0xC02] == bytes([1, 0, 0, 0xF3]) and body[0xC02:0xC05] == bytes([0x11, 0x08, 0x19]):
        body[0xBFF], body[0xC00] = 0x00, 0x20
        print('패치: 화면 지우기 시작 포트 0000 -> 2000')
    body = bytes(body)
    BASE = 0x8000
    stub_len = 23
    src = BASE + stub_len
    stub = bytes([0xF3,                                  # di
                  0x31, 0xF0, 0xFF,                      # ld sp,FFF0
                  0x01, 0x00, 0x1E, 0xED, 0x79,          # ld bc,1E00 / out (c),a  (RAM 선택)
                  0x21]) + struct.pack('<H', src) + bytes([0x11]) + struct.pack('<H', load) \
         + bytes([0x01]) + struct.pack('<H', len(body)) + bytes([0xED, 0xB0, 0xC3]) + struct.pack('<H', exe)
    assert len(stub) == stub_len, len(stub)
    payload = stub + body
    img = bytearray([0xE5]) * (40 * 2 * 16 * 256)
    boot = bytearray(256)
    boot[0] = 1
    boot[0x0E:0x11] = b'SYS'
    struct.pack_into('<HHHH', boot, 0x12, len(payload), BASE, BASE, 0)
    struct.pack_into('<H', boot, 0x1E, 1)
    img[0:256] = boot
    img[256:256 + len(payload)] = payload
    open(sys.argv[2], 'wb').write(img)
    print('적재 %04X 실행 %04X 크기 %d -> %s' % (load, exe, len(body), sys.argv[2]))

if __name__ == '__main__':
    main()
