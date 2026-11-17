#!/bin/bash
# 만든이: KimTaeWoo
# x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE)
# SPC-1500 헤드리스 부팅 시험: IPL 부팅 메뉴(F·R·C) → R 키(매트릭스 4행 6비트) → 한글 BASIC 의 "Bytes free"·"OK" 까지.
#   ROM(ipl.rom basic.rom ss150~153fnt.bin)은 저작권 자료라 machines/SPC-1500/ 에 사용자가 둔다. 없으면 건너뜀.
cd "$(dirname "$0")/.."
D=machines/SPC-1500
for f in ipl.rom basic.rom ss150fnt.bin ss151fnt.bin ss152fnt.bin ss153fnt.bin; do
    [ -f "$D/$f" ] || { echo "SKIP: SPC-1500 boot test (ROM $f 없음)"; exit 0; }
done
OUT=$(./build/spc15run --dir "$D" --frames 900 --press 4:6@400 --hash)
MENU=$(./build/spc15run --dir "$D" --frames 300 --hash)
echo "$MENU" | grep -q '\[F, R,' || { echo "FAIL: SPC-1500 boot menu not shown"; exit 1; }
# 화면(640x400) 해시 고정 — 부팅 메뉴(한글 포함)와 BASIC 화면. 렌더러를 일부러 바꿨다면 새 값으로 고칠 것(2026-11-17 첫 렌더러)
GOLD_MENU=DE53F7AC
GOLD_BASIC=5CF2870C
H1=$(echo "$MENU" | sed -n 's/^fbhash=//p'); H2=$(echo "$OUT" | sed -n 's/^fbhash=//p')
[ "$H1" = "$GOLD_MENU" ] || { echo "FAIL: SPC-1500 boot menu screen hash $H1 (want $GOLD_MENU)"; exit 1; }
[ "$H2" = "$GOLD_BASIC" ] || { echo "FAIL: SPC-1500 BASIC screen hash $H2 (want $GOLD_BASIC)"; exit 1; }
if echo "$OUT" | grep -q 'Bytes free' && echo "$OUT" | grep -q '^|OK'; then
    echo "PASS: SPC-1500 boots to BASIC OK ($(echo "$OUT" | grep 'Bytes free' | sed 's/^| *//'))"
else
    echo "FAIL: SPC-1500 did not reach BASIC OK"; echo "$OUT" | head -20; exit 1
fi
# 키 입력 → BASIC 실행: 숫자·Shift 기호·따옴표·괄호·프로그램 줄·RUN (키 매트릭스 확인)
T1=$(./build/spc15run --dir "$D" --frames 3200 --press 4:6@400 --type $'print "AB";2*3+(4-1)/3\n')
echo "$T1" | grep -q '^|AB 7$' || { echo "FAIL: SPC-1500 typed PRINT expression"; echo "$T1" | awk '/text screen/{f=1} f' | head -16; exit 1; }
T2=$(./build/spc15run --dir "$D" --frames 4500 --press 4:6@400 --type $'10 for i=1 to 3\n20 print i;\n30 next\nrun\n')
echo "$T2" | grep -q '^| 1  2  3$' || { echo "FAIL: SPC-1500 typed program RUN"; echo "$T2" | awk '/text screen/{f=1} f' | head -20; exit 1; }
echo "PASS: SPC-1500 keyboard typing runs BASIC (expression and FOR loop program)"
# 그래픽(BASIC LINE·CIRCLE): 화면 해시 고정. 16줄 칸 그래픽 주소(줄&7)*0x800+(줄>>3)*0x400 — BASIC 이 쓴 주소로 확인. 200줄 DIP 에서 원이 둥글게 나옴
GFX=$'cls\nline(0,0)-(100,100)\ncircle(320,100),80\n'
G1=$(./build/spc15run --dir "$D" --dip 3 --frames 6000 --press 4:6@400 --hash --type "$GFX" | sed -n 's/^fbhash=//p')
G2=$(./build/spc15run --dir "$D" --frames 6000 --press 4:6@400 --hash --type "$GFX" | sed -n 's/^fbhash=//p')
[ "$G1" = "67328465" ] || { echo "FAIL: SPC-1500 graphics (200-line DIP) hash $G1 (want 67328465)"; exit 1; }
[ "$G2" = "9F0AC1BC" ] || { echo "FAIL: SPC-1500 graphics (400-line DIP) hash $G2 (want 9F0AC1BC)"; exit 1; }
echo "PASS: SPC-1500 BASIC graphics (LINE/CIRCLE screen hashes)"
# 디스크 부팅(SD-1500A): 부팅 메뉴 F → IPL 이 uPD765A 로 부트 섹터와 프로그램을 읽어 실행 → 화면에 "FDD BOOT OK"
DISK=$(mktemp)
python3 tools/mkfd15test.py "$DISK" > /dev/null
T4=$(./build/spc15run --dir "$D" --frames 1500 --press 4:5@400 --disk "$DISK")
rm -f "$DISK"
echo "$T4" | grep -q '^|FDD BOOT OK' || { echo "FAIL: SPC-1500 floppy boot (menu F)"; echo "$T4" | awk '/text screen/{f=1} f' | grep -v '^|$' | head -8; exit 1; }
echo "PASS: SPC-1500 floppy boot (IPL menu F -> uPD765A -> program runs)"
# 드라이브 선택(제어 레지스터 bit0 = A, bit1 = B): 디스크가 B 에만 있으면 A 부팅은 "준비 안 됨" 으로 메뉴로 돌아옴, 양쪽에 있어도 A 로 부팅
DISK=$(mktemp); python3 tools/mkfd15test.py "$DISK" > /dev/null
T5=$(./build/spc15run --dir "$D" --frames 1500 --press 4:5@400 --diskb "$DISK")
T6=$(./build/spc15run --dir "$D" --frames 1500 --press 4:5@400 --disk "$DISK" --diskb "$DISK")
rm -f "$DISK"
{ echo "$T5" | grep -q ' BASIC$' && ! echo "$T5" | grep -q 'FDD BOOT OK'; } || { echo "FAIL: SPC-1500 empty drive A must return to the boot menu"; echo "$T5" | awk '/text screen/{f=1} f' | grep -v '^|$' | head -6; exit 1; }
echo "$T6" | grep -q '^|FDD BOOT OK' || { echo "FAIL: SPC-1500 boot from A with both drives loaded"; exit 1; }
echo "PASS: SPC-1500 drive select (A empty -> back to menu, A+B -> boots from A)"
# 카세트 왕복: ROM 의 SAVE 로 녹음한 테이프를 새 기계에 꽂아 LOAD → LIST → RUN (녹음 규격·재생·ROM 읽기 확인)
TAPE=$(mktemp)
./build/spc15run --dir "$D" --frames 9000 --press 4:6@400 --tapeout "$TAPE" --type $'10 print 12345\nsave "a"\n' | grep -q 'tape out: [1-9][0-9][0-9][0-9]' || { echo "FAIL: SPC-1500 SAVE recorded no tape"; rm -f "$TAPE"; exit 1; }
PAD=""; for i in $(seq 1 250); do PAD="$PAD
"; done                                                    # LOAD 가 끝날 때까지 빈 줄로 기다림 (읽는 동안 키는 버려짐)
T3=$(./build/spc15run --dir "$D" --frames 24000 --press 4:6@400 --tapein "$TAPE" --type "load \"a\"${PAD}list
run
")
rm -f "$TAPE"
echo "$T3" | grep -q '^|10 PRINT 12345$' && echo "$T3" | grep -q '^| 12345$' || { echo "FAIL: SPC-1500 tape SAVE/LOAD round trip"; echo "$T3" | awk '/text screen/{f=1} f' | grep -v '^|$' | head -12; exit 1; }
echo "PASS: SPC-1500 cassette round trip (SAVE -> tape -> LOAD -> LIST/RUN)"
