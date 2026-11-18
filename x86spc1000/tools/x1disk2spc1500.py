#!/usr/bin/env python3
"""X1 게임 디스크(.d88 / 원시 .2d, 256바이트x16섹터 표준 형식) -> SPC-1500 부팅 디스크(.dsk, 320KB 원시).
X1 IPL 부트 섹터 형식은 SPC-1500 과 같다(+0 = 01, +0E..10 = "SYS", +12 크기, +14 적재, +16 실행, +1E 시작 섹터).
SPC-1500 IPL 은 "SYS" 가 대문자여야 하므로 고치고, 흔한 X1 관용구를 SPC-1500 용으로 바꾼다:
  - 그래픽 지우기(8255 PC5 로 더블 액세스): PC5 가 이미 1 이면 0->1 에지가 없어 더블 액세스가 안 켜짐 -> 먼저 내렸다 올림
섞인 섹터 크기 디스크(트랙 0 만 256B x 16 이고 나머지는 1024B 등): 앞쪽 표준 트랙의 부트 영역만 고치고 나머지는 그대로 둔 .d88 로 내보낸다
  (에뮬레이터 FDC 의 D88 직접 모드가 읽음, docs/08 §6.12).
사용: python x1disk2spc1500.py game.d88|game.2d [out.dsk|out.d88]"""
import os
import struct
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from z80asm_mini import asm          # noqa: E402
import x1cpm2spc1500 as CPM          # noqa: E402

STG = 0xF900             # 1단계(부트 로더 + 키 처리) 메모리 자리: 게임 본문 끝 위쪽
VEC = 0xFAFF             # IM 2 벡터 표 (I = FA, 버스 값 FF): 키 스캔 인터럽트 주소
KTAB = 0xFC00            # 키표 160바이트 (쪽 정렬 필요)
KPREV = 0xFCA0
KCAPS = 0xFCAA
KHELD = 0xFCAB
MBOX = 0xFCAC            # 보조 CPU 대신 게임 핸들러에 건넬 2바이트 (D, E)
MTOG = 0xFCAE
TBL = 0xFCB0             # 게임의 벡터 표 칸(보통 0052) 주소를 담는 곳: 게임 핸들러 주소는 그 칸 안에 있음

KSCAN_SRC = """KSCAN:   PUSH BC
         PUSH DE
         LD HL,@KPREV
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
         LD HL,@KPREV1
         LD B,9
         XOR A
KANYL:   OR (HL)
         INC HL
         DJNZ KANYL
         OR A
         JR NZ,KANYE
         LD A,(@KHELD)
         OR A
         JR Z,KANYE
         XOR A
         LD (@KHELD),A
         CALL KPUT
KANYE:   POP DE
         POP BC
         RET
"""

MAIN_SRC = """        DI
        LD SP,0xFFE0
        LD BC,0x1D00
        OUT (C),A
        LD A,@NSEC
        LD DE,@START
        LD HL,@LOAD
        CALL 0x02A9
        DI
        LD BC,0x1E00
        OUT (C),A
        JP @EXEC
KIRQ:   PUSH AF
        PUSH BC
        PUSH DE
        PUSH HL
        CALL KSCAN
        POP HL
        POP DE
        POP BC
        POP AF
        EI
        RETI
KPUT:   PUSH AF
        PUSH BC
        PUSH DE
        PUSH HL
        LD (@MBOX1),A
        LD A,@DVAL
        LD (@MBOX),A
        XOR A
        LD (@MTOG),A
        LD HL,(@TBL)
        LD A,H
        OR L
        JR Z,KPEND
        LD E,(HL)
        INC HL
        LD D,(HL)
        EX DE,HL
        LD DE,KPEND
        PUSH DE
        JP (HL)
KPEND:  DI
        POP HL
        POP DE
        POP BC
        POP AF
        RET
KRD:    LD A,(@MTOG)
        OR A
        JR NZ,KRD2
        INC A
        LD (@MTOG),A
        LD A,(@MBOX)
        RET
KRD2:   XOR A
        LD (@MTOG),A
        LD A,(@MBOX1)
        RET
"""


def stage_image(start, size, load, exe, vec_slot, dval=0xFF):
    """1단계 이미지(F900~): [로더][키 인터럽트 코드][IM2 벡터][키표·변수]. 로더는 IPL ROM 의 섹터 읽기(02A9)로 원래 본문을 올리고 실행 주소로 뛴다."""
    NL = chr(10)
    sub = {'@KPREV1': hex(KPREV + 1), '@KPREV': hex(KPREV), '@KHELD': hex(KHELD), '@MBOX1': hex(MBOX + 1), '@MBOX': hex(MBOX), '@MTOG': hex(MTOG), '@TBL': hex(TBL),
           '@NSEC': str(((size + 255) // 256) & 255), '@START': str(start), '@LOAD': hex(load), '@EXEC': hex(exe), '@DVAL': hex(dval)}   # DVAL = 키 패킷의 첫 바이트(상태). 보통 FF, 게임이 bit0=0 을 눌림으로 보면 00

    def fill(t):
        for k in sorted(sub, key=len, reverse=True):
            t = t.replace(k, sub[k])
        return t
    src = dict(CPM.BLOCKS)
    nk = src['NEWK']
    ok = src['ONEK'].replace('0xFEAA', hex(KCAPS)).replace('LD H,0xFE', 'LD H,0x%02X' % (KTAB >> 8))
    ok = ok.replace('CALL 0xF69D', 'LD A,1' + NL + '         LD (' + hex(KHELD) + '),A' + NL + '         LD A,E' + NL + '         CALL KPUT')
    ok = ok.replace('OFKEY:   AND 0x0F', 'OFKEY:   JR ODONE' + NL + 'OFK0:    AND 0x0F')
    code, sym = asm(fill(MAIN_SRC) + fill(KSCAN_SRC) + nk + ok, STG)
    if STG + len(code) > VEC:
        raise SystemExit('1단계 코드가 너무 깁니다 (%d)' % len(code))
    img = bytearray(TBL + 4 - STG)
    img[:len(code)] = code
    img[VEC - STG] = sym['KIRQ'] & 255
    img[VEC + 1 - STG] = sym['KIRQ'] >> 8
    kt = bytearray(CPM.key_table())
    # 방향키: galaxian·galaga 의 X1 키 핸들러 뒤 해독기는 1F→오른쪽 1D→왼쪽 2C→위 1C→아래 (CP/M 의 1C→ 1D← 1E↑ 1F↓ 와 다름)
    swap = {0x1C: 0x1F, 0x1F: 0x1C, 0x1E: 0x2C}
    for i, v in enumerate(kt):
        kt[i] = swap.get(v, v)
    img[KTAB - STG:KTAB - STG + len(kt)] = kt
    img[TBL - STG:TBL - STG + 2] = struct.pack('<H', vec_slot)
    return bytes(img), sym



def d88_tracks(d):
    """D88 -> [(트랙, [(R, N, 데이터 위치, 길이)])] (트랙 위치표 순서)"""
    out = []
    for t in range(164):
        o = struct.unpack_from('<I', d, 0x20 + 4 * t)[0]
        if not o:
            continue
        p = o
        ns = struct.unpack_from('<H', d, p + 4)[0]
        secs = []
        for _ in range(ns):
            if p + 16 > len(d):
                raise SystemExit('D88 파일이 잘렸습니다')
            ln = struct.unpack_from('<H', d, p + 14)[0]
            secs.append((d[p + 2], d[p + 3], p + 16, ln))
            p += 16 + ln
        out.append((t, secs))
    return out


def is_std(t, secs):
    return t < 80 and len(secs) == 16 and sorted(s[0] for s in secs) == list(range(1, 17)) and all(s[1] == 1 and s[3] == 256 for s in secs)


def read_raw(path, data=None):
    """(원시 이미지, D88 정보). 균일 256B x 16 이면 정보 None.
    섞인 D88(1024B 섹터 등)이면 앞쪽의 표준 트랙만 원시로 주고, (원본 바이트, {논리 섹터: 파일 위치}) 를 같이 돌려준다 —
    부트 섹터와 IPL 이 읽는 본문은 표준 트랙 안에 있으므로 그 부분만 고치면 된다."""
    d = data if data is not None else open(path, 'rb').read()
    if not path.lower().endswith('.d88'):
        if len(d) % 4096:
            raise SystemExit('원시 디스크 크기가 이상합니다: %d' % len(d))
        return d, None
    trks = d88_tracks(d)
    raw = bytearray(b'\xE5' * (80 * 16 * 256))
    smap = {}
    n = 0
    for t, secs in trks:
        if t != n or not is_std(t, secs):
            break
        for r, _, fo, _ in secs:
            raw[(t * 16 + r - 1) * 256:(t * 16 + r) * 256] = d[fo:fo + 256]
            smap[t * 16 + r - 1] = fo
        n = t + 1
    if n == 0:
        raise SystemExit('트랙 0 이 표준(256바이트 x 16섹터)이 아닙니다 — 부트 섹터를 못 찾음')
    mixed = n != len(trks)
    return bytes(raw[:n * 16 * 256]), ((bytearray(d), smap) if mixed else None)


def mixed_d88(path):
    try:
        return read_raw(path)[1] is not None
    except SystemExit:                  # 표준 트랙이 없는 데이터 디스크: convert 가 그대로 내보냄
        return True


def convert(src, dst):
    log = []
    data = None
    rpath = src
    import x1flop_patch as FLP                          # MB8877 을 직접 쓰는 X1 디스크 라이브러리를 SD-1500A 용으로 교체 + SPC-1500 안전 규칙 (docs/09 §5)
    if src.lower().endswith('.d88'):
        data, plog = FLP.patch(open(src, 'rb').read(), src)
        log += plog
    else:                                               # 원시 이미지(.2d .dsk): 같은 패치기는 D88 위에서 일하므로 D88 로 감싸 고친 뒤 다시 원시로
        import tempfile
        import x1cpm2spc1500 as CPM
        raw0 = open(src, 'rb').read()
        if len(raw0) % 4096 == 0 and len(raw0) >= 4096:
            tf = tempfile.NamedTemporaryFile(suffix='.d88', delete=False)
            tf.close()
            try:
                CPM.write_d88(tf.name, bytearray(raw0))
                data, plog = FLP.patch(open(tf.name, 'rb').read(), src)
            finally:
                os.unlink(tf.name)
            log += plog
            rpath = os.path.splitext(src)[0] + '.d88'      # read_raw 가 D88 로 읽도록 (내용은 data)
    try:
        rawb, d88 = read_raw(rpath, data)
    except SystemExit as e:
        if src.lower().endswith('.d88') and '표준' in str(e):       # 표준 트랙이 없는 D88 = 데이터 디스크: 내용 그대로
            open(dst, 'wb').write(open(src, 'rb').read() if data is None else bytes(data))
            log.append('부팅 디스크가 아님(트랙 0 이 표준 모양이 아닌 데이터 디스크) — 내용을 그대로 내보냄 (같은 게임의 부팅 디스크 라이브러리가 읽음)')
            log.append('-> %s' % dst)
            return log
        raise
    raw = bytearray(rawb)
    orig = bytes(raw)
    if d88:
        log.append('섞인 섹터 크기 디스크: 표준 트랙 %d 개(%d 섹터)만 고치고 나머지는 그대로 둔 D88 로 내보냄' % (len(raw) // 4096, len(raw) // 256))
    b = raw[:256]
    if b[0] != 1 or bytes(b[0x0E:0x11]).upper() != b'SYS':
        if d88 or src.lower().endswith('.d88'):          # 부팅 디스크가 아닌 D88(데이터 디스크): 게임(부트 디스크의 라이브러리)이 읽으므로 내용은 그대로 내보냄
            open(dst, 'wb').write(open(src, 'rb').read() if data is None else bytes(data))
            log.append('부팅 디스크가 아님(데이터 디스크로 보고) — 내용을 그대로 내보냄 (같은 게임의 부팅 디스크 라이브러리가 읽음)')
            log.append('-> %s' % dst)
            return log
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
    # X1 보조 CPU(키보드) 공통 라이브러리: 비우기 대기·명령 보내기는 SPC-1500 에 보조 CPU 가 없어 영원히 기다리므로 바로 돌아오게 한다
    sub = {
        '보조 CPU 비우기 대기': ([0x01, 0x01, 0x1A, 0xED, 0x78, 0xE6, 0x20, 0x28, 0x07, 0x1B, 0x7A, 0xB3, 0x20, 0xF2, 0x18, 0x07, 0x01, 0x00, 0x19, 0xED, 0x78, 0x18, 0xE6]),
        '보조 CPU 명령 보내기': ([0xC5, 0xF5, 0xCD, None, None, 0xF1, 0x01, 0x00, 0x19, 0xED, 0x79, 0xC1, 0xC9]),
    }
    for name, sig in sub.items():
        hits = []
        for i in range(a, e - len(sig)):
            if all(x is None or raw[i + k] == x for k, x in enumerate(sig)):
                hits.append(i)
        for i in hits:
            if name.startswith('보조 CPU 비우기'):
                i -= 3                                       # 앞의 LD DE,nnnn (3바이트)부터가 루틴 시작
            raw[i] = 0xC9
        if hits:
            log.append('패치: %s -> RET (%d 곳)' % (name, len(hits)))
    # 키보드 인터럽트: X1 게임은 IM 2 + 보조 CPU 에서 키 패킷을 읽는 핸들러를 쓴다. SPC-1500 에는 보조 CPU 가 없어 인터럽트 벡터가 엉뚱한 곳을 가리키므로
    # (1) 벡터 표를 우리 쪽(I=FA)으로 옮기고, (2) 보조 CPU 에서 읽는 루틴을 SPC-1500 키 행렬에서 만든 패킷을 돌려주는 코드로 바꾼다.
    # 우리 코드는 부팅 때 먼저 올라가는 1단계 이미지(디스크의 쓰지 않는 섹터에 둠)에 넣고, 1단계가 원래 본문을 IPL ROM 의 섹터 읽기로 올린다.
    im2 = [0x21, None, None, 0x7C, 0xED, 0x47]
    rd = [0xC5, 0xCD, None, None, 0x01, 0x00, 0x19, 0xED, 0x78, 0xC1, 0xC9]
    def find(sig):
        out_ = []
        for i in range(a, e - len(sig)):
            if all(x is None or raw[i + k] == x for k, x in enumerate(sig)):
                out_.append(i)
        return out_
    h_im2, h_rd = find(list(im2)), find(list(rd))
    rd2 = [0xC5, 0x01, 0x01, 0x1A, 0xED, 0x78, 0xE6, 0x20, 0x20, 0xFA, 0x01, 0x00, 0x19, 0xED, 0x78, 0xC1, 0xC9]   # galaga/galaxian 형: 읽기 루틴이 한 덩이(PUSH BC … POP BC / RET)
    h_rd2 = [] if h_rd else find(rd2)
    if h_im2 and (h_rd or h_rd2):
        slot = raw[h_im2[0] + 1] | raw[h_im2[0] + 2] << 8
        # 1단계 이미지가 들어갈 쓰지 않는 섹터(연속 4개, 값이 한 가지로 채워진 것)를 찾는다
        img, sym = stage_image(start, size, load, exe, slot)
        nsec = (len(img) + 255) // 256
        spot = None
        gend = start + (size + 255) // 256                  # 게임 본문 섹터 범위 [start, gend) 밖의 빈 곳(앞쪽 먼저, 없으면 본문 뒤)
        cands = list(range(1, start - nsec + 1)) + list(range(gend, len(raw) // 256 - nsec + 1))
        for s0 in cands:
            chunk = raw[s0 * 256:(s0 + nsec) * 256]
            if len(set(chunk)) == 1 and chunk[0] in (0xFF, 0xE5, 0x00):
                spot = s0
                break
        if spot is None or load + size > STG:
            log.append('키보드 패치 못 함: 1단계를 둘 빈 섹터가 없거나 본문이 F900 을 넘음')
        else:
            raw[spot * 256:spot * 256 + len(img)] = img
            raw[h_im2[0] + 1:h_im2[0] + 3] = bytes([0x00, VEC >> 8])                  # LD HL,FA00 -> LD A,H / LD I,A  (벡터 표 = FAFF)
            if h_rd:
                raw[h_rd[0]:h_rd[0] + 3] = bytes([0xC3, sym['KRD'] & 255, sym['KRD'] >> 8])   # 보조 CPU 읽기 -> KRD
            else:                                                                            # 루틴 전체를 CALL KRD / RET 로
                raw[h_rd2[0]:h_rd2[0] + len(rd2)] = bytes([0xCD, sym['KRD'] & 255, sym['KRD'] >> 8, 0xC9]) + bytes(len(rd2) - 4)
            b2 = raw[:256]
            struct.pack_into('<HHHH', b2, 0x12, len(img), STG, STG, 0)
            struct.pack_into('<H', b2, 0x1E, spot)
            raw[:256] = b2
            log.append('패치: 키보드 인터럽트(SPC-1500 키 행렬 -> X1 키 패킷) — 1단계 이미지 %d 바이트를 섹터 %d~%d 에 둠, 게임 핸들러 칸 %04X' % (len(img), spot, spot + nsec - 1, slot))
    else:
        log.append('키보드 패치 안 함: X1 키 인터럽트 서명(IM 2 / 보조 CPU 읽기)을 못 찾음')
    if d88:
        out, smap = d88
        for idx, fo in smap.items():
            if raw[idx * 256:(idx + 1) * 256] != orig[idx * 256:(idx + 1) * 256]:
                out[fo:fo + 256] = raw[idx * 256:(idx + 1) * 256]
        raw = out
    open(dst, 'wb').write(bytes(raw))
    log.append('-> %s (%d 바이트)' % (dst, len(raw)))
    return log


def main():
    if len(sys.argv) < 2:
        print(__doc__)
        return 1
    src = sys.argv[1]
    mixed = src.lower().endswith('.d88') and mixed_d88(src)
    dst = sys.argv[2] if len(sys.argv) > 2 else os.path.splitext(src)[0] + ('_spc1500.d88' if mixed else '_spc1500.dsk')
    for line in convert(src, dst):
        print(line)
    return 0


if __name__ == '__main__':
    sys.exit(main())
