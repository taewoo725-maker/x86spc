#!/usr/bin/env python3
# 만든이: KimTaeWoo
# build_snap.py - msxsnap 이 찍은 MSX 상태(.snap)를 SPC-1000 + VDP-UNIT 용 테이프(.tap)로 (0.13.9)
#   사용: build_snap.py <스냅샷.snap> <이름> <출력.tap>
#   테이프(BASIC 의 LOAD): 첫 블록(JP 13D6 3 바이트 + 헤더 안 부트 코드)이 나머지를 읽는다.
#     ① shim(0x500) → D000   ② VRAM 4 조각(4 KB) → D800 (조각마다 shim 의 UPLOAD 가 VDP 로 옮김)   ③ MSX 에서 쓴 RAM 영역(4000~FFFF)을 4 KB 이하 조각으로 제자리에
#     끝나면 DI 로 shim 을 0000 에 복사하고 START2 로: VDP·PSG 를 되살리고 CPU 레지스터·스택을 복원해 MSX 에서 멈춘 자리에서 이어 달린다.
import sys, os, re, struct, subprocess
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from build_goonies import bits_block, header_block, HERE

STAGE_SHIM, STAGE_VRAM = 0xD000, 0xD800
SHIMLEN = 0x700
# (opcode 2 바이트) → 바꿀 2 바이트.  ED A3 = OUTI, ED 79 = OUT (C),A, ED 41 = OUT (C),B 는 C 가 A0/A1/98/99 일 때
PATCHES = {(0xD3, 0x98): (0xCF, 0x00), (0xDB, 0x98): (0xD7, 0x00), (0xD3, 0x99): (0xDF, 0x00), (0xDB, 0x99): (0xE7, 0x00),
           (0xD3, 0xA0): (0xE7, 0x01), (0xD3, 0xA1): (0xE7, 0x02), (0xED, 0xA3): (0xE7, 0x03), (0xED, 0x79): (0xE7, 0x04), (0xED, 0x41): (0xE7, 0x05),
           (0xD3, 0xAA): (0xE7, 0x06), (0xDB, 0xA2): (0xE7, 0x07), (0xDB, 0xA9): (0xE7, 0x08)}
def shim_labels(asm_path, out_bin):
    """pasmo -d 의 'label 이름' 줄에서 번지를 읽어 옴 (shim 을 고쳐도 번지를 따라감)"""
    asm = os.environ.get('PASMO', r'H:\공용\도구\pasmo\pasmo.exe')
    r = subprocess.run([asm, '-d', '--bin', asm_path, out_bin], check=True, capture_output=True, text=True)
    labs = {}
    for ln in (r.stdout + r.stderr).splitlines():
        p = ln.split()
        if len(p) == 3 and p[1] == 'label' and len(p[0]) == 5 and p[0].endswith(':'): labs[p[2]] = int(p[0][:4], 16)
    return labs

def main():
    snap = open(sys.argv[1], 'rb').read(); name = sys.argv[2]
    assert snap[:4] == b'MXSN'
    regs = struct.unpack('<12H', snap[4:28]); i_, r_, iff1, iff2, im = snap[28:33]
    vdp = snap[33:41]; psg = snap[41:57]
    ram = snap[57:57 + 65536]; vram = snap[57 + 65536:57 + 65536 + 16384]; written = snap[57 + 65536 + 16384:57 + 65536 + 16384 + 65536]
    af, bc, de, hl, ix, iy, af2, bc2, de2, hl2, sp, pc = regs
    ram = bytearray(ram)
    # ---- 포트를 직접 쓰는 게임: msxsnap 이 찾은 입출력 명령(인수 4: msxsnap 의 표준출력 파일)을 shim 의 RST 호출로 바꿈 (둘 다 2 바이트)
    #   OUT (98),A → CF 00   IN A,(98) → D7 00   OUT (99),A → DF 00   그 밖은 E7 선택자 (shim.asm 의 RSEL 설명)
    if len(sys.argv) > 4:
        npatch = 0; seen = set()
        for ln in open(sys.argv[4], encoding='utf-8', errors='replace'):
            m = re.search(r'PC=([0-9A-F]{4}) port=([0-9A-F]{2}) (OUT|IN )', ln)
            if not m: continue
            at = int(m.group(1), 16); port = int(m.group(2), 16)
            if at < 0x4000 or at in seen: continue
            seen.add(at); op = (ram[at], ram[at + 1])
            rep = PATCHES.get(op)
            if rep is None or (op[0] != 0xED and op[1] != port):
                if port in (0x98, 0x99, 0xA0, 0xA1, 0xA2, 0xA9, 0xAA): print('경고: %04X 의 %02X %02X 는 바꿀 수 없음 (포트 %02X)' % (at, op[0], op[1], port))
                continue
            ram[at], ram[at + 1] = rep; npatch += 1
        # 실행 기록에 없는 같은 모양의 명령(게임이 그 길로 안 갔을 뿐)도, 기록된 명령 0x80 바이트 이내의 코드면 같이 바꿈
        near = sorted(seen); nstat = 0
        for at in range(0x4000, 0xFD00):
            if not written[at] or at in seen: continue
            op = (ram[at], ram[at + 1]); rep = PATCHES.get(op)
            if rep is None or (op[0] != 0xED and op[1] not in (0x98, 0x99, 0xA0, 0xA1, 0xA2, 0xA9, 0xAA)): continue
            if op[0] == 0xED and not any(abs(at - s) < 0x80 for s in near): continue
            if not any(abs(at - s) < 0x300 for s in near): continue
            ram[at], ram[at + 1] = rep; nstat += 1; print('  정적으로 찾아 바꿈: %04X %02X %02X' % (at, op[0], op[1]))
        print('포트 명령 %d 곳(+정적 %d 곳)을 RST 로 바꿈' % (npatch, nstat))
    # ---- 올릴 RAM 영역: 쓴 곳(4000 이상) + 훅 영역(FD9A~FFC9, MSX 기본은 RET)
    cover = bytearray(65536)
    for a in range(0x4000, 65536): cover[a] = written[a]
    for a in range(0xFD9A, 0xFFCA): cover[a] = 1
    regions = []; a = 0x4000
    while a < 65536:
        if not cover[a]: a += 1; continue
        b = a
        while b < 65536 and cover[b]: b += 1
        regions.append((a, b)); a = b
    chunks = []
    for a, b in regions:
        while a < b:
            n = min(4096, b - a); chunks.append((a, n)); a += n
    for a, n in chunks:                                                                # shim 스테이징(D000~D6FF)·VRAM 스테이징은 게임 RAM 을 읽기 전에 쓰이므로 겹치면 안 됨(VRAM 은 뒤 RAM 이 덮어도 됨: 먼저 옮김)
        if a < STAGE_SHIM + SHIMLEN and a + n > STAGE_SHIM: sys.exit('게임 RAM 이 shim 스테이징(D000~D6FF)과 겹침: %04X+%d' % (a, n))
    # ---- shim 에 상태표를 채움
    L = shim_labels(os.path.join(HERE, 'shim.asm'), os.path.join(HERE, 'shim.bin'))
    STREG, STSP, STPC, STVDP, STPSG, EIPATCH, START2 = L['STREG'], L['STSP'], L['STPC'], L['STVDP'], L['STPSG'], L['EIPATCH'], L['START2']
    assert L['UPLOAD'] == 0x0100                                                           # 부트 코드가 CALL D100 으로 부름
    shim = bytearray(open(os.path.join(HERE, 'shim.bin'), 'rb').read()); assert len(shim) == 0x700
    assert shim[START2:START2 + 2] != b'\xaf\x32', 'START2 가 START 와 겹침'
    shim[STREG:STREG + 20] = struct.pack('<10H', af2, bc2, de2, hl2, ix, iy, bc, de, hl, af)
    shim[STSP:STSP + 2] = struct.pack('<H', sp); shim[STPC:STPC + 2] = struct.pack('<H', pc)
    shim[STVDP:STVDP + 8] = vdp; shim[STPSG:STPSG + 14] = psg[:14]
    assert shim[EIPATCH] == 0x00
    shim[EIPATCH] = 0xFB if iff1 else 0x00
    # ---- 부트 코드 (헤더 0x4A, 번지 13E0)
    npairs = 4 + len(chunks)
    assert npairs <= 255
    code = bytearray()
    code += bytes([0xCD, 0x27, 0x00, 0xCD, 0x2A, 0x00])                                  # shim 쌍
    code += bytes([0x06, npairs])                                                         # LD B,N
    code += bytes([0xC5, 0xCD, 0x27, 0x00, 0xCD, 0x2A, 0x00, 0xCD, 0x00, 0xD1, 0xC1, 0x10, 0xF3])   # PUSH BC; 헤더; 데이터; CALL D100(UPLOAD); POP BC; DJNZ
    code += bytes([0xF3, 0x21, 0x00, 0xD0, 0x11, 0x00, 0x00, 0x01, 0x00, 0x07, 0xED, 0xB0, 0xC3, START2 & 255, START2 >> 8])   # DI; LD HL,D000; LD DE,0; LD BC,0500; LDIR; JP START2
    code = bytes(code)
    assert len(code) <= 128 - 0x4A, len(code)
    bits = []
    bits += bits_block(header_block(name, 3, 0x1462, code), True)
    bits += bits_block(bytes([0xC3, 0xD6, 0x13]), False)
    bits += bits_block(header_block('SHIM', 0x700, STAGE_SHIM, code), True) + bits_block(bytes(shim), False)
    for k in range(4):
        bits += bits_block(header_block('VRAM%d' % k, 0x1000, STAGE_VRAM, code, idx=k), True) + bits_block(bytes(vram[k * 0x1000:(k + 1) * 0x1000]), False)
    for a, n in chunks:
        bits += bits_block(header_block('R%04X' % a, n, a, code), True) + bits_block(bytes(ram[a:a + n]), False)
    bits += [0] * 2000
    if sys.argv[3].lower().endswith('.cas'):                                              # .cas: 16 바이트 머리("SPC-1000.CASfmt") + 비트 MSB 우선 8 개씩 → 8 분의 1 크기 (에뮬레이터 테이프 한도 1 MiB, .tap 은 비트당 1 바이트)
        bits += [0] * ((-len(bits)) % 8)
        out = bytearray(b'SPC-1000.CASfmt\x00')
        for k in range(0, len(bits), 8):
            v = 0
            for b in bits[k:k + 8]: v = (v << 1) | b
            out.append(v)
        open(sys.argv[3], 'wb').write(bytes(out))
    else:
        open(sys.argv[3], 'wb').write(bytes(0x30 | b for b in bits))
    tot = sum(n for a, n in chunks)
    print('RAM %d 바이트(%d 조각) + VRAM 16384 + shim 1792, 비트 %d → %s' % (tot, len(chunks), len(bits), sys.argv[3]))
    print('복원: PC=%04X SP=%04X iff1=%d  VDP %s' % (pc, sp, iff1, vdp.hex(' ')))

if __name__ == '__main__':
    main()
