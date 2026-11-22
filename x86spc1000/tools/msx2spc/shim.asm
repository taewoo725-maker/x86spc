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
R1SH    EQU 004FEh              ; VDP R1 그림자 (기본 FF: 인터럽트 허용)

; ---- 진입점 (MSX 번지 그대로) ----
        ORG 0000h
        DEFS 0700h, 0C9h        ; 안 쓰는 곳은 RET (전체 크기 0x0700)
        ORG 0000h
        JP START
        ORG 0006h
        DEFB 98h, 98h           ; MSX 규약: (0006)(0007) = VDP 읽기·쓰기 데이터 포트
        ORG 0008h               ; RST 08/10/18/20: 포트를 직접 쓰는 게임(IN/OUT 98·99·A0~A9)의 명령을 변환기가 이걸로 바꿈 (2 바이트: RST + 선택자/NOP)
        JP RVD                  ; OUT (98),A → CF 00
        ORG 0010h
        JP RVR                  ; IN A,(98)  → D7 00
        ORG 0018h
        JP RVC                  ; OUT (99),A → DF 00
        ORG 0020h
        JP RSEL                 ; 그 밖의 포트 → E7 선택자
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
        LD A,(KUSE)
        OR A
        CALL NZ,KSCAN           ; 게임이 키보드를 읽기 시작했으면 프레임마다 SPC 키보드를 다시 읽음
        LD A,(R1SH)
        BIT 5,A
        JR Z,ISRX               ; VDP 인터럽트가 꺼져 있으면(R1 bit5 = 0) 훅을 건너뜀
        CALL 0FD9Ah
        CALL 0FD9Fh
ISRX:   POP IY
        POP IX
        POP HL
        POP DE
        POP BC
        POP AF
        EI
        RETI

WRTVDP: PUSH AF                 ; B = 값, C = 레지스터
        PUSH BC
        LD A,C
        CP 1
        JR NZ,WV0
        LD A,B
        LD (R1SH),A             ; R1 그림자: bit5(인터럽트 허용)가 0 이면 ISR 이 게임 훅을 부르지 않음 (MSX 에선 VDP 인터럽트가 안 오므로)
WV0:    LD A,B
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
        EI                      ; 실제 MSX BIOS 의 WRTVDP 는 끝에 EI (갤러그 등은 이걸로 인터럽트를 다시 켬)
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

FILVRM: PUSH AF                 ; HL = 시작, BC = 길이, A = 값  (실제 BIOS 는 약 30 T/바이트 — 프레임 안에 끝나야 하는 게임이 있어 느리면 안 됨: 여기는 28 T/바이트)
        CALL SETWRT
        POP AF
        PUSH DE
        LD D,B
        LD E,C                  ; DE = 개수 (D 상위, E 하위)
        LD BC,VDPD
        INC E
        DEC E
        JR Z,FILHI
FILLO:  OUT (C),A               ; 하위 E 개
        DEC E
        JR NZ,FILLO
FILHI:  INC D
        DEC D
        JR Z,FILEND
FILH2:  OUT (C),A               ; 256 개씩 D 번
        DEC E
        JR NZ,FILH2
        DEC D
        JR NZ,FILH2
FILEND: POP DE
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

LDIRVM: PUSH HL                 ; RAM(HL) → VRAM(DE), BC 바이트 (실제 BIOS 와 같이 AF·BC·DE 가 바뀜)
        EX DE,HL
        CALL SETWRT             ; HL = VRAM 주소 (DE = 원본 임시)
        EX DE,HL                ; HL = 원본 다시, DE = 이어서 개수로 씀
        POP DE                  ; (HL 은 이미 원본이므로 스택의 값은 버림)
        LD D,B
        LD E,C
        LD BC,VDPD
        INC E
        DEC E
        JR Z,LVHI
LVLO:   LD A,(HL)
        INC HL
        OUT (C),A
        DEC E
        JR NZ,LVLO
LVHI:   INC D
        DEC D
        RET Z
LVH2:   LD A,(HL)
        INC HL
        OUT (C),A
        DEC E
        JR NZ,LVH2
        DEC D
        JR NZ,LVH2
        RET

RDVDP:  PUSH BC                 ; VDP 상태 레지스터 → A
        LD BC,VDPC
        IN A,(C)
        POP BC
        RET

SNSMAT: CP 8                    ; 키보드 행 읽기: MSX 키 행렬을 SPC 키보드로 바꿔 돌려줌 (KMAP), 8 행은 SPC 조이스틱도 합침
        JR Z,SNS8
        JP C,KGET
        LD A,0FFh
        RET
SNS8:   CALL PSGJ               ; A = MSX 배치 조이스틱 (bit0 위 1 아래 2 왼 3 오른 4 버튼A, 눌림 = 0)
        PUSH BC
        LD C,A
        LD B,0FFh               ; 8 행: bit0 스페이스, 4 ←, 5 ↑, 6 ↓, 7 →
        BIT 4,C
        JR NZ,SN1
        RES 0,B
SN1:    BIT 2,C
        JR NZ,SN2
        RES 4,B
SN2:    BIT 0,C
        JR NZ,SN3
        RES 5,B
SN3:    BIT 1,C
        JR NZ,SN4
        RES 6,B
SN4:    BIT 3,C
        JR NZ,SN5
        RES 7,B
SN5:    LD A,8
        CALL KGET               ; SPC 키보드의 8 행 (스페이스·방향키)
        AND B
        POP BC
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

; ---- 상태 복원 방식(MSX 에서 찍은 RAM·VRAM·VDP·PSG·CPU 를 되살림, msx2spc snapshot) ----
;   VRAM 조각(4 KB)을 테이프로 D800 에 읽은 직후 부트 코드가 D100 (이 루틴, 위치 독립)을 부른다. 헤더의 번지(13AA)가 D800 이 아니면 아무것도 안 함.
;   헤더 바이트 [22](13AC) = 조각 번호: 0 이면 VRAM 쓰기 주소를 0 으로 정하고, 이어서 4096 바이트를 VDP 에 씀(주소 자동 증가).
        ORG 0100h
UPLOAD: LD HL,(13AAh)
        LD DE,0D800h
        OR A
        SBC HL,DE
        RET NZ
        LD BC,VDPC
        LD A,(13ACh)
        OR A
        JR NZ,UP1
        XOR A
        OUT (C),A
        LD A,40h
        OUT (C),A
UP1:    DEC C                   ; BC = VDPD
        LD HL,0D800h
        LD DE,1000h
UP2:    LD A,(HL)
        INC HL
        OUT (C),A
        DEC DE
        LD A,D
        OR E
        JR NZ,UP2
        RET

        ORG 0458h               ; 스냅샷 시작: VDP·PSG 를 되살리고 CPU 상태를 복원해 멈춘 자리에서 이어 달림
START2: DI
        IM 1
        LD A,(STVDP+1)
        LD (R1SH),A
        LD HL,STVDP
        LD E,0
SV1:    LD A,(HL)
        INC HL
        LD BC,VDPC
        OUT (C),A
        LD A,E
        OR 80h
        OUT (C),A
        INC E
        LD A,E
        CP 8
        JR NZ,SV1
        LD HL,STPSG
        LD D,0
SP1:    LD E,(HL)
        INC HL
        LD A,D
        CALL PSGW
        INC D
        LD A,D
        CP 14
        JR NZ,SP1
        LD HL,(STPC)
        LD SP,(STSP)
        PUSH HL                 ; 게임 스택 맨 위에 복귀 주소
        LD HL,(STREG)           ; AF'
        PUSH HL
        POP AF
        EX AF,AF'
        LD BC,(STREG+2)
        LD DE,(STREG+4)
        LD HL,(STREG+6)
        EXX
        LD IX,(STREG+8)
        LD IY,(STREG+10)
        LD HL,(STREG+18)        ; AF
        PUSH HL
        POP AF
        LD BC,(STREG+12)
        LD DE,(STREG+14)
        LD HL,(STREG+16)
EIPATCH: NOP                    ; 변환기가 인터럽트가 켜져 있었으면 EI(FB) 로 바꿈
        RET

        ORG 04C0h               ; 변환기가 채우는 상태표
STREG:  DEFS 20, 0              ; AF' BC' DE' HL' IX IY BC DE HL AF
STSP:   DEFW 0
STPC:   DEFW 0
        DEFS 8, 0               ; (예약)
STVDP:  DEFS 8, 0               ; VDP 레지스터 R0~R7
STPSG:  DEFS 14, 0              ; PSG 레지스터 R0~R13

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
        ORG 04FEh
        DEFB 0FFh               ; R1SH 초기값
; ---- 포트 직접 접근 변환 (RST 08/10/18/20) — MSX 게임이 BIOS 없이 VDP·PSG·키보드 포트를 직접 쓰는 경우 ----
;   VDP (MSX 98/99) → VDP-UNIT C800/C801, PSG (A0 주소 / A1 데이터 / A2 읽기) → SPC AY (톤 보정 PSGW 경유), 키보드 (AA 행 선택 / A9 읽기) → 8 행만 SPC 조이스틱
;   선택자(RST 20 다음 바이트): 0 IN A,(99)  1 OUT (A0),A  2 OUT (A1),A  3 OUTI  4 OUT (C),A  5 OUT (C),B  6 OUT (AA),A  7 IN A,(A2)  8 IN A,(A9)
;   플래그·레지스터는 IN 의 결과(A)를 빼고 그대로 보존 (RST 20 은 스택에 AF·BC·DE·HL 을 저장)
PSGLAT  EQU 05FCh               ; 마지막으로 OUT (A0) 한 PSG 레지스터 번호
KROW    EQU 05FDh               ; 마지막으로 OUT (AA) 한 값(키보드 행)

        ORG 0500h
RVD:    PUSH BC                 ; OUT (98),A
        LD BC,VDPD
        OUT (C),A
        POP BC
        RET
RVR:    PUSH BC                 ; IN A,(98)
        LD BC,VDPD
        IN A,(C)
        POP BC
        RET
RVC:    PUSH BC                 ; OUT (99),A
        LD BC,VDPC
        OUT (C),A
        POP BC
        RET

RSEL:   EX (SP),HL              ; HL = 복귀 주소(= 선택자 위치), 스택 맨 위 = 원래 HL
        PUSH AF
        PUSH BC
        PUSH DE
        LD E,(HL)               ; E = 선택자
        INC HL
        PUSH HL                 ; 스택(위→아래): 복귀+1, DE, BC, AF, 원래 HL
        LD D,A                  ; D = 원래 A (OUT 값)
        LD A,E
        OR A
        JR Z,RS_IN99
        DEC A
        JR Z,RS_A0
        DEC A
        JR Z,RS_A1
        DEC A
        JR Z,RS_OUTI
        DEC A
        JR Z,RS_OCA
        DEC A
        JR Z,RS_OCB
        DEC A
        JR Z,RS_AA
        DEC A
        JR Z,RS_INA2
        DEC A
        JR Z,RS_INA9
        JR RSX                  ; 모르는 선택자는 무시
RS_IN99:LD BC,VDPC
        IN A,(C)
        JR RSXI
RS_A0:  LD A,D
        LD (PSGLAT),A
        JR RSX
RS_A1:  LD A,D
        CALL PSGWR
        JR RSX
RS_AA:  LD A,D
        LD (KROW),A
        JR RSX
RS_INA2:LD A,(PSGLAT)
        CALL PSGR
        JR RSXI
RS_INA9:LD A,(KROW)
        AND 0Fh
        CALL SNSMAT
        JR RSXI
RS_OCA: LD A,D                  ; OUT (C),A : 값 = 원래 A, 포트 = C
        CALL RS_PORT
        JR RSX
RS_OCB: LD A,B                  ; OUT (C),B : 값 = 원래 B
        CALL RS_PORT
        JR RSX
RS_OUTI:LD HL,8
        ADD HL,SP               ; → 저장된 HL
        LD E,(HL)
        INC HL
        LD D,(HL)               ; DE = 원래 HL
        LD A,(DE)               ; 보낼 값
        INC DE
        LD (HL),D
        DEC HL
        LD (HL),E               ; HL 증가
        LD HL,5
        ADD HL,SP               ; 저장된 B
        DEC (HL)
        CALL RS_PORT            ; A = 값, C = 포트
        JR RSX
RSXI:   LD HL,7                 ; IN 결과 A 를 저장된 AF 의 A 자리에
        ADD HL,SP
        LD (HL),A
RSX:    POP HL                  ; 복귀 주소
        POP DE
        POP BC
        POP AF
        EX (SP),HL              ; HL = 원래 HL, 스택 맨 위 = 복귀 주소
        RET

RS_PORT:LD E,A                  ; A = 값, C = 포트 (A0 PSG 주소, A1 PSG 데이터, 98·99 VDP)
        LD A,C
        CP 0A0h
        JR Z,RP0
        CP 0A1h
        JR Z,RP1
        CP 98h
        JR Z,RP2
        CP 99h
        RET NZ
        LD BC,VDPC
        JR RP3
RP2:    LD BC,VDPD
RP3:    LD A,E
        OUT (C),A
        RET
RP0:    LD A,E
        LD (PSGLAT),A
        RET
RP1:    LD A,E
PSGWR:  LD E,A                  ; A = 값 → 마지막 지정한 PSG 레지스터에 (PSGW 가 보정)
        LD A,(PSGLAT)
        JP PSGW

; ---- 키보드: MSX 키 행렬(9 행 x 8 비트)을 SPC-1000 키보드(0x8000+라인 0~9)로 ----
;   KMAP 의 항목 = SPC 라인*8 + 비트 (FF = 대응 키 없음). KC = 프레임마다 다시 만드는 MSX 행 값(눌림 = 0)
KUSE    EQU 06E0h               ; 0 이면 아직 키를 읽은 적 없음 (ISR 이 KSCAN 을 안 부름)
KL      EQU 06E8h               ; SPC 키보드 10 라인 (읽은 값)
KC      EQU 06F2h               ; MSX 행 0~8
        ORG 0600h
KGET:   PUSH HL                 ; A = MSX 행 (0~8) → A = 그 행의 값
        PUSH BC
        LD C,A
        LD A,(KUSE)
        OR A
        CALL Z,KFIRST
        LD B,0
        LD HL,KC
        ADD HL,BC
        LD A,(HL)
        POP BC
        POP HL
        RET
KFIRST: LD A,1
        LD (KUSE),A
KSCAN:  PUSH AF
        PUSH BC
        PUSH DE
        PUSH HL
        PUSH IX
        LD DE,KL
        LD C,0
KS1:    LD B,80h
        IN A,(C)
        LD (DE),A
        INC DE
        INC C
        LD A,C
        CP 10
        JR NZ,KS1
        LD HL,KMAP
        LD IX,KC
        LD B,9
KS2:    PUSH BC
        LD C,0FFh
        LD D,1
        LD B,8
KS3:    LD A,(HL)
        INC HL
        CP 0FFh
        JR Z,KS5
        PUSH HL
        PUSH BC
        LD C,A
        AND 7
        LD B,A
        INC B
        LD A,C
        RRCA
        RRCA
        RRCA
        AND 1Fh
        LD HL,KL
        ADD A,L
        LD L,A
        LD A,(HL)
KS4:    RRCA
        DJNZ KS4
        POP BC
        POP HL
        JR C,KS5
        LD A,D
        CPL
        AND C
        LD C,A
KS5:    SLA D
        DJNZ KS3
        LD (IX+0),C
        INC IX
        POP BC
        DJNZ KS2
        POP IX
        POP HL
        POP DE
        POP BC
        POP AF
        RET

KMAP:   DEFB 4Bh,0Fh,17h,1Fh,27h,2Fh,37h,3Fh     ; 0: 0 1 2 3 4 5 6 7
        DEFB 47h,4Fh,4Ah,08h,23h,1Bh,13h,4Ch     ; 1: 8 9 - = \ [ ] ;
        DEFB 43h,0FFh,34h,3Ch,44h,0FFh,0Dh,1Ch  ; 2: ' ` , . / _ A B
        DEFB 0Ch,1Dh,1Eh,2Dh,2Dh,35h,46h,3Dh    ; 3: C D E F G H I J
        DEFB 45h,4Dh,2Ch,24h,4Eh,3Bh,0Eh,2Eh    ; 4: K L M N O P Q R
        DEFB 15h,2Eh,3Eh,14h,16h,33h,36h,12h    ; 5: S T U V W X Y Z
        DEFB 01h,02h,06h,0FFh,0FFh,29h,31h,39h  ; 6: SHIFT CTRL GRAPH CAPS CODE F1 F2 F3
        DEFB 41h,49h,1Ah,0FFh,04h,18h,0FFh,0Bh  ; 7: F4 F5 ESC TAB STOP BS SELECT RET
        DEFB 0Ah,0FFh,0FFh,0FFh,2Ah,3Ah,42h,22h ; 8: SPACE HOME INS DEL ← ↑ ↓ →
        ORG 06E0h
        DEFS 31, 0              ; KUSE·KL·KC 를 0 으로 (안 쓰는 곳은 RET 로 채워져 있음)
        ORG 06FFh              ; 전체 크기를 0x0700 으로 고정 (앞쪽 구역을 덮어쓰지 않도록 마지막 바이트만)
        DEFB 0C9h
        END
