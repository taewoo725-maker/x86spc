#!/usr/bin/env python3
# 만든이: KimTaeWoo
# x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE)
"""X1 게임의 "디스크 라이브러리"(MB8877 을 직접 쓰는 읽기·상태 루틴)를 SD-1500A(µPD765A) 용으로 바꿔 끼우는 Z80 코드.
   X1 디스크 라이브러리의 호출 규약(dome 로 확인, docs/09):
     읽기   : C = 드라이브(0/1), D = 트랙(bit0 = 면, 나머지 = 실린더), E = 섹터 번호(ID 의 R 아래 4비트),
              B = ID 의 R 위 4비트(= 디스크 번호, FF = 아무거나), HL = 읽어 넣을 주소. 1024 바이트(N=3) 섹터.
              돌아올 때 HL DE BC 보존, 성공이면 캐리 0, 실패면 캐리 1 + A = 오류(01 준비 안 됨, 02 쓰기 방지, 04 섹터 없음, 08 그 밖)
     상태   : C = 드라이브. A = 상태(bit1 쓰기 방지, bit2 1024B 형식 아님), B = 디스크 번호(ID R 위 4비트)
     쓰기·포맷 : 쓰기 방지로 돌려보냄(이 모드의 디스크는 읽기 전용)
   SD-1500A 규약은 IPL ROM(docs/08 §6.12): 0800 주 상태, 0801 데이터, 0C00 제어(bit0 A, bit1 B, bit2 준비 시작 펄스, bit3 TC),
   FDC 유닛 번호 = 드라이브 + 1.
   make(base) -> (코드 바이트열, {기호: 주소})  : 코드는 base 에 올라간다. 진입점 기호: READ, STATUS, WRITE
"""
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from z80asm_mini import asm          # noqa: E402

SRC_A = """
; ===== 진입점: 읽기 =====
READ:
         DB 0xED,0x57         ; LD A,I (P/V = IFF2)
         LD A,0
         JP PO,RIF
         INC A
RIF:      LD (V_IFF),A
         DI
         PUSH HL
         PUSH DE
         PUSH BC
         LD (V_DEST),HL
         LD A,C
         LD (V_DRV),A
         LD A,D
         AND 1
         ADD A,A
         ADD A,A
         LD (V_HD),A          ; 머리 비트 (bit2)
         LD A,D
         SRL A
         LD (V_CYL),A
         LD A,E
         AND 0x0F
         LD (V_SEC),A
         LD A,B
         LD (V_CHK),A
         CALL SEL
         JP C,E_NOTRDY
         CALL POS             ; 시크 (필요하면 복구)
         JP C,E_NOSEC
         CALL RDID
         JP C,E_NOSEC
         LD A,(V_IDN)
         CP 3
         JP NZ,E_NOSEC
         LD A,(V_CHK)
         CP 0xFF
         JR Z,RD1
         ADD A,A
         ADD A,A
         ADD A,A
         ADD A,A
         LD B,A
         LD A,(V_IDR)
         AND 0xF0
         CP B
         JR Z,RD1
         OR 0x80
         JP EFAIL             ; 디스크 번호 불일치: 80|위 4비트
RD1:     LD A,(V_IDR)
         AND 0xF0
         LD B,A
         LD A,(V_SEC)
         OR B
         LD (V_WANT),A
         ; READ DATA
         LD A,0x46
         CALL WRB
         CALL HDUS
         CALL WRB
         LD A,(V_IDC)
         CALL WRB
         LD A,(V_IDH)
         CALL WRB
         LD A,(V_WANT)
         CALL WRB
         LD A,3
         CALL WRB
         LD A,(V_WANT)
         CALL WRB             ; EOT = R
         LD A,0x1B
         CALL WRB
         LD A,0xFF
         CALL WRB
         LD HL,(V_DEST)
         LD DE,1024
         LD BC,0x0800
RDLP:    IN A,(C)
         RLCA
         JR NC,RDLP
         AND 0x40             ; 실행 단계가 끝났나 (EXM)
         JR Z,RDEND
         INC C
         IN A,(C)
         LD (HL),A
         DEC C
         INC HL
         DEC DE
         LD A,D
         OR E
         JR NZ,RDLP
RDEND:   CALL TC
         CALL RES7
         LD A,(V_ST0)
         AND 0xC0
         JP Z,OK
         CP 0x40
         JP NZ,E_OTHER
         LD A,(V_ST1)
         AND 0x7F             ; EN(트랙 끝)만 있으면 정상
         JP Z,OK
         AND 0x04
         JP NZ,E_NOSEC
E_OTHER: LD A,8
         JP EFAIL
E_NOSEC: LD A,4
         JP EFAIL
E_NOTRDY:LD A,1
EFAIL:   POP BC               ; A = 오류 코드 (POP 은 A 를 안 건드림)
         POP DE
         POP HL
         SCF
         JP FIN
OK:      POP BC
         POP DE
         POP HL
         XOR A
         JP FIN

; ===== 도우미 =====
WRB:     PUSH BC              ; A 를 FDC 에 (RQM=1, DIO=0 대기)
         PUSH AF
         LD BC,0x0800
WB1:     IN A,(C)
         XOR 0x80
         AND 0xC0
         JR NZ,WB1
         POP AF
         INC C
         OUT (C),A
         POP BC
         RET
RDB:     PUSH BC              ; FDC 에서 A 로 (RQM=1, DIO=1 대기)
         LD BC,0x0800
RB1:     IN A,(C)
         CPL
         AND 0xC0
         JR NZ,RB1
         INC C
         IN A,(C)
         POP BC
         RET
HDUS:    LD A,(V_DRV)         ; A = (머리<<2) | (드라이브+1)
         INC A
         LD B,A
         LD A,(V_HD)
         OR B
         RET
TC:      LD A,(V_CTL)         ; 터미널 카운트 펄스 (제어 bit3)
         OR 8
         LD BC,0x0C00
         OUT (C),A
         XOR 8
         OUT (C),A
         RET
RES7:    CALL RDB             ; 결과 7바이트 ST0 ST1 ST2 C H R N
         LD (V_ST0),A
         CALL RDB
         LD (V_ST1),A
         CALL RDB
         CALL RDB
         CALL RDB
         CALL RDB
         CALL RDB
         RET
"""

SRC_B = """
; ===== 진입점: 상태 =====
STATUS:
         DB 0xED,0x57         ; LD A,I (P/V = IFF2)
         LD A,0
         JP PO,SIF
         INC A
SIF:      LD (V_IFF),A
         DI
         PUSH HL
         PUSH DE
         PUSH BC
         LD A,C
         LD (V_DRV),A
         XOR A
         LD (V_E),A
         LD (V_HD),A
         LD A,1
         LD (V_CYL),A
         CALL SEL
         JR C,ST_NR
         LD A,0xFF
         LD (V_PCN0),A
         LD (V_PCN1),A        ; 위치 모름 → 복구부터
         ; SENSE DRIVE STATUS
         LD A,4
         CALL WRB
         CALL HDUS
         CALL WRB
         CALL RDB
         AND 0x40
         JR Z,ST1
         LD A,2
         LD (V_E),A
ST1:     CALL POS
         JR C,ST_NOID
         CALL RDID
         JR C,ST_NOID
         LD A,(V_IDN)
         CP 3
         JR Z,ST2
ST_NOID: LD A,(V_E)
         OR 4
         LD (V_E),A
         XOR A
         LD (V_IDR),A
ST2:     LD A,(V_IDR)
         RRCA
         RRCA
         RRCA
         RRCA
         AND 0x0F
         LD (V_BHI),A
         POP BC
         LD B,A
         POP DE
         POP HL
         LD A,(V_E)
         OR A
         JP FIN
ST_NR:   POP BC
         POP DE
         POP HL
         LD A,1
         SCF
         JP FIN

; ===== 진입점: 쓰기·포맷 (쓰기 방지로 돌려보냄) =====
WRITE:   LD A,2
         SCF
         RET

; ===== 인터럽트 복원 (들어올 때 켜져 있었을 때만 EI) =====
FIN:     PUSH AF
         LD A,(V_IFF)
         OR A
         JR Z,FIN1
         POP AF
         EI
         RET
FIN1:    POP AF
         RET

; ===== 드라이브 선택 =====
SEL:     LD A,(V_DRV)         ; 드라이브 선택 + 준비 검사 (IPL 0x03AB 와 같은 방식). 캐리 1 = 준비 안 됨
         OR A
         LD A,1
         JR Z,SEL1
         LD A,2
SEL1:    OR 4
         LD (V_CTL),A
         LD HL,0x0300
SEL2:    LD BC,0x0C00
         LD A,(V_CTL)
         AND 0xFB
         OUT (C),A
         NOP
         NOP
         OR 4
         OUT (C),A
         NOP
         NOP
         IN A,(C)
         AND 2
         JR NZ,SELOK
         PUSH HL
         LD HL,0x00A5
SEL3:    INC L
         DEC L
         DEC L
         JR NZ,SEL3
         POP HL
         DEC HL
         LD A,H
         OR L
         JR NZ,SEL2
         SCF
         RET
SELOK:   OR A
         RET
; ===== 인터럽트 대기·복구 =====
WINT:    LD BC,0x0C00        ; FDC 인터럽트(bit0) 대기. 시간 초과면 캐리 1
         LD HL,0xFFFF
WI1:     IN A,(C)
         AND 1
         RET NZ               ; (캐리는 AND 가 0 으로 만듦)
         DEC HL
         LD A,H
         OR L
         JR NZ,WI1
         SCF
         RET
SENSEI:  LD A,8               ; SENSE INTERRUPT STATUS → V_ST0, 현재 실린더 V_PCN
         CALL WRB
         CALL RDB
         LD (V_ST0),A
         CALL RDB
         LD (V_PCN),A
         RET
; ===== 헤드 되돌리기 (RECAL) =====
RECAL:   LD A,7
         CALL WRB
         LD A,(V_DRV)
         INC A
         CALL WRB
         CALL WINT
         RET C
         CALL SENSEI
         LD A,(V_ST0)
         AND 0xF8
         CP 0x20              ; 정상 종료(SE)만
         JR NZ,RECERR
         XOR A
         RET
RECERR:  SCF
         RET
; ===== 시크 =====
POS:     LD A,(V_DRV)         ; 목표 실린더 V_CYL 로 (현재 위치를 모르면 먼저 복구). 캐리 1 = 실패
         OR A
         LD HL,V_PCN0
         JR Z,POS1
         INC HL
POS1:    LD A,(HL)
         CP 0xFF
         JR NZ,POS2
         PUSH HL
         CALL RECAL
         POP HL
         RET C
         LD (HL),0
POS2:    LD A,(V_CYL)
         CP (HL)
         JR Z,POSOK
         LD (HL),A
         PUSH HL
         LD A,0x0F
         CALL WRB
         LD A,(V_DRV)
         INC A
         CALL WRB
         LD A,(V_CYL)
         CALL WRB
         CALL WINT
         POP HL
         JR C,POSBAD
         PUSH HL
         CALL SENSEI
         POP HL
         LD A,(V_ST0)
         AND 0xF8
         CP 0x20
         JR NZ,POSBAD
POSOK:   OR A
         RET
POSBAD:  LD (HL),0xFF
         SCF
         RET
; ===== READ ID =====
RDID:    LD A,0x4A           ; READ ID → V_IDC V_IDH V_IDR V_IDN. 캐리 1 = 실패
         CALL WRB
         CALL HDUS
         CALL WRB
         CALL RDB
         LD (V_ST0),A
         CALL RDB
         LD (V_ST1),A
         CALL RDB
         CALL RDB
         LD (V_IDC),A
         CALL RDB
         LD (V_IDH),A
         CALL RDB
         LD (V_IDR),A
         CALL RDB
         LD (V_IDN),A
         LD A,(V_ST0)
         AND 0xC0
         RET Z
         SCF
         RET

; ===== 변수 =====
V_DRV:   DB 0                 ; V_DRV~V_DEST 는 gall force 형이 인자 블록을 한 번에 복사하는 순서(드라이브 면 실린더 섹터 주소)
V_HD:    DB 0
V_CYL:   DB 0
V_SEC:   DB 0
V_DEST:  DW 0
V_CHK:   DB 0
V_WANT:  DB 0
V_CTL:   DB 0
V_ST0:   DB 0
V_ST1:   DB 0
V_PCN:   DB 0
V_PCN0:  DB 0xFF
V_PCN1:  DB 0xFF
V_IDC:   DB 0
V_IDH:   DB 0
V_IDR:   DB 0
V_IDN:   DB 0
V_E:     DB 0
V_BHI:   DB 0
V_IFF:   DB 0
"""


SRC_S = """
; ===== 진입점: 스택 인자 라이브러리 읽기 (gall force 형) =====
; 원래 라이브러리가 (@P) 부터 채워 둔 인자를 읽는다: +0 드라이브, +1 면(bit0), +2 실린더, +3 섹터 R, +4~5 읽어 넣을 주소.
; 섹터 크기는 ID 의 N(128<<N)을 따른다 (부트 256바이트, 데이터 1024바이트가 섞여 있음). 돌아온 뒤 호출쪽은 오류를 보지 않으므로 재시도만 한다.
SREAD:   DB 0xED,0x57
         LD A,0
         JP PO,SRIF
         INC A
SRIF:    LD (V_IFF),A
         DI
         PUSH HL
         PUSH DE
         PUSH BC
         LD HL,@P
         LD DE,V_DRV
         LD BC,6
         LDIR
         LD A,(V_DRV)
         AND 1
         LD (V_DRV),A
         LD A,(V_HD)
         AND 1
         ADD A,A
         ADD A,A
         LD (V_HD),A
         LD A,5
         LD (V_E),A
SRTRY:   CALL SEL
         JR C,SRBAD
         CALL POS
         JR C,SRBAD
         CALL SRD
         JR NC,SRDONE
SRBAD:   LD A,(V_E)
         DEC A
         LD (V_E),A
         JR NZ,SRTRY
SRDONE:  POP BC
         POP DE
         POP HL
         XOR A
         JP FIN
SRD:     LD A,(V_CYL)          ; 섹터 크기: 실린더 0(부트 트랙)은 256바이트(N=1), 나머지는 1024바이트(N=3) — 이 디스크의 모양
         OR A
         LD DE,256
         LD A,1
         JR Z,SRN2
         LD DE,1024
         LD A,3
SRN2:    LD (V_IDN),A
         LD A,0x46
         CALL WRB
         CALL HDUS
         CALL WRB
         LD A,(V_CYL)
         CALL WRB
         LD A,(V_HD)
         RRCA
         RRCA
         CALL WRB
         LD A,(V_SEC)
         CALL WRB
         LD A,(V_IDN)
         CALL WRB
         LD A,(V_SEC)
         CALL WRB
         LD A,0x1B
         CALL WRB
         LD A,0xFF
         CALL WRB
         LD HL,(V_DEST)
         LD BC,0x0800
SRLP:    IN A,(C)
         RLCA
         JR NC,SRLP
         AND 0x40
         JR Z,SREND
         INC C
         IN A,(C)
         LD (HL),A
         DEC C
         INC HL
         DEC DE
         LD A,D
         OR E
         JR NZ,SRLP
SREND:   CALL TC
         CALL RES7
         LD A,(V_ST0)
         AND 0xC0
         RET Z
         CP 0x40
         JR NZ,SRDF
         LD A,(V_ST1)
         AND 0x7F
         RET Z
SRDF:    SCF
         RET
RECAL:   XOR A                 ; 복구는 생략: 부트(IPL)가 헤드를 실린더 0 에 둔 채 넘겨줌 (이 로더는 실린더 0 부트 뒤에 읽음)
         RET

"""


SRC_I = """
; ===== 인터럽트 응답 (IM 2 벡터가 가리키는 곳) =====
IHAND:   EI
         RETI
"""


def _key_src():
    """X1 보조 CPU 의 키 읽기(E6 명령: 응답 두 바이트 = 상태 B, 키 코드 C)를 SPC-1500 키 행렬(포트 1900+행)로 흉내 내는 조각.
       키 표는 tools/x1cpm2spc1500.py 의 KM(행렬 → X1 글자). 커서 키는 X1 숫자판 방향(8 위·2 아래·4 왼쪽·6 오른쪽)으로 (BAT 변환과 같음).
       상태 B: bit1 = 1 이면 눌린 키 없음 (dome 의 사용처로 추정)."""
    import x1cpm2spc1500 as CPM
    arrow = {0x1C: ord('6'), 0x1D: ord('4'), 0x1E: ord('8'), 0x1F: ord('2')}
    tab = [bytearray(80), bytearray(80)]
    for r in range(10):
        for b in range(8):
            cell = CPM.KM[r][b]
            if len(cell) == 3:
                for k in (0, 1):
                    v = cell[1 + k]
                    v = ord(v) if isinstance(v, str) else v
                    v = arrow.get(v, v)
                    tab[k][r * 8 + b] = 0 if v == 0xFF else v          # Caps(FF) 는 문자가 아님
    def db(t):
        return ''.join('         DB ' + ','.join('0x%02X' % x for x in t[i:i + 8]) + '\n' for i in range(0, 80, 8))
    return '''; ===== 키 입력 (X1 보조 CPU E6 대체) =====
KEYGET:  PUSH DE
         PUSH HL
         LD BC,0x1900
         IN A,(C)
         AND 2                ; 행 0 bit1 = Shift
         LD HL,KTAB
         JR Z,KG0
         LD HL,KTABS
KG0:     LD C,0
KROW:    LD B,0x19
         IN A,(C)
         LD D,8
KBIT:    RRA
         JR NC,KNX
         LD E,A
         LD A,(HL)
         OR A
         JR NZ,KFND
         LD A,E
KNX:     INC HL
         DEC D
         JR NZ,KBIT
         INC C
         LD A,C
         CP 10
         JR C,KROW
         XOR A
         LD B,2               ; 눌린 키 없음
         JR KOUT
KFND:    LD B,0
KOUT:    LD C,A
         POP HL
         POP DE
         RET
KTAB:
''' + db(tab[0]) + 'KTABS:\n' + db(tab[1])


SRC_K = _key_src()


def gf_src(parm):
    """gall force 형: 스택 인자 읽기(SREAD) + 필요한 도우미·상태 조각. parm = 원래 라이브러리가 인자를 모아 두는 주소"""
    helpers = SRC_A[SRC_A.index('; ===== 도우미'):]
    s = SRC_S
    for k in range(5, 0, -1):
        s = s.replace('@P+%d' % k, '0x%04X' % (parm + k))
    return s.replace('@P', '0x%04X' % parm) + helpers + SRC_B


def pieces(drop=(), src=None):
    """소스를 '; =====' 제목 줄 단위 조각으로 나눈다. drop 은 제목에 그 글자가 들어 있는 조각을 뺀다."""
    out = []
    for blk in re.split(r'(?m)^(?=; =====)', src if src is not None else SRC_A + SRC_B + SRC_K + SRC_I):
        if not blk.strip():
            continue
        title = blk.splitlines()[0]
        if any(d in title for d in drop):
            continue
        out.append((title, blk))
    return out


def make(spans, drop=(), src=None):
    """조각들을 주어진 빈 자리(spans = [(시작, 끝 포함), ...])에 채워 넣는다(큰 것부터 첫 자리에).
       돌려주는 값: ([(주소, 바이트열), ...], {기호: 주소})"""
    ps = pieces(drop, src)
    names = [re.findall(r'^\s*([A-Za-z_]\w*):', b, re.M) for _, b in ps]
    allnames = [n for ns in names for n in ns]
    sizes = [len(asm(b, 0, {n: 0 for n in allnames if n not in ns}, lenient=False)[0]) for (_, b), ns in zip(ps, names)]
    free = [[a0, a1 + 1] for a0, a1 in spans]
    place = [None] * len(ps)
    for i in sorted(range(len(ps)), key=lambda k: -sizes[k]):
        for sp in free:
            if sp[1] - sp[0] >= sizes[i]:
                place[i] = sp[0]
                sp[0] += sizes[i]
                break
        else:
            raise SystemExit('빈 자리가 모자랍니다: %s (%d 바이트)' % (ps[i][0], sizes[i]))
    sym = {n: 0 for n in allnames}
    res = []
    for _ in range(2):
        res = []
        for i, (_, b) in enumerate(ps):
            code, sy = asm(b, place[i], {n: v for n, v in sym.items() if n not in names[i]})
            res.append((place[i], code))
            sym.update({n: sy[n] for n in names[i]})
    return res, sym


if __name__ == '__main__':
    spans = [(0x4340, 0x454C), (0x45A8, 0x47CB)]
    ch, s = make(spans)
    for a, c in ch:
        print('piece %04X size %d' % (a, len(c)))
    for k in ('READ', 'STATUS', 'WRITE'):
        print(k, '%04X' % s[k])
    spans = [(0x61D4, 0x63DB), (0x63E0, 0x642F), (0x6431, 0x64A3)]
    ch, s = make(spans, drop=('상태', '쓰기', '키 입력'))
    print('boot copy:', [(hex(a), len(c)) for a, c in ch], 'READ %04X' % s['READ'])
