; msx2spc/shim.asm - MSX1 롬을 SPC-1000 + VDP-UNIT 에서 돌리기 위한 BIOS 대용 코드 (0.13.7)
;   pasmo --bin shim.asm shim.bin   → 0x0000~0x03FF (1024 바이트). 테이프 부트 코드가 0xC000 에 올려 둔 뒤 0x0000 으로 복사한다.
;   MSX BIOS 진입점은 3 바이트 간격이라(0047 WRTVDP, 004A RDVRM, 004D …) 진입점에는 JP 만 두고 본문은 0160 이후에 둔다.
;   VDP 는 SPC-1000 VDP-UNIT 포트(0xC800 데이터 / 0xC801 레지스터·상태)로, PSG 는 SPC-1000 의 AY(0x4000 주소 / 0x4001 데이터)로 보낸다.
;   SPC 의 AY 클럭이 MSX 보다 높아(2.0 / 1.79 MHz) 톤·노이즈·엔벨로프 주기를 1.125 배로 보정.
;   인터럽트: SPC-1000 FSYNC(60 Hz) → 0038 → MSX 의 H.KEYI(FD9A)·H.TIMI(FD9F) 훅 호출.
;   게임 쪽 고침(변환기가 함): VRAM 으로 쓰는 반복문(OUT (C),A 는 SPC 에서 주소 상위가 B 라서 안 닿음)을 vdp_blk/vdp_fill 호출로 바꿈.

VDPD    EQU 0C800h              ; VDP 데이터
VDPC    EQU 0C801h              ; VDP 레지스터(쓰기)·상태(읽기)
PSGA    EQU 04000h              ; AY 주소 (데이터 = +1)
SHD     EQU 0F3C0h              ; PSG 레지스터 그림자 (R0~R13)

; ---- 진입점 (MSX 번지 그대로) ----
        ORG 0000h
        DEFS 0500h, 0C9h        ; 안 쓰는 곳은 RET (전체 크기 0x0500)
        ORG 0000h
        JP START
        ORG 0006h
        DEFB 98h, 98h           ; MSX 규약: (0006)(0007) = VDP 읽기·쓰기 데이터 포트
        ORG 0008h
        RET
        ORG 0024h               ; ENASLT: 전부 RAM 이라 할 일 없음
        RET
        ORG 0038h
        JP ISR
        ORG 0047h
        JP WRTVDP
        ORG 004Ah
        JP RDVRM
        ORG 004Dh
        JP WRTVRM
        ORG 0050h
        JP SETRD
        ORG 0053h
        JP SETWRT
        ORG 0056h
        JP FILVRM
        ORG 0059h
        JP LDIRMV
        ORG 005Ch
        JP LDIRVM
        ORG 0093h
        JP PSGW
        ORG 0096h
        JP PSGR
        ORG 00D5h
        JP STICK
        ORG 00D8h
        JP TRIG
        ORG 0138h               ; RSLREG: 기본 슬롯 레지스터 → A (전부 슬롯 0)
        XOR A
        RET
        ORG 013Eh
        JP RDVDP
        ORG 0141h
        JP SNSMAT

; ---- 본문 ----
        ORG 0160h
ISR:    PUSH AF                 ; FSYNC → H.KEYI·H.TIMI
        PUSH BC
        PUSH DE
        PUSH HL
        PUSH IX
        PUSH IY
        CALL 0FD9Ah
        CALL 0FD9Fh
        POP IY
        POP IX
        POP HL
        POP DE
        POP BC
        POP AF
        EI
        RETI

WRTVDP: PUSH AF                 ; B = 값, C = 레지스터
        PUSH BC
        LD A,B
        LD BC,VDPC
        OUT (C),A
        POP BC
        LD A,C
        OR 80h
        PUSH BC
        LD BC,VDPC
        OUT (C),A
        POP BC
        POP AF
        RET

RDVRM:  CALL SETRD              ; HL = 주소 → A
        PUSH BC
        LD BC,VDPD
        IN A,(C)
        POP BC
        RET

WRTVRM: PUSH AF                 ; HL = 주소, A = 값
        CALL SETWRT
        POP AF
        PUSH BC
        LD BC,VDPD
        OUT (C),A
        POP BC
        RET

SETRD:  PUSH AF                 ; HL = 읽기 시작 주소
        PUSH BC
        LD BC,VDPC
        LD A,L
        OUT (C),A
        LD A,H
        AND 3Fh
        OUT (C),A
        POP BC
        POP AF
        RET

SETWRT: PUSH AF                 ; HL = 쓰기 시작 주소
        PUSH BC
        LD BC,VDPC
        LD A,L
        OUT (C),A
        LD A,H
        AND 3Fh
        OR 40h
        OUT (C),A
        POP BC
        POP AF
        RET

FILVRM: PUSH AF                 ; HL = 시작, BC = 길이, A = 값
        CALL SETWRT
        POP AF
        PUSH DE
        LD D,A
FIL1:   PUSH BC
        LD BC,VDPD
        OUT (C),D
        POP BC
        DEC BC
        LD A,B
        OR C
        JR NZ,FIL1
        LD A,D
        POP DE
        RET

LDIRMV: CALL SETRD              ; VRAM(HL) → RAM(DE), BC 바이트
        PUSH AF
        PUSH HL
        EX DE,HL
        LD D,B
        LD E,C
LMV1:   PUSH BC
        LD BC,VDPD
        IN A,(C)
        POP BC
        LD (HL),A
        INC HL
        DEC DE
        LD A,D
        OR E
        JR NZ,LMV1
        POP HL
        POP AF
        RET

LDIRVM: EX DE,HL                ; RAM(HL) → VRAM(DE), BC 바이트
        CALL SETWRT
        EX DE,HL
LVM1:   LD A,(HL)
        INC HL
        PUSH BC
        LD BC,VDPD
        OUT (C),A
        POP BC
        DEC BC
        LD A,B
        OR C
        JR NZ,LVM1
        RET

RDVDP:  PUSH BC                 ; VDP 상태 레지스터 → A
        LD BC,VDPC
        IN A,(C)
        POP BC
        RET

SNSMAT: LD A,0FFh               ; 키보드 행 읽기 — 키 없음
        RET

; ---- PSG 쓰기: 톤(R0~R5)·노이즈(R6)·엔벨로프 주기(R11,R12)는 주기를 1.125 배로 보정해 SPC 의 AY 로 ----
PSGW:   PUSH AF                 ; A = 레지스터, E = 값
        PUSH BC
        PUSH DE
        PUSH HL
        CP 14
        JR NC,PSGX              ; R14·R15 = 입출력 포트(SPC 에서는 카세트·조이스틱): 건드리지 않음
        LD B,0
        LD C,A
        LD HL,SHD
        ADD HL,BC
        LD (HL),E               ; 그림자 갱신
        CP 6
        JR C,PSGT
        JR Z,PSGN
        CP 11
        JR C,PSGP               ; 7~10 은 그대로
        CP 13
        JR C,PSGE               ; 11·12 엔벨로프 주기
PSGP:   CALL PSGOUT             ; 그대로 (A = 레지스터, E = 값)
        JR PSGX
PSGN:   LD A,E                  ; 노이즈 주기(5 비트) × 1.125
        AND 1Fh
        LD B,A
        RRCA
        RRCA
        RRCA
        AND 1Fh
        ADD A,B
        CP 20h
        JR C,PSGN1
        LD A,1Fh
PSGN1:  LD E,A
        LD A,6
        CALL PSGOUT
        JR PSGX
PSGT:   AND 6                   ; 톤: 쌍(하위·상위)을 합쳐 보정
        LD C,A
        LD B,0
        LD HL,SHD
        ADD HL,BC
        LD E,(HL)
        INC HL
        LD A,(HL)
        AND 0Fh
        LD D,A
        CALL PSGSCALE
        LD A,C
        CALL PSGOUT
        LD E,D
        LD A,C
        INC A
        CALL PSGOUT
        JR PSGX
PSGE:   LD A,(SHD+11)           ; 엔벨로프 주기
        LD E,A
        LD A,(SHD+12)
        LD D,A
        CALL PSGSCALE
        LD A,11
        CALL PSGOUT
        LD E,D
        LD A,12
        CALL PSGOUT
PSGX:   POP HL
        POP DE
        POP BC
        POP AF
        RET

PSGSCALE:                       ; DE = DE + (DE >> 3) (상한 FFFF)
        PUSH HL
        LD H,D
        LD L,E
        SRL H
        RR L
        SRL H
        RR L
        SRL H
        RR L
        ADD HL,DE
        JR NC,PSGS1
        LD HL,0FFFFh
PSGS1:  EX DE,HL
        POP HL
        RET

PSGOUT: PUSH BC                 ; A = 레지스터, E = 값 → SPC 의 AY
        LD BC,PSGA
        OUT (C),A
        INC C
        OUT (C),E
        POP BC
        RET

; ---- PSG 읽기: R14 = 조이스틱 (SPC 배치 → MSX 배치로), 그 밖은 그림자 ----
PSGR:   CP 14
        JR Z,PSGJ
        PUSH HL
        PUSH BC
        LD B,0
        LD C,A
        LD HL,SHD
        ADD HL,BC
        LD A,(HL)
        POP BC
        POP HL
        RET
PSGJ:   PUSH BC
        LD BC,PSGA
        LD A,14
        OUT (C),A
        INC C
        IN A,(C)                ; SPC: bit0 버튼1, 1 오른쪽, 2 왼쪽, 3 위, 4 아래, 5 버튼2 (눌림 = 0)
        POP BC
        ; MSX: bit0 위, 1 아래, 2 왼쪽, 3 오른쪽, 4 버튼A, 5 버튼B (눌림 = 0), bit6·7 = 1
        PUSH BC
        LD C,A
        LD B,0FFh
        BIT 3,C
        JR NZ,JA
        RES 0,B
JA:     BIT 4,C
        JR NZ,JB
        RES 1,B
JB:     BIT 2,C
        JR NZ,JC
        RES 2,B
JC:     BIT 1,C
        JR NZ,JD
        RES 3,B
JD:     BIT 0,C
        JR NZ,JE
        RES 4,B
JE:     BIT 5,C
        JR NZ,JF
        RES 5,B
JF:     LD A,B
        POP BC
        RET

; GTSTCK: 0 = 없음 1 위 2 오른위 3 오른 4 오른아래 5 아래 6 왼아래 7 왼 8 왼위
STICK:  PUSH BC
        PUSH HL
        CALL PSGJ
        LD C,A
        LD B,0                  ; 위 1 | 아래 2 | 왼 4 | 오른 8
        BIT 0,C
        JR NZ,ST1
        SET 0,B
ST1:    BIT 1,C
        JR NZ,ST2
        SET 1,B
ST2:    BIT 2,C
        JR NZ,ST3
        SET 2,B
ST3:    BIT 3,C
        JR NZ,ST4
        SET 3,B
ST4:    LD HL,STTAB
        LD C,B
        LD B,0
        ADD HL,BC
        LD A,(HL)
        POP HL
        POP BC
        RET
STTAB:  DEFB 0,1,5,0, 7,8,6,0, 3,2,4,0, 0,0,0,0

TRIG:   PUSH BC                 ; GTTRIG: 버튼 눌림 = FF
        CALL PSGJ
        BIT 4,A
        LD A,0FFh
        JR Z,TRIG1
        XOR A
TRIG1:  POP BC
        RET

; ---- VRAM 쓰기 빠른 길 (게임 안의 OUT (C),A 반복문 자리에 변환기가 CALL 로 넣음, 번지 고정) ----
        ORG 0400h               ; vdp_blk : DE = 원본, B = 개수(0 = 256) → B = 0, DE += 개수, A = 마지막 (C 는 그대로)
VDPBLK: PUSH HL
        LD H,B
        LD L,C
        LD BC,VDPD
VB1:    LD A,(DE)
        INC DE
        OUT (C),A
        DEC H
        JR NZ,VB1
        LD B,H
        LD C,L
        POP HL
        RET
        ORG 0418h               ; vdp_fill: A = 값, B = 개수(0 = 256)
VDPFIL: PUSH HL
        LD H,B
        LD L,C
        LD BC,VDPD
VF1:    OUT (C),A
        DEC H
        JR NZ,VF1
        LD B,H
        LD C,L
        POP HL
        RET

        ORG 0430h               ; ---- 시작 ----
START:  DI
        IM 1
        LD SP,0F380h
        LD HL,0FD9Ah            ; 훅 영역(FD9A~FFC9)을 RET 으로
        LD DE,0FD9Bh
        LD BC,022Fh
        LD (HL),0C9h
        LDIR
        LD HL,SHD               ; PSG 그림자 0
        LD DE,SHD+1
        LD BC,0Fh
        LD (HL),0
        LDIR
        XOR A
        LD (0FCC1h),A           ; EXPTBL
        JP 406Ah                ; 게임 INIT
        DEFS 0500h - $, 0C9h
        END
