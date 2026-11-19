#!/bin/bash
# 사용: fe7.sh <기종> <게임폴더> <KEYS> [START] [GAP] [TAIL]  → 프런트엔드(fehost)로 디스크 A 에 첫 디스크를 꽂고 키 입력 후 화면 저장
MACH="$1"; G="$2"; KEYS="$3"; START="${4:-800}"; GAP="${5:-400}"; TAIL="${6:-2500}"
S=/mnt/c/Users/user/AppData/Local/Temp/x1g
cd /mnt/h/SPC-1000/x86spc1000
make build/fehost 2>&1 | grep -i " error"
T=/tmp/fe7; rm -rf $T; R=$T/root
mkdir -p $R/Machines "$R/Storage Device/DISK/$MACH"
ln -s $PWD/machines/$MACH $R/Machines/$MACH
a=$(find "$S/$G" -type f \( -iname "*.d88" -o -iname "*.2d" \) | sort | head -1)
cp "$a" "$R/Storage Device/DISK/$MACH/game.d88"
printf "[State]\nMachine=$MACH\nLanguage=ko\n" > $R/x86spc.ini
FEP='0:\Storage Device\DISK\'"$MACH"'\game.d88'
FEDISK="$FEP" FEDISK_F=2 ROOT=$R MACHINE=$MACH W=1280 H=800 KEYS="$KEYS" START=$START GAP=$GAP TAIL=$TAIL SHOT=$T/a SHOTALL=1 ./build/fehost 2>&1 | tail -1
ls $T | tr '\n' ' '
rm -f /mnt/c/Users/user/AppData/Local/Temp/vc/a_*.ppm
cp $T/a_*.ppm /mnt/c/Users/user/AppData/Local/Temp/vc/ 2>/dev/null
