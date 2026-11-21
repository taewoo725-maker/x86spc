#!/bin/bash
# 1942: X 로 시작한 뒤 방향키를 길게 눌러 비행기가 움직이는지.  사용: arrow1942.sh <출력 ppm> <키 목록> [기종 X1]  (EXTRA_INI='Joy1=1\n' 로 조이스틱=키보드)
OUT="$1"; KEYS="$2"; MACH="${3:-X1}"
W="${W:-/mnt/c/Users/Kimtaewoo/AppData/Local/Temp/x1regr}"
cd /mnt/h/SPC-1000/x86spc1000 || exit 1
T=/tmp/a42_$MACH; rm -rf $T; R=$T/root
mkdir -p $R/Machines "$R/Storage Device/DISK/$MACH"
ln -s $PWD/machines/$MACH $R/Machines/$MACH
cp "$W/g/1942/1942.d88" "$R/Storage Device/DISK/$MACH/game.d88"
printf "[State]\nMachine=$MACH\nLanguage=ko\n${EXTRA_INI}" > $R/x86spc.ini
FEDISK='0:\Storage Device\DISK\'"$MACH"'\game.d88' FEDISK_F=2 ROOT=$R MACHINE=$MACH W=1280 H=800 KEYS="$KEYS" START=${START:-2500} GAP=${GAP:-400} TAIL=60 SHOT=$T/a SHOTALL=1 ./build/fehost > $T/log.txt 2>&1
last=$(ls $T/a_*.ppm | tail -1); cp "$last" "$OUT"
