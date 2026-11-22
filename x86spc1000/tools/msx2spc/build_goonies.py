#!/usr/bin/env python3
# 만든이: KimTaeWoo
# build_goonies.py - MSX1 롬 "The Goonies"(Konami 32 KB 카트리지)를 SPC-1000 + VDP-UNIT 용 테이프(.tap)로 (0.13.7, 첫 번째 이식)
#   사용: build_goonies.py <goonies.rom> <출력.tap>
#   롬을 4000~BFFF 에 그대로 두고, 대체 BIOS(shim.asm → shim.bin)를 0000 에 붙이고, VRAM 으로 쓰는 반복문 두 곳만 shim 의 빠른 루틴 호출로 바꾼다.
#   테이프는 BASIC 의 LOAD 로 읽는다: 첫 블록(기계어 3 바이트 JP 13D6 + 헤더 안의 부트 코드)이 나머지 블록 3 개를 읽어 올리고 시작한다
#   (MSX→SPC 이식판 TwinBee·Gunfright 가 쓰는 방식과 같음: 부트 코드가 ROM 의 테이프 루틴 0027(헤더 블록)·002A(데이터 블록)를 부른다).
import sys, os, struct, subprocess

HERE = os.path.dirname(os.path.abspath(__file__))
HDR_BASE = 0x1396                      # 헤더 블록 128 바이트가 올라가는 곳 (BASIC 의 테이프 버퍼)
CODE_OFS = 0x4A                        # 헤더 안 부트 코드 자리 (실행 번지 13E0), 0x40~0x42 = 착지용 EX AF,AF'

def bits_block(body, header):
    """SPC-1000 테이프 블록 하나의 비트열 (docs/02 §16.3): 리더·싱크·본문·체크섬·끝·갭·사본"""
    K = 40 if header else 20
    out = [0] * (0x55F0 if header else 0x2AF8)
    out += [1] * K + [0] * K + [1]
    def byte_bits(v): return [1] + [(v >> k) & 1 for k in range(7, -1, -1)]
    seg = []
    ones = 0
    for v in body:
        seg += byte_bits(v); ones += bin(v).count('1')
    seg += byte_bits(ones >> 8) + byte_bits(ones & 0xFF) + [1]       # 체크섬(1 비트 수, 상위·하위) + 끝 1 비트
    out += seg + [0] * 256 + seg                                      # 갭 256 비트, 사본
    return out

def header_block(name, length, addr, code=None, idx=0xFF):
    h = bytearray(128)
    h[0] = 0x01                                                       # 기계어 파일
    nm = name.encode('ascii')[:16]
    h[1:1 + len(nm)] = nm
    h[18:20] = struct.pack('<H', length)
    h[20:22] = struct.pack('<H', addr)
    h[22] = idx                                                       # (13AC) 조각 번호 — shim 의 UPLOAD 가 VRAM 조각 0 에서 VRAM 주소를 0 으로 정함
    if code is not None:
        h[0x40:0x43] = b'\x08\x08\x08'                                # JP 13D6 이 닿는 곳 (아무 일 없는 명령)
        h[CODE_OFS:CODE_OFS + len(code)] = code
    return bytes(h)

def main():
    rom = open(sys.argv[1], 'rb').read()
    if len(rom) != 0x8000 or rom[:2] != b'AB':
        sys.exit('32 KB MSX 롬(헤더 AB)이 아님')
    rom = bytearray(rom)
    # ---- 롬 고치기: VRAM 쓰기 반복문 두 곳 (롬 번지 46B4, 46C0 → 파일 위치 -0x4000)
    def patch(addr, old, new):
        o = addr - 0x4000
        assert bytes(rom[o:o + len(old)]) == old, ('예상과 다른 바이트', hex(addr), bytes(rom[o:o + len(old)]).hex())
        rom[o:o + len(new)] = new
    patch(0x40BA, bytes.fromhex('cbb6'), bytes([0x00, 0x00]))   # RES 6,(HL) 가 롬의 VDP 표(4721)를 고침: MSX 롬에서는 쓰기가 무시되지만 SPC 는 RAM 이라 화면이 영영 꺼짐 → NOP
    patch(0x4022, bytes.fromhex('221c41'), bytes([0x00, 0x00, 0x00]))   # LD (411Ch),HL — 롬에 스스로 POP HL;RET 를 써 넣는 코드: MSX 에서는 무시됨. SPC 에서는 로고 상태 처리기의 DJNZ 를 망가뜨림 → NOP
    patch(0x4050, bytes.fromhex('222941'), bytes([0x00, 0x00, 0x00]))   # LD (4129h),HL — 위 411C 와 같은 종류: 롬의 JP 41C8 주소를 0 으로 덮음 → SPC 에서는 JP 0000 (재시작) 이 됨 → NOP
    VDPBLK, VDPFIL, START = 0x0400, 0x0418, 0x0430
    patch(0x46B4, bytes.fromhex('1a13d9ed79d910f8'), bytes([0xCD, VDPBLK & 255, VDPBLK >> 8, 0, 0, 0, 0, 0]))   # (DE)→VRAM B 바이트 반복 → CALL vdp_blk
    patch(0x46C0, bytes.fromhex('d9ed79d910fa'), bytes([0xCD, VDPFIL & 255, VDPFIL >> 8, 0, 0, 0]))              # A 를 VRAM 에 B 번 → CALL vdp_fill
    # ---- shim 어셈블
    asm = os.environ.get('PASMO', r'H:\공용\도구\pasmo\pasmo.exe')
    subprocess.run([asm, '--bin', os.path.join(HERE, 'shim.asm'), os.path.join(HERE, 'shim.bin')], check=True, stderr=subprocess.DEVNULL)
    shim = open(os.path.join(HERE, 'shim.bin'), 'rb').read()
    assert len(shim) == 0x700
    # ---- 부트 코드 (헤더 0x4A, 번지 13E0): 블록 3 개를 읽고 shim 을 0000 으로 옮긴 뒤 시작
    code = bytearray()
    for _ in range(3): code += bytes([0xCD, 0x27, 0x00, 0xCD, 0x2A, 0x00])      # CALL 0027 (헤더 블록), CALL 002A (데이터 블록)
    code += bytes([0xF3, 0x21, 0x00, 0xC0, 0x11, 0x00, 0x00, 0x01, 0x00, 0x07, 0xED, 0xB0])   # DI; LD HL,C000; LD DE,0000; LD BC,0700; LDIR
    code += bytes([0xC3, START & 255, START >> 8])                              # JP START
    assert len(code) <= 128 - CODE_OFS
    code = bytes(code)                                                           # 뒤 헤더 블록도 같은 버퍼(1396)에 올라오므로 부트 코드를 모든 헤더에 넣어 둬야 지워지지 않음
    bits = []
    bits += bits_block(header_block('GOONIES', 3, 0x1462, code), True)           # BASIC 이 읽는 첫 파일: 3 바이트가 1462 에
    bits += bits_block(bytes([0xC3, 0xD6, 0x13]), False)                         # JP 13D6 → 헤더 안의 부트 코드
    bits += bits_block(header_block('G1', 0x4000, 0x4000, code), True) + bits_block(bytes(rom[0x0000:0x4000]), False)   # 롬 앞 16 KB → 4000
    bits += bits_block(header_block('G2', 0x4000, 0x8000, code), True) + bits_block(bytes(rom[0x4000:0x8000]), False)   # 롬 뒤 16 KB → 8000
    bits += bits_block(header_block('SHIM', 0x0700, 0xC000, code), True) + bits_block(shim, False)                       # shim → C000 (부트 코드가 0000 으로 옮김)
    bits += [0] * 2000
    open(sys.argv[2], 'wb').write(bytes(0x30 | b for b in bits))
    print('쓴 비트', len(bits), '→', sys.argv[2])

if __name__ == '__main__':
    main()

