#!/usr/bin/env python3
# 만든이: KimTaeWoo
# x86spc - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE)
"""
patch_cpm_bios.py - meesokim/spc1000 의 CP/M BIOS 를 순정 SD-725 카드에서 쓰기·웜부트가 되게 고치고,
pasmo 로 조립되게 문법을 바꾼다. 원본은 라이선스 표시가 없어 저장소에 넣지 않는다 (각자 받아 이 도구에 준다).

사용법: patch_cpm_bios.py 원본폴더(cpm/) 출력폴더
  → 출력폴더에 boot.asm cpm22.asm bios.asm. 그 뒤 pasmo 로 조립, mkcpmdisk.py 로 디스크.

BIOS 에서 고치는 것
  - 쓰기: 데이터 256바이트를 보내고 상태를 읽음 (원본은 버퍼 주소 2바이트). 다른 섹터가 버퍼에 있으면 먼저 읽음
  - 읽기: 새로 읽은 섹터에서도 홀수 레코드는 뒤 128바이트를 줌
  - 드라이브 선택: 고른 드라이브를 저장 (원본은 이전 값을 다시 저장해 B 가 안 됨)
  - 웜부트: CCP 를 레코드 3 부터 트랙당 32 레코드로 읽음 (원본은 4 부터, 30 까지). 트랙을 넘길 때
    DMA 주소를 지킴 (원본은 SETTRK 가 HL 을 바꿔 BIOS 위에 덮어씀)
"""
import os, re, sys

DISK_ROUTINES = """\
READ:
	LD	A,(CHGFLG)
	OR	A
	CALL	NZ,LOADSEC
	CALL	HALFBUF
	LD	DE,(DATADDR)
	LD	BC,128
	LDIR
	XOR	A
	RET

WRITE:
	LD	A,(CHGFLG)
	OR	A
	CALL	NZ,LOADSEC	; 버퍼에 그 섹터가 없으면 먼저 읽어 나머지 절반을 지킴
	CALL	HALFBUF
	EX	DE,HL
	LD	HL,(DATADDR)
	LD	BC,128
	LDIR
	LD	D,SDWRITE
	CALL	SENDCOM
	CALL	SENDPRM
	LD	HL,DISKDATA
	LD	E,0		; 256 바이트 (SENDDAT 가 BC 를 바꿈)
WRLOOP:	LD	D,(HL)
	CALL	SENDDAT
	INC	HL
	DEC	E
	JR	NZ,WRLOOP
	LD	D,SDSTATUS
	CALL	SENDCOM
	CALL	GETDATA
	LD	A,D
	AND	1		; 80h 성공, 81h 오류
	RET	Z
	LD	(CHGFLG),A
	RET

LOADSEC:
	LD	D,SDREAD
	CALL	SENDCOM
	CALL	SENDPRM
	LD	D,SDSEND
	CALL	SENDCOM
	LD	HL,DISKDATA
	LD	E,0
LDLOOP:	CALL	GETDATA
	LD	(HL),D
	INC	HL
	DEC	E
	JR	NZ,LDLOOP
	XOR	A
	LD	(CHGFLG),A
	RET

SENDPRM:			; 섹터 수, 드라이브, 트랙, 섹터(1~16)
	LD	HL,FDD_N
	LD	D,(HL)
	CALL	SENDDAT
	INC	HL
	LD	D,(HL)
	CALL	SENDDAT
	INC	HL
	LD	D,(HL)
	CALL	SENDDAT
	INC	HL
	LD	A,(HL)
	SRL	A
	INC	A
	LD	D,A
	CALL	SENDDAT
	RET

HALFBUF:			; HL = 버퍼 안의 지금 레코드
	LD	HL,DISKDATA
	LD	A,(FDD_S)
	AND	1
	RET	Z
	LD	DE,128
	ADD	HL,DE
	RET

"""


def read(path):
    with open(path, "rb") as f:
        return f.read().decode("utf-8", "surrogateescape").replace("\r\n", "\n")


def syntax(s):
    """Udo Munk z80asm → pasmo"""
    s = re.sub(r"FDD#([NDTS])", r"FDD_\1", s).replace("SELFD$", "SELFD_")
    s = re.sub(r"^HALT:", "HALTR:", s, flags=re.M)
    s = re.sub(r"(JP\s+NZ,)HALT\b", r"\1HALTR", s)
    return re.sub(r"0xffh", "0ffh", s, flags=re.I)


def sub1(s, pattern, repl):
    s, n = re.subn(pattern, repl, s, count=1, flags=re.M)
    if n != 1:
        sys.exit("원본이 예상과 다름: " + pattern)
    return s


def fix_bios(s):
    a, b = re.search(r"^READ:", s, re.M), re.search(r"^READ1:", s, re.M)
    if not (a and b and a.start() < b.start()):
        sys.exit("원본이 예상과 다름: READ:/READ1:")
    s = s[: a.start()] + DISK_ROUTINES + s[b.start():]
    s = sub1(s, r"^(\s*)LD\s+\(FDD_D\),A", r"\1LD\tA,C\n\1LD\t(FDD_D),A")
    s = sub1(s, r"^(WBOOT:(?:.*\n)+?\s*LD\s+D,)4\b", r"\g<1>3")
    s = sub1(s, r"^(LOAD2:(?:.*\n)+?\s*CP\s+)31\b", r"\g<1>33")
    # SETTRK 가 HL(DMA 주소)을 바꾸므로 트랙을 넘길 때 보관
    s = sub1(s, r"^(LOAD2:(?:.*\n)+?)(\s*CALL\s+SETTRK.*\n)", r"\1\tPUSH\tHL\n\2\tPOP\tHL\n")
    return s


def main():
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    src, out = sys.argv[1:]
    os.makedirs(out, exist_ok=True)
    for name, fix in (("boot", syntax), ("cpm22", syntax), ("bios", lambda t: fix_bios(syntax(t)))):
        orig = "spc-1000_cpm_%s.asm" % name if name != "cpm22" else "spc-1000_cpm22.asm"
        with open(os.path.join(out, name + ".asm"), "wb") as f:
            f.write(fix(read(os.path.join(src, orig))).encode("utf-8", "surrogateescape"))
        print(os.path.join(out, name + ".asm"))


main()
