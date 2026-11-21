#!/bin/bash
# 게임(첫 디스크)을 돌리는 중에 다른 zip/디스크로 바꿈 (삽입 함수 직접 호출) → 알림·결과 확인.  사용: swapdirect.sh <출력 ppm> <첫 파일> <바꿀 파일> [기종 X1]
OUT="$1"; FIRST="$2"; SECOND="$3"; MACH="${4:-X1}"
REPO=/mnt/h/SPC-1000
cd $REPO/x86spc1000 || exit 1
T=/tmp/sd_$MACH; rm -rf $T; R=$T/root
mkdir -p $R/Machines "$R/Storage Device/DISK/$MACH"
ln -s $PWD/machines/$MACH $R/Machines/$MACH
for z in 1942 galaga ldrun; do cp "$REPO/spc자료/x1_flop/$z.zip" "$R/Storage Device/DISK/$MACH/"; done
printf "[State]\nMachine=$MACH\nLanguage=ko\n" > $R/x86spc.ini
B='0:\Storage Device\DISK\'"$MACH"'\'
FEDISK="$B$FIRST" FEDISK_F=2 FEDISK2="$B$SECOND" FEDISK2_F=1000 ROOT=$R MACHINE=$MACH W=1280 H=800 START=1 TAIL=1010 SHOT=$T/a ./build/fehost 2>&1 | grep -E "insert2|PEEK"
last=$(ls $T/a_*.ppm | tail -1); cp "$last" "$OUT"
