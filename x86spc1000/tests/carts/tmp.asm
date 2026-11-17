CHPUT: equ 0x00a2
    org 0x4000
    defb 'A','B'
    defw init
    defw 0,0,0,0,0,0
init:
    ; 실제 게임처럼 0x8000-0xBFFF 페이지도 이 카트리지 슬롯으로 (RSLREG, ENASLT)
    call 0x0138
    rrca
    rrca
    and 3
    ld c,a
    ld b,0
    ld hl,0xfcc1
    add hl,bc
    ld a,(hl)
    and 0x80
    or c
    ld h,0x80
    call 0x0024
    ld hl,title
    call print
    ld a,3
    ld (0x6000),a
    ld hl,0x6000
    call print
    ld a,7
    ld (0x8000),a
    ld hl,0x8000
    call print
    ld a,12
    ld (0xa000),a
    ld hl,0xa000
    call print
    ld a,15
    ld (0x8000),a
    ld hl,0x8000
    call print
    ld a,17
    ld (0x6000),a
    ld hl,0x6000
    call print
    ld hl,done
    call print
forever:
    jr forever
print:
    ld a,(hl)
    or a
    ret z
    call CHPUT
    inc hl
    jr print
title: defb 'KON:',0
done:  defb ' END',0
