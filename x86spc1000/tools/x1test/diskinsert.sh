#!/bin/bash
# X1 에 디스크를 꽂는 시점·키에 따라 부팅되는지: 사용: diskinsert.sh <출력 ppm> <기종 X1|X1turbo> <꽂는 프레임> <키 목록(없으면 -)> [화면 프레임]
OUT="$1"; MACH="$2"; INS="$3"; KEYS="$4"; [ "$KEYS" = "-" ] && KEYS=""
W="${W:-/mnt/c/Users/Kimtaewoo/AppData/Local/Temp/x1regr}"
cd /mnt/h/SPC-1000/x86spc1000 || exit 1
T=/tmp/di_$MACH; rm -rf $T; R=$T/root
mkdir -p $R/Machines "$R/Storage Device/DISK/$MACH"
ln -s $PWD/machines/$MACH $R/Machines/$MACH
GAME="${GAME:-galaga}"
D=$(find $W/g/$GAME -type f \( -iname "*.2d" -o -iname "*.d88" \) | sort | head -1)
echo "disk: $D"
cp "$D" "$R/Storage Device/DISK/$MACH/game.2d"
[ "${D##*.}" = "d88" ] && cp "$D" "$R/Storage Device/DISK/$MACH/game.d88" && FEPNAME=game.d88 || FEPNAME=game.2d
printf "[State]\nMachine=$MACH\nLanguage=ko\n" > $R/x86spc.ini
FEP='0:\Storage Device\DISK\'"$MACH"'\'"$FEPNAME"
FEDISK="$FEP" FEDISK_F=$INS ROOT=$R MACHINE=$MACH W=1280 H=800 KEYS="$KEYS" START=${START:-$((INS+200))} GAP=${GAP:-40} TAIL=${TAIL:-600} SHOT=$T/a SHOTALL=1 ./build/fehost > $T/log.txt 2>&1
last=$(ls $T/a_*.ppm | tail -1)
cp "$last" "$OUT"
