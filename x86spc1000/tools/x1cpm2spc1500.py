#!/usr/bin/env python3
# 만든이: KimTaeWoo
# x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE)
"""Sharp X1 용 CP/M 2.2 디스크(.d88)를 SPC-1500 에서 부팅·사용할 수 있게 BIOS 를 고쳐 새 디스크 이미지를 만든다.
   (에뮬레이터가 X1 을 흉내 내는 것이 아니라, 실제 SPC-1500 이 하듯이 소프트웨어 쪽을 SPC-1500 하드웨어에 맞춘다)

   고치는 곳 (X1 CP/M 2.2 [Rel. 1.0] 의 BIOS, 로드 주소 D400, 부트 섹터 [14]=D400 [16]=EA00):
     1. 부트 섹터 [0E..10] "Sys" -> "SYS"      (SPC-1500 IPL 은 대문자만 받음)
     2. 키보드: X1 보조 CPU(0x1900 명령·응답, IM2 인터럽트)를 안 쓰고, SPC-1500 키 행렬(0x1900+행)을 CONST/CONIN 이 부를 때마다 훑어
                글자를 BIOS 의 키 버퍼(EA68, 64칸)에 넣는다. F1~F5 / Shift+F1~F5 는 BIOS 의 기능키 문자열(EAC0~)을 그대로 쓴다.
     3. 플로피: MB8877(0x0FF8~0x0FFC) 대신 SD-1500A 의 uPD765A(0x0800/0x0801, 제어 0x0C00)로 섹터를 읽고 쓴다 (SPC-1500 IPL 과 같은 순서).
     4. 인터럽트: 모든 EI 를 NOP 으로 (60 Hz IRQ 가 X1 의 IM2 벡터로 들어가지 않게). 키는 인터럽트가 아니라 폴링.
     5. 한 번에 한 트랙을 읽는 MB8877 전용 부팅 읽기 경로를 막고 섹터마다 읽는 일반 경로를 쓴다.
   사용법: x1cpm2spc1500.py "[OS] CPM 2.2.d88" out.dsk [--d88 out.d88]
"""
import os
import struct
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from z80asm_mini import asm  # noqa: E402

LOAD = 0xD400

# ------------------------------------------------------------------ 새 코드 (블록마다 안에서만 JR 로 뛰고, 블록 사이는 CALL/JP 로 이음 -> 남는 자리에 흩어 놓을 수 있음)
FD_VARS = {'PB': 0xFEB0, 'RS': 0xFEC0, 'FDCTL': 0xFEC8, 'FDCUR': 0xFECA}      # 명령 블록 9, 결과 7, 제어 1, 현재 실린더 2 (디스크에 초기값을 같이 넣어 둠)
KTAB = 0xFE00          # 80칸 x 2바이트(Shift 없이, Shift 와 함께). 256바이트 경계라 H=FE, L=2*(행*8+비트)
KPREV = 0xFEA0         # 지난번 키 행렬 10바이트
KCAPS = 0xFEAA         # Caps 토글
BLOCKS = [
    # ---- 플로피 (uPD765A). 읽기·쓰기 진입점은 반환 A=0 성공, A=1 오류. 입력(BIOS 변수): EB92 장치(0~3, 7), EB93 트랙, EB95 128바이트 섹터 번호, EB9A 버퍼
    ('RW', r"""
RD765:   LD A,0x46
         JR GO765
WR765:   LD A,0x45
GO765:   LD (PB),A
         DI
         CALL PREP
         JR C,FAIL
         LD A,5
RTRY:    PUSH AF
         CALL DOIO
         JR Z,OKX
         CALL RECAL
         POP AF
         DEC A
         JR NZ,RTRY
FAIL:    LD A,1
         RET
OKX:     POP AF
         XOR A
         RET
"""),
    ('PREP', r"""
PREP:    LD A,(0xEB92)
         CP 7
         JR NZ,P1
         LD A,1
P1:      CP 2
         JR NC,PERR
         INC A
         LD (FDCTL),A
         LD (PB+1),A
         LD A,(0xEB93)
         CP 0x28
         JR NC,PERR
         LD (PB+2),A
         LD A,(0xEB95)
         SRL A
         LD B,A
         AND 0x0F
         INC A
         LD (PB+4),A
         LD A,B
         AND 0x10
         RRCA
         RRCA
         LD B,A
         LD A,(PB+1)
         OR B
         LD (PB+1),A
         CALL SELRDY
         JR Z,PERR
         OR A
         RET
PERR:    SCF
         RET
"""),
    ('SELRDY', r"""
SELRDY:  LD HL,0x1000
SR1:     LD BC,0x0C00
         LD A,(FDCTL)
         AND 0xFB
         OUT (C),A
         NOP
         NOP
         OR 4
         OUT (C),A
         NOP
         NOP
         LD BC,0x0C00
         IN A,(C)
         AND 2
         RET NZ
         LD A,0xA5
SR2:     DEC A
         JR NZ,SR2
         DEC HL
         LD A,H
         OR L
         JR NZ,SR1
         RET
"""),
    ('SENDB', r"""
SENDB:   PUSH BC
         PUSH AF
SB1:     LD BC,0x0800
         IN A,(C)
         XOR 0x80
         AND 0xC0
         JR NZ,SB1
         POP AF
         INC BC
         OUT (C),A
         POP BC
         RET
"""),
    ('GETB', r"""
GETB:    PUSH BC
GB1:     LD BC,0x0800
         IN A,(C)
         CPL
         AND 0xC0
         JR NZ,GB1
         INC BC
         IN A,(C)
         POP BC
         RET
"""),
    ('SENSE', r"""
SENSE:   LD BC,0x0C00
WI1:     IN A,(C)
         AND 1
         JR Z,WI1
         LD A,8
         CALL SENDB
         CALL GETB
         PUSH AF
         CALL GETB
         POP AF
         RET
"""),
    ('SEEKX', r"""
SEEKX:   LD A,(FDCTL)
         LD E,A
         LD D,0
         LD HL,FDCUR-1
         ADD HL,DE
         LD A,(PB+2)
         CP (HL)
         RET Z
         PUSH HL
         LD A,0x0F
         CALL SENDB
         LD A,(FDCTL)
         CALL SENDB
         LD A,(PB+2)
         CALL SENDB
         CALL SENSE
         POP HL
         AND 0x20
         JR Z,SKERR
         LD A,(PB+2)
         LD (HL),A
         OR A
         RET
SKERR:   SCF
         RET
"""),
    ('RECAL', r"""
RECAL:   LD A,(FDCTL)
         LD BC,0x0C00
         OUT (C),A
         CALL SELRDY
         RET Z
         LD A,7
         CALL SENDB
         LD A,(FDCTL)
         CALL SENDB
         CALL SENSE
         LD A,(FDCTL)
         LD E,A
         LD D,0
         LD HL,FDCUR-1
         ADD HL,DE
         LD (HL),0
         RET
"""),
    ('DOIO', r"""
DOIO:    CALL SEEKX
         JR C,DOERR
         LD HL,PB
         LD B,9
DS1:     LD A,(HL)
         CALL SENDB
         INC HL
         DJNZ DS1
         LD HL,(0xEB9A)
         LD E,0
         LD A,(PB)
         CP 0x46
         JR NZ,WDAT
         LD BC,0x0801
RDAT:    DEC C
         IN A,(C)
         RLCA
         JR NC,RDAT
         AND 0x40
         JR Z,DEND
         INC C
         IN A,(C)
         LD (HL),A
         INC HL
         DEC E
         JR NZ,RDAT
         JR DTC
WDAT:    LD BC,0x0801
WDAT1:   DEC C
         IN A,(C)
         RLCA
         JR NC,WDAT1
         AND 0x40
         JR Z,DEND
         INC C
         LD A,(HL)
         OUT (C),A
         INC HL
         DEC E
         JR NZ,WDAT1
DTC:     LD BC,0x0C00
         LD A,(FDCTL)
         OR 8
         OUT (C),A
         AND 0xF7
         OUT (C),A
DEND:    LD HL,RS
         LD B,7
DE1:     CALL GETB
         LD (HL),A
         INC HL
         DJNZ DE1
         LD A,(RS+1)
         OR A
         RET
DOERR:   OR 1
         RET
"""),
    # ---- 키보드: CONST/CONIN 이 부름 (EDF7). 반환 HL=(EA66) — 호출한 쪽이 이어서 H-L 을 비교
    ('KSCAN', r"""
KSCAN:   PUSH BC
         PUSH DE
         LD HL,0xFEA0
         LD BC,0x1900
         IN A,(C)
         LD E,A
KS1:     IN A,(C)
         LD D,A
         XOR (HL)
         AND D
         LD (HL),D
         INC HL
         CALL NZ,NEWK
         INC C
         LD A,C
         CP 10
         JR C,KS1
         POP DE
         POP BC
         LD HL,(0xEA66)
         RET
"""),
    ('NEWK', r"""
NEWK:    PUSH BC
         PUSH HL
         LD B,0
NK1:     RRA
         JR NC,NK2
         PUSH AF
         CALL ONEK
         POP AF
NK2:     INC B
         OR A
         JR NZ,NK1
         POP HL
         POP BC
         RET
"""),
    ('ONEK', r"""
ONEK:    PUSH BC
         PUSH DE
         LD A,C
         ADD A,A
         ADD A,A
         ADD A,A
         ADD A,B
         ADD A,A
         LD L,A
         LD H,0xFE
         BIT 1,E
         JR Z,O1
         INC L
O1:      LD A,(HL)
         OR A
         JR Z,ODONE
         CP 0xFF
         JR NZ,O2
         LD A,(0xFEAA)
         XOR 1
         LD (0xFEAA),A
         JR ODONE
O2:      CP 0x80
         JR NC,OFKEY
         LD D,A
         LD A,(0xFEAA)
         OR A
         JR Z,O3
         LD A,D
         OR 0x20
         SUB 0x61
         CP 26
         JR NC,O3
         LD A,D
         XOR 0x20
         LD D,A
O3:      LD A,D
         BIT 2,E
         JR Z,O4
         CP 0x40
         JR C,O4
         AND 0x1F
O4:      LD E,A
         CALL 0xF69D
         JR ODONE
OFKEY:   AND 0x0F
         LD L,A
         LD H,0
         ADD HL,HL
         ADD HL,HL
         ADD HL,HL
         ADD HL,HL
         LD DE,0xEAC0
         ADD HL,DE
         LD D,(HL)
OF1:     LD A,D
         OR A
         JR Z,ODONE
         INC HL
         LD E,(HL)
         PUSH HL
         PUSH DE
         CALL 0xF69D
         POP DE
         POP HL
         DEC D
         JR OF1
ODONE:   POP DE
         POP BC
         RET
"""),
]
# 새 코드를 놓을 수 있는 빈 자리 (X1 의 MB8877 플로피 코드 F489~F5E9, 키 인터럽트 처리 F5EA~F668, 쓰이지 않는 키 처리 F670~F69C·F6B4~F6DA, 영 채움 E9B2~E9FF)
REGIONS = [(0xF489, 0xF5E9), (0xF5EA, 0xF668), (0xF670, 0xF69C), (0xF6B4, 0xF6DA), (0xF77B, 0xF7D0)]


def place_blocks():
    """블록을 크기 큰 순으로 빈 자리에 넣고 (이름 -> 주소) 와 바이트를 돌려준다"""
    sizes = {}
    for name, src in BLOCKS:
        n, _ = asm(src, 0x1000, dict(FD_VARS), True)
        sizes[name] = n
    free = [[a, b + 1] for a, b in REGIONS]          # [시작, 끝(포함 안 함)]
    addr = {}
    for name, src in sorted(BLOCKS, key=lambda x: -sizes[x[0]]):
        for r in free:
            if r[1] - r[0] >= sizes[name]:
                addr[name] = r[0]
                r[0] += sizes[name]
                break
        else:
            raise SystemExit('새 코드를 놓을 자리가 모자랍니다: %s (%d 바이트)' % (name, sizes[name]))
    syms = dict(FD_VARS)
    for name, src in BLOCKS:
        _, s = asm(src, addr[name], syms, True)
        syms.update(s)
    out = {}
    for name, src in BLOCKS:
        b, _ = asm(src, addr[name], syms)
        assert len(b) == sizes[name], (name, len(b), sizes[name])
        out[name] = (addr[name], b)
    return out, syms, sizes


# ------------------------------------------------------------------ 키 표 (SPC-1500 행렬, docs/08 6.7 와 src/spc1500key.c 와 같음)
KM = [
    # (이름, 보통, Shift) ; 0 = 없음.  기능키 0x80~0x89, Caps 0xFF
    [(), ('Shift',), ('Ctrl',), (), ('Break', 3, 3), ('\\', '\\', '|'), ('Graph',), ()],
    [('=', '=', '+'), ('Right', 0x1C, 0x1C), ('Space', ' ', ' '), ('Return', 13, 13), ('C', 'c', 'C'), ('A', 'a', 'A'), ('Q', 'q', 'Q'), ('1', '1', '!')],
    [('Caps', 0xFF, 0xFF), ('Left', 0x1D, 0x1D), ('Z', 'z', 'Z'), (']', ']', '}'), ('V', 'v', 'V'), ('S', 's', 'S'), ('W', 'w', 'W'), ('2', '2', '@')],
    [('BS', 8, 8), ('Up', 0x1E, 0x1E), ('Esc', 0x1B, 0x1B), ('`', '`', '~'), ('B', 'b', 'B'), ('D', 'd', 'D'), ('E', 'e', 'E'), ('3', '3', '#')],
    [('Del', 0x7F, 0x7F), ('Down', 0x1F, 0x1F), ('Tab', 9, 9), ('Home', 0x0B, 0x0B), ('N', 'n', 'N'), ('F', 'f', 'F'), ('R', 'r', 'R'), ('4', '4', '$')],
    [(), ('F1', 0x80, 0x85), (), (), ('M', 'm', 'M'), ('G', 'g', 'G'), ('T', 't', 'T'), ('5', '5', '%')],
    [(), ('F2', 0x81, 0x86), ('[', '[', '{'), ('X', 'x', 'X'), (',', ',', '<'), ('H', 'h', 'H'), ('Y', 'y', 'Y'), ('6', '6', '^')],
    [(), ('F3', 0x82, 0x87), (), ('P', 'p', 'P'), ('.', '.', '>'), ('J', 'j', 'J'), ('U', 'u', 'U'), ('7', '7', '&')],
    [(), ('F4', 0x83, 0x88), (), ("'", "'", '"'), ('/', '/', '?'), ('K', 'k', 'K'), ('I', 'i', 'I'), ('8', '8', '*')],
    [('Hangul',), ('F5', 0x84, 0x89), ('-', '-', '_'), ('0', '0', ')'), (';', ';', ':'), ('L', 'l', 'L'), ('O', 'o', 'O'), ('9', '9', '(')],
]


def key_table():
    t = bytearray(160)
    for r in range(10):
        for b in range(8):
            cell = KM[r][b]
            if len(cell) == 3:
                p, s = cell[1], cell[2]
                t[(r * 8 + b) * 2] = ord(p) if isinstance(p, str) else p
                t[(r * 8 + b) * 2 + 1] = ord(s) if isinstance(s, str) else s
    return bytes(t)


# ------------------------------------------------------------------ 디스크 읽기·쓰기
def read_d88(path):
    d = open(path, 'rb').read()
    offs = [struct.unpack_from('<I', d, 0x20 + 4 * i)[0] for i in range(164)]
    tracks = {}
    for t, o in enumerate(offs):
        if not o:
            continue
        p = o
        secs = {}
        while True:
            c, h, r, n, ns, dens, dd, st = struct.unpack_from('<BBBBHBBB', d, p)
            ln = struct.unpack_from('<H', d, p + 14)[0]
            secs[r] = d[p + 16:p + 16 + ln]
            p += 16 + ln
            if len(secs) >= ns:
                break
        tracks[t] = (c, h, secs)
    return d, tracks


def to_raw(tracks):
    ntr = max(tracks) + 1
    raw = bytearray(b'\xE5' * (ntr * 16 * 256))
    for t, (c, h, secs) in tracks.items():
        for r, data in secs.items():
            if len(data) != 256 or not 1 <= r <= 16:
                raise SystemExit('이 도구는 256바이트 x 16섹터 디스크만 지원합니다 (트랙 %d R=%d 길이 %d)' % (t, r, len(data)))
            raw[(t * 16 + r - 1) * 256:(t * 16 + r) * 256] = data
    return raw


def write_d88(path, raw, name=b'X1CPM-SPC1500'):
    ntr = len(raw) // 4096
    body = bytearray()
    offs = []
    base = 0x2B0
    for t in range(ntr):
        offs.append(base + len(body))
        for r in range(1, 17):
            body += struct.pack('<BBBBHBBB5xH', t // 2, t % 2, r, 1, 16, 0, 0, 0, 256)[:16] if False else (
                bytes([t // 2, t % 2, r, 1]) + struct.pack('<H', 16) + bytes([0, 0, 0]) + b'\0' * 5 + struct.pack('<H', 256))
            body += raw[(t * 16 + r - 1) * 256:(t * 16 + r) * 256]
    hdr = bytearray(0x2B0)
    hdr[:len(name)] = name
    hdr[0x1B] = 0
    struct.pack_into('<I', hdr, 0x1C, 0x2B0 + len(body))
    for i, o in enumerate(offs):
        struct.pack_into('<I', hdr, 0x20 + 4 * i, o)
    open(path, 'wb').write(bytes(hdr) + bytes(body))


# ------------------------------------------------------------------ 패치
def main():
    if len(sys.argv) < 3:
        print(__doc__)
        return 2
    src, dst = sys.argv[1], sys.argv[2]
    d88out = sys.argv[sys.argv.index('--d88') + 1] if '--d88' in sys.argv else None
    _, tracks = read_d88(src)
    raw = to_raw(tracks)
    boot = raw[0:256]
    if boot[0] != 1 or bytes(boot[0x0E:0x11]).upper() != b'SYS':
        raise SystemExit('X1 부트 섹터가 아닙니다: ' + bytes(boot[:0x20]).hex(' '))
    size = struct.unpack_from('<H', boot, 0x12)[0]
    load, execa, start = struct.unpack_from('<HHxx', boot, 0x14)[0], struct.unpack_from('<H', boot, 0x16)[0], struct.unpack_from('<H', boot, 0x1E)[0]
    if (load, execa, size, start) != (LOAD, 0xEA00, 0x2B00, 1):
        raise SystemExit('다른 판의 X1 CP/M 입니다 (적재 %04X 실행 %04X 크기 %04X 시작 %d). 이 도구는 X1 CP/M 2.2 [Rel. 1.0] 용입니다.' % (load, execa, size, start))
    mem = bytearray(65536)
    mem[LOAD:LOAD + size] = raw[start * 256:start * 256 + size]
    sig = bytes(mem[0xEA00:0xEA03]) + bytes(mem[0xED04:0xED07])
    if bytes(mem[0xEA00:0xEA03]) != b'\xC3\xAF\xEC' or bytes(mem[0xF57F:0xF582]) != b'\xCD\xA1\xF4':
        raise SystemExit('BIOS 모양이 기대와 다릅니다 (이 도구는 X1 CP/M 2.2 [Rel. 1.0] 의 BIOS 위치를 씁니다)')

    def patch(addr, old, new):
        if bytes(mem[addr:addr + len(old)]) != bytes(old):
            raise SystemExit('패치 자리 %04X 가 기대와 다릅니다: %s (기대 %s)' % (addr, bytes(mem[addr:addr + len(old)]).hex(' '), bytes(old).hex(' ')))
        mem[addr:addr + len(new)] = bytes(new)

    # 1. 부트 섹터
    raw[0x0E:0x11] = b'SYS'

    # 2. 키보드/플로피 새 코드
    placed, sym, sizes = place_blocks()
    for name, (a_, b_) in placed.items():
        mem[a_:a_ + len(b_)] = b_
    mem[KTAB:KTAB + 160] = key_table()
    mem[KPREV:KPREV + 11] = bytes(11)
    mem[FD_VARS['PB']:FD_VARS['PB'] + 9] = bytes([0, 0, 0, 0, 0, 1, 0x10, 0x20, 0xFF])      # 명령 블록: 명령 US|HD C H R N EOT GPL DTL
    mem[FD_VARS['RS']:FD_VARS['RS'] + 8] = bytes(8)
    mem[FD_VARS['FDCTL']] = 1
    mem[FD_VARS['FDCUR']:FD_VARS['FDCUR'] + 2] = bytes([0xFF, 0xFF])
    fsym, ksym = sym, sym

    # 3. 플로피 분기표: 장치 0~3·7 의 읽기·쓰기 처리기를 새 것으로 (EB72 읽기 / EB74 쓰기, 장치마다 4바이트)
    for t in (0, 1, 2, 3, 7):
        a = 0xEB72 + t * 4
        patch(a, [0x7F, 0xF5, 0xA6, 0xF5], [fsym['RD765'] & 255, fsym['RD765'] >> 8, fsym['WR765'] & 255, fsym['WR765'] >> 8])
    # 4. 부팅 때 한 트랙을 MB8877 로 읽는 경로를 막고 섹터마다 읽기로
    patch(0xED67, [0xB7, 0x28, 0x22], [0xB7, 0x00, 0x00])
    # 5. 키보드: X1 보조 CPU 초기화 지움 (키 비움 루프 · 벡터 보내기)
    patch(0xECE4, [0xCD, 0x7B, 0xF7], [0, 0, 0])
    patch(0xECF5, [0x3E, 0xE4, 0xCD, 0xC8, 0xF7, 0x7D, 0xCD, 0xB2, 0xF7], [0] * 9)
    #    CONST/CONIN 의 키 확인 (EDF7: EI; LD HL,(EA66)) -> KSCAN 호출
    patch(0xEDF7, [0xFB, 0x2A, 0x66, 0xEA], [0xCD, ksym['KSCAN'] & 255, ksym['KSCAN'] >> 8, 0x00])
    # 6. 인터럽트를 켜는 EI 를 모두 NOP 으로
    for a in (0xED25, 0xEE32, 0xEF47, 0xEF85, 0xF09B, 0xF0C7, 0xF103, 0xF179, 0xF27D, 0xF66D, 0xF8B8, 0xF9B8, 0xFA07, 0xFA2A, 0xFA2C):
        patch(a, [0xFB], [0x00])

    raw[start * 256:start * 256 + size] = mem[LOAD:LOAD + size]
    open(dst, 'wb').write(bytes(raw))
    print('쓴 파일:', dst, len(raw), '바이트 / 새 코드 %d 바이트' % sum(sizes.values()))
    for name, (a_, b_) in sorted(placed.items(), key=lambda x: x[1][0]):
        print('  %-7s %04X-%04X (%d 바이트)' % (name, a_, a_ + len(b_) - 1, len(b_)))
    if d88out:
        write_d88(d88out, raw)
        print('쓴 파일:', d88out)
    return 0


if __name__ == '__main__':
    sys.exit(main())
