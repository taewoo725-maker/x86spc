#!/usr/bin/env python3
"""X1 카세트(.tap/.wav) -> SPC-1500 카세트 이미지(.tap, 바이트 하나 = 비트 하나 '0'/'1').

X1 와 SPC-1500 의 테이프 논리 형식은 같다(IPL ROM 로더 비교): 블록 = 파일럿(0 을 N 개, 1 을 N+2 개; 헤더 N=40, 본문 N=20)
 + (8비트 MSB 먼저 + 뒤따르는 펄스 1개) x 바이트 + 1 인 비트 수(16비트, 상위 먼저). 헤더 128바이트: +0 종류, +1.. 이름, +0x12 크기, +0x14 적재, +0x16 실행.
다른 것은 펄스 폭뿐이므로, 풀어낸 바이트로 SPC-1500 비트열을 다시 만들면 SPC-1500 의 카세트 시스템(부팅 메뉴 C)이 읽는다.
사용: python x1tap2spc1500.py game.tap [out.tap] [--ank8 ank8.rom]   (X1 의 8x8 ANK 글꼴 ROM: PCG 로 글자를 그리는 게임용. .tap 옆의 ank8.rom 은 자동 사용)   (--dsk out.dsk 는 옛 방식: 부팅 디스크)"""
import os, re, struct, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import x1tap2bin as T
from z80asm_mini import asm
import x1cpm2spc1500 as CPM
import x1disk2spc1500 as DISKC


def apply_patches(name, load, body, sym):
    """알려진 게임 패치 (바이트 서명이 맞을 때만). 패치했으면 바뀐 본문, 아니면 None"""
    return patch_bat(body, sym)


KVEC = 0xF5FF            # IM 2 벡터 표(I=F5, 버스 값 FF): 키 스캔 인터럽트 핸들러 주소 (게임이 안 쓰는 F580~F6FF 안)
KCODE = 0xF601           # 키 스캔 코드 (벡터 바로 뒤)
KTAB = 0xF400            # 키표·변수: 본문 끝(F2F3) 뒤, 게임이 안 쓰는 자리
KPREV = 0xF4A0
KCAPS = 0xF4AA
KSP = 0xF4AC


ARROW_DIGITS = False     # True 면 커서키를 숫자 8·2·4·6 으로 보냄 (게임이 숫자키패드 방향을 읽을 때)


def keyboard_block():
    """SPC-1500 키 행렬을 읽어 게임의 키 링버퍼(0B0F 가 쓰는 것)에 ASCII 를 넣는 코드. X1 CP/M 변환기의 키 스캔과 같은 코드."""
    src = dict(CPM.BLOCKS)
    NL = chr(10)
    ks = src['KSCAN'].replace('0xFEA0', hex(KPREV)).replace('LD HL,(0xEA66)' + NL, '')
    nk = src['NEWK']
    ok = src['ONEK'].replace('0xFEAA', hex(KCAPS)).replace('LD H,0xFE', 'LD H,0x%02X' % (KTAB >> 8)).replace('CALL 0xF69D', 'CALL 0x0B0F')
    ok = ok.replace('CALL 0x0B0F', 'LD (0x0016),A' + NL + '         XOR A' + NL + '         LD (0x0017),A' + NL + '         CALL 0x0B0F')     # X1 핸들러가 남기는 '마지막 키' (게임이 폴링으로 읽음)
    ks = ks.replace('         POP DE' + NL + '         POP BC', ('         LD HL,' + hex(KPREV + 1) + NL + '         LD B,9' + NL + '         XOR A' + NL + 'KANYL:   OR (HL)' + NL +
                    '         INC HL' + NL + '         DJNZ KANYL' + NL + '         OR A' + NL + '         JR NZ,KANYE' + NL + '         LD (0x0016),A' + NL +
                    'KANYE:   POP DE' + NL + '         POP BC'))      # 눌린 키가 하나도 없으면 마지막 키를 지움
    ok = ok.replace('OFKEY:   AND 0x0F', 'OFKEY:   JR ODONE' + NL + 'OFK0:    AND 0x0F')
    wrap = ('KIRQ:    LD (' + hex(KSP) + '),SP' + NL + '         LD SP,0xF580' + NL + '         PUSH AF' + NL + '         PUSH BC' + NL + '         PUSH DE' + NL + '         PUSH HL' + NL + '         CALL KSCAN' + NL +
            '         POP HL' + NL + '         POP DE' + NL + '         POP BC' + NL + '         POP AF' + NL + '         LD SP,(' + hex(KSP) + ')' + NL + '         EI' + NL + '         RETI' + NL +
            'KMSK:    PUSH AF' + NL + '         AND 0x3F' + NL + '         LD (0x002B),A' + NL + '         POP AF' + NL + '         RET' + NL +
            'KCLR:    IN A,(C)' + NL + '         LD BC,0x1A03' + NL + '         LD A,0x0A' + NL + '         OUT (C),A' + NL + '         EI' + NL + '         RET' + NL)   # 게임 스택 아래를 건드리지 않게 전용 스택
    code, sym = asm(wrap + ks + nk + ok, KCODE)
    assert KCODE + len(code) <= 0xF700, len(code)
    blk = bytes([sym['KIRQ'] & 255, sym['KIRQ'] >> 8]) + code            # F5FF 부터: 벡터(2) + 코드
    tab = bytearray(KSP + 2 - KTAB)
    tab[:160] = CPM.key_table()
    if ARROW_DIGITS:
        for (r, b), ch in (((1, 1), '6'), ((2, 1), '4'), ((3, 1), '8'), ((4, 1), '2')):      # Right, Left, Up, Down
            tab[(r * 8 + b) * 2] = tab[(r * 8 + b) * 2 + 1] = ord(ch)
    return blk, bytes(tab), sym


def patch_bat(body, sym):
    """'BAT' (X1 카세트 게임) 용: 키보드를 SPC-1500 행렬로, 보조 CPU 대기·명령 제거"""
    global ARROW_DIGITS
    body = bytearray(body)
    if not (len(body) > 0xC05 and body[0xBFE:0xC02] == bytes([1, 0, 0, 0xF3]) and body[0x1FE:0x201] == bytes([0x21, 0x50, 0x00]) and body[0x1D7:0x1DA] == bytes([1, 1, 0x1A]) and body[0xB40] == 0xC5):
        return None
    # 그래픽 지우기: 8255 PC5 를 올려 '더블 액세스'(포트 0000~3FFF 쓰기 = 그래픽 3면에 같이 씀)를 켠다. 더블 액세스 중 8255 쓰기는 8255 에 안 닿고(MAME 와 같음)
    # I/O 읽기가 해제하므로, 끝의 IN 뒤에 PC5 를 내리는 쓰기를 해야 다음 지우기 때 0->1 에지가 생긴다. 또 BSR 과 DI 사이에 인터럽트(키 스캔의 IN)가 끼면 해제되므로 DI 를 앞으로.
    assert body[0xBF4:0xC02] == bytes([1, 3, 0x1A, 0x3E, 0x0B, 0xED, 0x79, 0x3D, 0xED, 0x79, 1, 0, 0, 0xF3]) and body[0xC53:0xC57] == bytes([0xED, 0x78, 0xFB, 0xC9])
    body[0xBF4:0xC02] = bytes([0xF3, 1, 3, 0x1A, 0x3E, 0x0A, 0xED, 0x79, 0x3C, 0xED, 0x79, 1, 0, 0])   # DI; PC5 내림(0A) -> 올림(0B): 반드시 0->1 에지가 생기게
    body[0xC53:0xC57] = bytes([0xC3, sym['KCLR'] & 255, sym['KCLR'] >> 8, 0])
    # 글자 속성의 비트 6(세로 두 배)·7(가로 두 배)은 X1 전용: SPC-1500 에서는 비트 6 이 다른 글꼴 묶음 선택이라 글자가 기호로 나옴 -> 속성을 저장할 때 0x3F 로 가림
    for a_ in (0xBC9, 0x322F, 0x3293, 0x3763, 0x37C5):
        assert body[a_:a_ + 3] == bytes([0x32, 0x2B, 0x00]), hex(a_)
        body[a_:a_ + 3] = bytes([0xCD, sym['KMSK'] & 255, sym['KMSK'] >> 8])
    ARROW_DIGITS = True                                   # 이 게임은 방향을 숫자 8·2·4·6 으로 읽음 -> SPC-1500 의 커서키를 그 숫자로
    body[0x1D7:0x1DA] = bytes([0xC3, 0xEE, 0x01])        # 보조 CPU 비우기 대기 건너뜀
    body[0xB40] = 0xC9                                    # 보조 CPU 명령 보내기 = 즉시 반환
    body[0x1FF:0x201] = bytes([0x00, KVEC >> 8])           # IM 2 의 I 레지스터 = F5 (LD HL,0050 -> LD HL,F500; 뒤의 LD A,H / LD I,A 가 씀)
    return bytes(body)

LOADER = 0xF500          # IPL 변수(F800~)·게임 영역 사이의 빈 자리


def make_bootstrap(files, exe, stage=None):
    """IPL 카세트 부팅(메뉴 C)이 0번지에 올리는 128바이트: 자기를 F500 으로 옮긴 뒤 IPL ROM 의 블록 읽기(21B0)로 모든 파일을 적재 주소에 올리고 실행 주소로 뛴다."""
    NL = chr(10)
    tab = ''.join('        DW 0x%04X,0x%04X' % (ld, sz) + NL for ld, sz in files) + '        DW 0,0' + NL
    body = '''
        LD SP,0xFFE0
        LD BC,0x1D00
        OUT (C),A
%s        LD HL,TAB
L1:     LD E,(HL)
        INC HL
        LD D,(HL)
        INC HL
        LD C,(HL)
        INC HL
        LD B,(HL)
        INC HL
        LD A,B
        OR C
        JR Z,DONE
        PUSH HL
        EX DE,HL
        CALL 0x21B0
        POP HL
        JR L1
DONE:   DI
        LD BC,0x1E00
        OUT (C),A
        JP 0x%04X
TAB:
''' % (('        LD HL,0x%04X' + NL + '        LD BC,0x%04X' + NL + '        CALL 0x21B0' + NL + '        CALL 0x%04X' + NL) % (stage[0], stage[1], stage[0]) if stage else '', exe) + tab
    lo, _ = asm(body, LOADER)
    stub_src = '''
        DI
        LD HL,0x%04X
        LD DE,0x%04X
        LD BC,0x%04X
        LDIR
        JP 0x%04X
''' 
    n_stub = len(asm(stub_src % (0, 0, 0, 0), 0)[0])
    stub = asm(stub_src % (n_stub, LOADER, len(lo), LOADER), 0)[0]
    out = stub + lo
    if len(out) > 128:
        raise SystemExit('부트스트랩이 128바이트를 넘습니다 (%d) — 파일이 너무 많음' % len(out))
    return out + bytes(128 - len(out))


STAGE = 0x8000           # 시작 전 PCG 채우기 코드+글꼴 (곧 본문이 덮어씀)


def pcg_stage(font):
    """X1 ANK 8x8 글꼴(2048바이트)을 SPC-1500 PCG 3면에 같은 비트로 올리는 코드 + 글꼴. CRTC R9=7(8줄)로 맞추고, PCG 대상 칸(0x7FF)의 속성 0x20 / 글자 코드를 돌려 가며 쓴다."""
    NL = chr(10)
    src = '''
        LD BC,0x1800
        LD A,9
        OUT (C),A
        INC C
        LD A,7
        OUT (C),A
        LD BC,0x27FF
        LD A,0x20
        OUT (C),A
        LD DE,FONT
        LD L,0
OUTR:   LD BC,0x37FF
        LD A,L
        OUT (C),A
        LD B,0x15
PLN:    PUSH DE
        LD C,0
        LD H,8
ROWL:   LD A,(DE)
        OUT (C),A
        INC DE
        INC C
        DEC H
        JR NZ,ROWL
        POP DE
        INC B
        LD A,B
        CP 0x18
        JR NZ,PLN
        LD A,E
        ADD A,8
        LD E,A
        JR NC,NXT
        INC D
NXT:    INC L
        JR NZ,OUTR
        LD BC,0x27FF
        XOR A
        OUT (C),A
        LD BC,0x37FF
        OUT (C),A
        RET
FONT:
'''
    code, _ = asm(src, STAGE)
    return code + bytes(font[:2048])


def block_bits(data, header):
    n = 40 if header else 20
    bits = '1' * n + '0' * n + '11'                    # SPC-1500: 1 이 N 개 -> 0 이 N 개 (X1 은 반대 순서) + 여분 펄스 1 + 시작 펄스 1
    for b in data:
        bits += format(b, '08b') + '1'
    cnt = sum(bin(b).count('1') for b in data) & 0xFFFF
    for b in (cnt >> 8, cnt & 255):
        bits += format(b, '08b') + '1'
    return bits


def tape_bits(files, stage_data=None, chain=(), keys_block=None):
    """files = [(X1 헤더 128바이트, 본문)]. 테이프 = [FCB 블록][부트스트랩 128바이트][본문들...][연쇄 적재: (머리 32바이트 블록, 본문 블록) 들]"""
    ents = [(h[0x14] | h[0x15] << 8, len(b)) for h, b in files]
    exe = files[0][0][0x16] | files[0][0][0x17] << 8
    bits = '0' * 22000                                  # 실제 SAVE 가 내는 것과 같은 길이의 0 비트 리더
    bits += block_bits(bytes(files[0][0]), True) + '0' * 11000
    bits += block_bits(make_bootstrap(ents, exe, (STAGE, len(stage_data)) if stage_data else None), False) + '0' * 11000
    if stage_data:
        bits += block_bits(stage_data, False) + '0' * 11000
    for hdr, body in files:
        bits += block_bits(body, False) + '0' * 11000
    for n, (hdr, body) in enumerate(chain):              # 연쇄 적재 파일: 적재기가 머리 32바이트 → (첫 파일은 키 루틴 덩어리) → 본문 순으로 읽음
        bits += block_bits(bytes(hdr[:0x20]), False) + '0' * 11000
        if n == 0 and keys_block:
            bits += block_bits(keys_block, False) + '0' * 11000
        bits += block_bits(body, False) + '0' * 11000
    return bits


def kbd_packet(body):
    """게임이 X1 보조 CPU 에서 키를 두 바이트(상태 D, 키 코드 E)로 읽는 형(IM 2 핸들러 안의 읽기 루틴)이면: IM 2 표 위치(I)를 FA 로, 읽기 루틴을 우리 KRD 로 바꾸고
    디스크 변환기의 키 인터럽트 단계(SPC-1500 키 행렬 스캔 → 게임 핸들러 호출)를 만들어 돌려준다. (본문, 단계 바이트열|None)"""
    b = bytearray(body)
    read_sig = bytes.fromhex('C5 01 01 1A ED 78 E6 20 20 FA 01 00 19 ED 78 C1 C9')    # PUSH BC / LD BC,1A01 / IN A,(C) / AND 20 / JR NZ / LD BC,1900 / IN A,(C) / POP BC / RET
    im2 = re.search(rb'\x21(..)\x7c\xed\x47', bytes(b), re.S)                         # LD HL,표 / LD A,H / LD I,A
    rd = bytes(b).find(read_sig)
    if not im2 or rd < 0:
        return body, None
    slot = im2.group(1)[0] | im2.group(1)[1] << 8
    img, sym = DISKC.stage_image(0, 256, 0, 0, slot, dval=0x00)
    b[im2.start() + 1:im2.start() + 3] = bytes([0x00, DISKC.VEC >> 8])                # LD HL,FA00 → I = FA (벡터 FAFF → KIRQ)
    b[rd:rd + len(read_sig)] = bytes([0xCD, sym['KRD'] & 255, sym['KRD'] >> 8, 0xC9]) + bytes(len(read_sig) - 4)
    print('  X1 키 패킷 읽기(%04X) → KRD, IM 2 표(%04X) → %04X 으로' % (rd, slot, DISKC.VEC & 0xFF00))
    return bytes(b), img


# 연쇄 적재 테이프: 첫 파일(적재기)이 자기 안의 X1 카세트 라이브러리(MB 없이 8255 포트 B bit1 을 직접 재는 루틴)로 다음 파일을 읽어 같은 주소 0100 에 덮어쓴다 (castle).
# SPC-1500 은 펄스 폭이 달라 그 루틴이 못 읽으므로, 라이브러리의 "머리 읽기"(A=4)·"본문 읽기"(A=8) 진입점을 IPL ROM 의 블록 읽기(21B0) 호출로 바꾸고,
# 테이프에는 [머리 앞 32바이트 블록][본문 블록] 을 파일마다 뒤에 이어 붙인다 (적재기가 HL=주소, BC=길이 로 부름).
CHAIN_ENT = bytes.fromhex('3E04 1802 3E08 D557 F3CD 08F3'.replace(' ', ''))     # LD A,4 / JR +2 / LD A,8 / PUSH DE / LD D,A / DI / CALL F308
CHAIN_COPY = [0x21, None, None, 0x11, None, None, 0x01, None, None, 0xED, 0xB0]    # LD HL,원본 / LD DE,복사 위치 / LD BC,길이 / LDIR


def chain_patch(body, load, keys=None):
    """첫 파일 body 안에서 연쇄 적재 라이브러리를 찾아 읽기 진입점 두 개를 IPL 블록 읽기로 바꾼다. 찾으면 (새 본문, 진입점 주소, 스텁 길이, 본문 안 위치) 아니면 None
    keys = (주소, 길이): 머리(32바이트) 읽기 직후 테이프의 다음 블록을 그 주소에 더 읽는다 — 이 시점은 적재기의 초기화가 끝난 뒤라 게임이 맨 위 메모리를 덮어쓰기 전에 올림"""
    b = bytearray(body)
    ent = bytes(b).find(CHAIN_ENT)
    if ent < 0:
        return None
    rt = None
    for i in range(len(b) - len(CHAIN_COPY)):
        if all(c is None or b[i + k] == c for k, c in enumerate(CHAIN_COPY)):
            src, dst, ln = b[i + 1] | b[i + 2] << 8, b[i + 4] | b[i + 5] << 8, b[i + 7] | b[i + 8] << 8
            a = load + ent
            if src <= a < src + ln:
                rt = dst + (a - src)
                break
    if rt is None:
        return None
    src_s = """
        JR S
        NOP
        NOP
        JR S
S:      LD (SAVSP),SP
        LD A,(SAVSP+1)
        CP 0x80
        JR NC,HI
        LD SP,0xFF80
HI:     DI
        LD (SAVBC),BC
        PUSH HL
        PUSH BC
        LD BC,0x1A01
        IN A,(C)
        AND 1
        CALL NZ,MTOG
        LD BC,0x1D00
        OUT (C),A
        POP BC
        POP HL
        CALL 0x21B0
        DI
@EXTRA
DONE:   LD BC,0x1E00
        OUT (C),A
        LD BC,0x1A01
        IN A,(C)
        AND 1
        CALL Z,MTOG
        LD SP,(SAVSP)
        XOR A
        RET
MTOG:   LD BC,0x1C00
        LD A,0x0F
        OUT (C),A
        LD BC,0x1B00
        IN A,(C)
        OR 0x80
        OUT (C),A
        AND 0x7F
        OUT (C),A
        RET
SAVSP:  DW 0
SAVBC:  DW 0
"""
    extra = ''
    if keys:                                             # 머리(BC=0020) 읽기 직후 다음 블록을 keys 주소에 더 읽음
        extra = """        LD BC,(SAVBC)
        LD A,B
        OR A
        JR NZ,DONE
        LD A,C
        CP 0x20
        JR NZ,DONE
        LD HL,0x%04X
        LD BC,0x%04X
        CALL 0x21B0
        DI
""" % keys
    src_s = src_s.replace('@EXTRA', extra)
    code, sym = asm(src_s, rt)
    if len(code) > 0xFC:
        return None
    b[ent:ent + len(code)] = code
    return bytes(b), rt, len(code), ent


SEND2 = bytes.fromhex('01011A57ED78E64020FA010019ED51C9')       # LD BC,1A01 / LD D,A / IN A,(C) / AND 40 / JR NZ / LD BC,1900 / OUT (C),D / RET   (castle 의 런타임 라이브러리)
RECV2 = bytes.fromhex('01011AED78E62020FA010019ED78C9')         # LD BC,1A01 / IN A,(C) / AND 20 / JR NZ / LD BC,1900 / IN A,(C) / RET
LIBJT = bytes.fromhex('C351AFC331B0')                           # 런타임 라이브러리 점프표(AF20 ...)


KEYS_RT = 0xA840         # castle: 게임 스택(A800 에서 아래로 자람) 위, 라이브러리(AC00~) 아래의 빈 자리 — 쓰기 지도(--wrmap)로 게임이 안 쓰는 것을 확인. FF00 은 게임이 시작 때 덮어씀(확인함)


def lib_keys(body):
    """castle 형: 런타임 라이브러리(파일 안 이미지가 부팅 때 옮겨져 AF20~ 에 올라감)의 X1 보조 CPU '보내기'·'받기'를 SPC-1500 키 행렬 읽기 루틴(KEYS_RT)으로 연결.
    키 루틴은 라이브러리 안(점프표 앞 영 구간 AEB0 이나 연쇄 적재기 자리 F133)에 두면 게임이 변수로 쓰다가 덮어써서(확인함) 맨 위 FF00 에 둔다.
    돌려주는 값: (새 본문, 키 루틴 바이트열) | None"""
    import x1flop_patch as FLP
    b = bytearray(body)
    s2, r2 = bytes(b).find(SEND2), bytes(b).find(RECV2)
    if bytes(b).find(LIBJT) < 0 or s2 < 0 or r2 < 0:
        return None
    code, sym = FLP.poll_code(KEYS_RT, FLP.POLL_KEYS_DIGITS)
    b[s2:s2 + 3] = bytes([0xC3, sym['GSEND'] & 255, sym['GSEND'] >> 8])
    b[r2:r2 + 3] = bytes([0xC3, sym['GRECV'] & 255, sym['GRECV'] >> 8])
    # 글자 쓰기 루틴이 범위 밖 좌표(게임이 계산한 엉뚱한 줄)로 BC 를 만들면 X1 에서는 없는 포트라 무해하지만 SPC-1500 에서는 1D00(ROM 선택) 등을 건드림 →
    # BC 의 위쪽 바이트를 20~3F 로 눌러 줌. 자리는 옛 '보내기' 루틴의 남은 13바이트(점프 뒤).
    pc = bytes(b).find(bytes.fromhex('2630 19 44 4D 3A14B1'.replace(' ', '')))   # LD H,30 / ADD HL,DE / LD B,H / LD C,L / LD A,(B114)
    if pc >= 0 and os.environ.get('X1_CLAMP'):           # 시험 결과 게임이 더 일찍 망가져(스택이 0038 로) 기본은 끔
        pass
    if pc >= 0 and os.environ.get('X1_CLAMP'):
        jt = bytes(b).find(LIBJT)
        delta = 0xAF20 - (0x100 + jt)                    # 파일 주소 → 런타임 주소 (점프표 = AF20; 적재 주소 0100 가정)
        clamp_off = s2 + 3
        clamp_rt = 0x100 + clamp_off + delta
        clamp = bytes([0x7C, 0xE6, 0x3F, 0xF6, 0x20, 0x47, 0x4D, 0x3A, 0x14, 0xB1, 0xC9])   # LD A,H / AND 3F / OR 20 / LD B,A / LD C,L / LD A,(B114) / RET
        b[clamp_off:clamp_off + len(clamp)] = clamp
        b[pc + 3:pc + 8] = bytes([0xCD, clamp_rt & 255, clamp_rt >> 8, 0x00, 0x00])
        print('  글자 쓰기 루틴의 BC 를 20~3F 쪽으로 눌러 줌(범위 밖 좌표가 1D00 ROM 선택 등을 건드리지 않게)')
    print('  런타임 라이브러리의 X1 보조 CPU 키 읽기 → SPC-1500 키 행렬 (키 루틴 %d 바이트를 %04X 에, 테이프의 별도 덩어리)' % (len(code), KEYS_RT))
    return bytes(b), code


def safe_rules(body, im2=True):
    """디스크 변환기와 같은 규칙 엔진(tools/x1rules.py)의 안전 규칙을 테이프 본문에 적용: X1 이 포트 전체에 0 을 쓰는 화면 지우기(1D/1E = ROM/RAM 선택까지 건드려
    ROM BASIC 으로 빠짐)·수직 귀선 대기 등. 남은 X1 전용 접근은 출력해서 어디를 더 고칠지 알림"""
    import x1flop_patch as FLP
    import x1rules as RU
    d = bytearray(body)
    secs = {(0, 0): (0, len(d))}
    lg = []
    RU.apply(d, secs, [RU.Rule(r, '기본') for r in FLP.SAFE_RULES], lg)
    ih = '%02X' % (KVEC >> 8)                          # IM 2 표 위치를 SPC-1500 IRQ(버스 FF)용 안전한 벡터(F5FF → EI/RETI)로
    lib = []
    for r in FLP.LIB_RULES:
        r = dict(r)
        for k in ('name', 'repl', 'note'):
            if k in r:
                r[k] = r[k].replace('{IH}', ih)
        lib.append(RU.Rule(r, '기본'))
    nim2 = RU.apply(d, secs, lib, lg) if im2 else 0             # im2=False: 키 패킷 연결이 이미 I=FA 로 바꿨으므로 건드리지 않음
    RU.scan(d, secs, lg)
    for line in lg:
        print('  ' + line)
    return bytes(d), nim2


def main():
    argv = sys.argv[1:]
    ank8 = None
    if '--ank8' in argv:
        k = argv.index('--ank8')
        ank8 = argv[k + 1]
        del argv[k:k + 2]
    crtc200 = '--crtc200' in argv                       # X1 그래픽(200줄·글자줄당 8줄)을 그리는 게임: 시작 전에 CRTC R9 = 7(글자 한 줄 8줄)로
    argv = [x for x in argv if x != '--crtc200']
    a = [x for x in argv if not x.startswith('--')]
    if not a:
        print(__doc__)
        return 1
    src = a[0]
    if ank8 is None:                                   # .tap 옆이나 이 프로그램 옆의 ank8.rom 을 자동으로 씀
        for d in (os.path.dirname(os.path.abspath(src)), os.path.dirname(os.path.abspath(sys.argv[0]))):
            if os.path.exists(os.path.join(d, 'ank8.rom')):
                ank8 = os.path.join(d, 'ank8.rom')
                break
    fl = T.files(src)
    kblk, ktab, ksym = keyboard_block()
    out = []
    used_kbd = False
    need_vec = False
    kbd_stage = None
    for hdr, body, ok in fl:
        name = bytes(hdr[1:14]).decode('ascii', 'replace').strip()
        load = hdr[0x14] | hdr[0x15] << 8
        exe = hdr[0x16] | hdr[0x17] << 8
        print('파일 %r 크기 %d 적재 %04X 실행 %04X 체크섬 %s' % (name, len(body), load, exe, 'OK' if ok else '불일치'))
        pb = apply_patches(name, load, body, ksym)
        if pb is not None:
            print('  패치 적용: 키보드(SPC-1500 행렬)·보조 CPU 대기 제거·화면 지우기')
            body = pb
            used_kbd = True
        else:                                          # 아는 게임이 아니면 SPC-1500 안전 규칙(포트 전체 지우기·vsync·IM 2 벡터 등)만 일반 적용하고 남은 X1 전용 접근을 보고
            body, kb = kbd_packet(body)                 # X1 보조 CPU 키 패킷(IM 2 + 1900 읽기) 형이면 SPC-1500 키 행렬로 연결
            if kb:
                kbd_stage = kb
            body, nim2 = safe_rules(body, im2=not kb)
            need_vec = need_vec or (nim2 > 0 and not kb)
        out.append((bytes(hdr), body))
    irq38 = False
    keys_code = None
    chain = []
    if len(out) >= 2:                                    # 첫 파일이 연쇄 적재기면 나머지 파일은 부팅 때 올리지 않고 테이프 뒤쪽에 이어 붙임
        b0 = out[0][1]
        lk = lib_keys(b0)                                # 런타임 라이브러리형 X1 키 읽기(castle)
        if lk:
            b0, keys_code = lk
            irq38 = True
        cp = chain_patch(b0, out[0][0][0x14] | out[0][0][0x15] << 8, (KEYS_RT, len(keys_code)) if keys_code else None)
        if cp:
            body0, rt, stub_len, ent = cp
            out[0] = (out[0][0], body0)
            chain = out[1:]
            out = out[:1]
            print('연쇄 적재 테이프: 첫 파일의 X1 카세트 읽기(%04X)를 IPL 블록 읽기로 바꾸고 나머지 %d 파일은 테이프 뒤에 이어 붙임' % (rt, len(chain)))
    if irq38:                                            # EI 한 채 도는 게임: SPC-1500 의 60Hz IRQ(IM 0/1 모두 RST 38)가 게임 쪽 0038(엉뚱한 자료)로 뛰지 않게 EI/RETI 를 둠
        h = bytearray(out[0][0])
        h[0x12:0x14] = struct.pack('<H', 3)
        h[0x14:0x16] = struct.pack('<H', 0x0038)
        out.append((bytes(h), bytes([0xFB, 0xED, 0x4D])))
        print('0038 에 EI/RETI 를 넣음 (60Hz IRQ 안전)')
    if used_kbd:
        kblk, ktab, ksym = keyboard_block()           # ARROW_DIGITS 가 정해진 뒤 표를 다시 만듦
        for addr, data in ((KTAB, ktab), (KVEC, kblk)):
            h = bytearray(out[0][0])
            h[0x12:0x14] = struct.pack('<H', len(data))
            h[0x14:0x16] = struct.pack('<H', addr)
            out.append((bytes(h), data))
    if kbd_stage and not used_kbd:                       # 키 인터럽트 단계(키 스캔 → 게임의 X1 키 핸들러)를 테이프에 같이 올림
        h = bytearray(out[0][0])
        h[0x12:0x14] = struct.pack('<H', len(kbd_stage))
        h[0x14:0x16] = struct.pack('<H', DISKC.STG)
        out.append((bytes(h), kbd_stage))
        print('SPC-1500 키 행렬 → X1 키 패킷 인터럽트 단계(%04X~, %d 바이트)를 넣음' % (DISKC.STG, len(kbd_stage)))
    if need_vec and not used_kbd:                      # 일반 게임의 IM 2: 벡터 F5FF → F601(EI/RETI) 한 덩이를 같이 올림 (SPC-1500 60Hz IRQ 가 게임 쪽 엉뚱한 표를 읽지 않게)
        h = bytearray(out[0][0])
        vec = bytes([KCODE & 255, KCODE >> 8, 0xFB, 0xED, 0x4D])
        h[0x12:0x14] = struct.pack('<H', len(vec))
        h[0x14:0x16] = struct.pack('<H', KVEC)
        out.append((bytes(h), vec))
        print('IM 2 안전 벡터(F5FF → EI/RETI)를 넣음')
    stage = None
    if ank8 and used_kbd:
        font = open(ank8, 'rb').read()
        if len(font) < 2048:
            raise SystemExit('ank8.rom 이 2048바이트보다 작습니다')
        stage = pcg_stage(font)
        print('X1 ANK 8x8 글꼴(%s)을 PCG 에 올리는 단계를 넣음' % ank8)
    if crtc200 and stage is None:
        stage = asm('''
        LD BC,0x1800
        LD A,9
        OUT (C),A
        INC C
        LD A,7
        OUT (C),A
        RET
''', STAGE)[0]
        print('CRTC R9 = 7(8줄 글자) 단계를 넣음')
    dst = a[1] if len(a) > 1 else os.path.splitext(src)[0] + '_spc1500.tap'
    open(dst, 'wb').write(tape_bits(out, stage, chain, keys_code if chain else None).encode('ascii'))
    print('->', dst)
    return 0


if __name__ == '__main__':
    sys.exit(main())
