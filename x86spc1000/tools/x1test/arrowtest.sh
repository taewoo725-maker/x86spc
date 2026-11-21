#!/bin/bash
# 프런트엔드에서 갤러그 제목 → Space → LEVEL 선택에서 방향키(↓·↑)로 커서가 움직이는지.  사용: arrowtest.sh <출력 ppm> <키 목록> [기종 X1]
OUT="$1"; KEYS="$2"; MACH="${3:-X1}"
W="${W:-/mnt/c/Users/Kimtaewoo/AppData/Local/Temp/x1regr}"
cd /mnt/h/SPC-1000/x86spc1000 || exit 1
T=/tmp/ar_$MACH; rm -rf $T; R=$T/root
mkdir -p $R/Machines "$R/Storage Device/DISK/$MACH"
ln -s $PWD/machines/$MACH $R/Machines/$MACH
cp "$(find $W/g/galaga -type f | head -1)" "$R/Storage Device/DISK/$MACH/game.2d"
printf "[State]\nMachine=$MACH\nLanguage=ko\n${EXTRA_INI}" > $R/x86spc.ini
FEDISK='0:\Storage Device\DISK\'"$MACH"'\game.2d' FEDISK_F=2 ROOT=$R MACHINE=$MACH W=1280 H=800 KEYS="$KEYS" START=3000 GAP=${GAP:-120} TAIL=150 SHOT=$T/a SHOTALL=1 ./build/fehost > $T/log.txt 2>&1
last=$(ls $T/a_*.ppm | tail -1); cp "$last" "$OUT"
