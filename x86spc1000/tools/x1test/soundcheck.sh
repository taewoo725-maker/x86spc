#!/bin/bash
# 프런트엔드가 내보내는 소리를 WAV 로 저장해 파형 크기를 봄.  사용: soundcheck.sh <출력 wav> [게임 galaga|1942] [키 목록] [기종 X1]
OUT="$1"; GAME="${2:-galaga}"; KEYS="${3:-space}"; MACH="${4:-X1}"
W="${W:-/mnt/c/Users/Kimtaewoo/AppData/Local/Temp/x1regr}"
cd /mnt/h/SPC-1000/x86spc1000 || exit 1
make build/fehost 2>&1 | grep -i " error"
T=/tmp/snd_$MACH; rm -rf $T; R=$T/root
mkdir -p $R/Machines "$R/Storage Device/DISK/$MACH"
ln -s $PWD/machines/$MACH $R/Machines/$MACH
D=$(find $W/g/$GAME -type f | sort | head -1); EXT="${D##*.}"
cp "$D" "$R/Storage Device/DISK/$MACH/game.$EXT"
printf "[State]\nMachine=$MACH\nLanguage=ko\n" > $R/x86spc.ini
WAV="$OUT" FEDISK='0:\Storage Device\DISK\'"$MACH"'\game.'"$EXT" FEDISK_F=2 ROOT=$R MACHINE=$MACH W=1280 H=800 KEYS="$KEYS" START=2500 GAP=300 TAIL=900 ./build/fehost > $T/log.txt 2>&1
ls -l "$OUT" | awk '{print "wav bytes:", $5}'
