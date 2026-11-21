#!/bin/bash
# 프런트엔드(fehost)로 갤러그 디스크를 꽂고 제목 화면에서 Space 를 눌러 LEVEL 선택으로 넘어가는지 화면을 찍음.
# 사용: galagafe.sh <출력 ppm> [Space 누르는 프레임=3000] [조이스틱 설정 Joy1=0(없음)]
OUT="$1"; F="${2:-3000}"
W="${W:-/mnt/c/Users/Kimtaewoo/AppData/Local/Temp/x1regr}"
MACH=X1
cd /mnt/h/SPC-1000/x86spc1000 || exit 1
make build/fehost 2>&1 | grep -i " error"
T=/tmp/gfe; rm -rf $T; R=$T/root
mkdir -p $R/Machines "$R/Storage Device/DISK/$MACH"
ln -s $PWD/machines/$MACH $R/Machines/$MACH
D=$(find $W/g -iname "galaga.2d" | head -1)
cp "$D" "$R/Storage Device/DISK/$MACH/game.2d"
printf "[State]\nMachine=$MACH\nLanguage=ko\n" > $R/x86spc.ini
FEP='0:\Storage Device\DISK\'"$MACH"'\game.2d'
FEDISK="$FEP" FEDISK_F=2 ROOT=$R MACHINE=$MACH W=1280 H=800 KEYS="space" START=$F GAP=20 TAIL=400 SHOT=$T/a SHOTALL=1 ./build/fehost > $T/log.txt 2>&1
echo "exit=$?"
last=$(ls $T/a_*.ppm 2>/dev/null | tail -1)
cp "$last" "$OUT"
