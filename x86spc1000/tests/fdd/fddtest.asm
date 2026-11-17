; fddtest.asm - SPC-1000 FDD(SD-725) 쓰기·읽기 시험 디스크의 부트 섹터 (256바이트 이하)
;   본체 ROM 의 CP/M 부팅(부팅 메뉴 C)이 트랙 0·면 0·섹터 1 을 CB00h 에 읽어 실행한다.
;   카드 규약 (docs/04_FDD분석.md §6.7):
;     쓰기   : 01 B C D E  + B*256 바이트 → 06 (상태) → 0x80 이면 성공
;     읽기   : 02 B C D E  → 03 (B*256 바이트 받기)
;     B = 섹터 수, C = 드라이브(0), D = 실린더*2 + 면, E = 시작 섹터(1~16)
;   본체 ROM 루틴(부트 때 RAM 에 복사돼 있음): FBF2 = 명령 시작+바이트 보내기, FBFA = 바이트 보내기, FC29 = 바이트 받기(D)
;   결과: 화면 3번째 줄(VRAM 0040h)부터 글자 하나씩 - P 통과, S 쓰기 상태 오류, C 읽은 값 불일치
;         RAM CF40h+n = 시험 n 의 결과 글자, CFFFh = 55h (모두 끝남)
;   조립: pasmo fddtest.asm fddtest.bin  (결과 256바이트 이하여야 함)
        org 0CB00h
WBUF    equ 8000h
RBUF    equ 9000h
SEND    equ 0FBFAh
START   equ 0FBF2h
RECV    equ 0FC29h
RSLT    equ 0CF40h

        ld sp,0F000h
        ld ix,tests
        ld iy,RSLT
next:   call dotest             ; A = 결과 글자
        ld (iy+0),a
        push iy
        pop bc
        ld b,0                  ; BC = 0040h + n = 화면 위치
        out (c),a
        inc iy
        ld de,5
        add ix,de
        ld a,(ix+0)
        or a
        jr nz,next
        ld a,55h
        ld (0CFFFh),a
        jr $

args:   ld d,(ix+0)             ; 섹터 수, 드라이브(플래그 bit0), 트랙, 섹터 보내기
        call SEND
        ld a,(ix+4)
        and 1
        ld d,a
        call SEND
        ld d,(ix+1)
        call SEND
        ld d,(ix+2)
        jp SEND

dotest: bit 2,(ix+4)            ; 플래그 bit2 = 시험기가 준비할 때까지 기다림 (CFFEh 가 0 이 아니게 될 때까지)
        jr z,go
wt:     ld a,(0CFFEh)
        or a
        jr z,wt
go:     ld hl,WBUF              ; 무늬: (L xor seed) + H
        ld b,(ix+0)
fillo:  ld c,0
fill:   ld a,l
        xor (ix+3)
        add a,h
        ld (hl),a
        inc hl
        dec c
        jr nz,fill
        djnz fillo
        ld d,1                  ; 쓰기
        call START
        call args
        ld hl,WBUF
        ld a,(ix+0)
        add a,high WBUF
        ld e,a
wr:     ld d,(hl)
        call SEND
        inc hl
        ld a,h
        cp e
        jr nz,wr
        ld d,6                  ; 상태
        call START
        call RECV
        bit 1,(ix+4)            ; 플래그 bit1 = 쓰기 방지 시험: 상태가 0x80 이 아니어야 통과, 읽기 비교는 생략
        jr z,wrok
        ld a,d
        cp 80h
        ld a,'P'
        ret nz
        ld a,'N'                ; 쓰기 방지인데 성공 보고
        ret
wrok:   ld a,d
        cp 80h
        ld a,'S'
        ret nz
        ld d,2                  ; 읽기
        call START
        call args
        ld d,3
        call START
        ld hl,RBUF
        ld a,(ix+0)
        add a,high RBUF
        ld e,a
rd:     call RECV
        ld (hl),d
        inc hl
        ld a,h
        cp e
        jr nz,rd
        ld hl,WBUF              ; 비교
        ld de,RBUF
        ld a,(ix+0)
        add a,high WBUF
        ld b,a
cmp:    ld a,(de)
        cp (hl)
        jr nz,bad
        inc hl
        inc de
        ld a,h
        cp b
        jr nz,cmp
        ld a,'P'
        ret
bad:    ld a,'C'
        ret

; 섹터 수, 실린더*2+면, 시작 섹터, 무늬 씨앗, 플래그(bit0 드라이브 B, bit1 쓰기 방지 시험, bit2 시험기 신호 대기)   (섹터 수 0 = 끝)
tests:  db 1,11,3,05Ah,0        ; T1 한 섹터 (실린더 5 면 1)
        db 4,20,1,0A5h,0        ; T2 네 섹터 (실린더 10 면 0)
        db 16,21,1,0E5h,0       ; T3 한 트랙 전체 = CP/M FORMAT 과 같은 쓰기 (실린더 10 면 1)
        db 1,79,16,03Ch,0       ; T4 디스크 맨 끝 섹터 (실린더 39 면 1, 섹터 16)
        db 2,7,5,69h,1          ; T5 드라이브 B 두 섹터 (실린더 3 면 1)
        db 16,40,1,0C3h,1       ; T6 드라이브 B 한 트랙 (실린더 20 면 0)
        db 1,13,2,0F0h,7        ; T7 드라이브 B 쓰기 방지: 시험기가 B 를 쓰기 방지로 바꾼 뒤(CFFEh=1) 쓰기 — 실패 상태여야 통과
        db 0
