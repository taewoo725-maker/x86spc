#!/bin/bash
# 디스크를 꽂고 → 게임을 돌리고 → 꺼내고 → 같은 파일을 다시 꽂는 흐름 (zip·d88 모두).  사용: ejectre.sh <출력 ppm> [zip|d88] [기종 X1]
OUT="$1"; KIND="${2:-zip}"; MACH="${3:-X1}"
REPO=/mnt/h/SPC-1000
cd $REPO/x86spc1000 || exit 1
T=/tmp/er_$KIND; rm -rf $T; R=$T/root
mkdir -p $R/Machines "$R/Storage Device/DISK/$MACH"
ln -s $PWD/machines/$MACH $R/Machines/$MACH
if [ "$KIND" = zip ]; then cp "$REPO/spc자료/x1_flop/1942.zip" "$R/Storage Device/DISK/$MACH/1942.zip"; NAME=1942.zip
else W="${W:-/mnt/c/Users/Kimtaewoo/AppData/Local/Temp/x1regr}"; cp $W/g/1942/1942.d88 "$R/Storage Device/DISK/$MACH/1942.d88"; NAME=1942.d88; fi
printf "[State]\nMachine=$MACH\nLanguage=ko\n" > $R/x86spc.ini
P='0:\Storage Device\DISK\'"$MACH"'\'"$NAME"
FEDISK="$P" FEDISK_F=2 FEACT=ejectall FEACT_F=900 FEDISK2="$P" FEDISK2_F=1000 FEACT2=hardreset FEACT2_F=1010 \
  ROOT=$R MACHINE=$MACH W=1280 H=800 START=1 TAIL=2500 DIRTY=1 SHOT=$T/a SHOTALL=1 ./build/fehost > $T/log.txt 2>&1
grep -E "insert2|^f90[0-9] |^f10[0-9][0-9] " $T/log.txt | awk '{print}' | head -12
last=$(ls $T/a_*.ppm | tail -1); cp "$last" "$OUT"
