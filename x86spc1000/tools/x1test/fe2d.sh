#!/bin/bash
# 프런트엔드(fehost)로 원시 .2d 디스크 열기 시험 (WSL). 사용: fe2d.sh 폴더 파일(.2d) 기종 [프레임]
G="$1"; F="$2"; MACH="${3:-X1}"; TAIL="${4:-3000}"
S=/mnt/c/Users/user/AppData/Local/Temp/x1g
cd /mnt/h/SPC-1000/x86spc1000
make build/fehost 2>&1 | grep -i " error"
T=/mnt/c/Users/user/AppData/Local/Temp/fe2d; rm -rf $T; R=$T/root
mkdir -p $R/Machines "$R/Storage Device/DISK/$MACH"
ln -s $PWD/machines/$MACH $R/Machines/$MACH
cp "$S/$G/$F" "$R/Storage Device/DISK/$MACH/game.2d"
printf "[State]\nMachine=$MACH\nLanguage=ko\n" > $R/x86spc.ini
FEP='0:\Storage Device\DISK\'"$MACH"'\game.2d'
FEDISK="$FEP" FEDISK_F=2 ROOT=$R MACHINE=$MACH W=1280 H=800 TAIL=$TAIL START=1 SHOT=$T/a ./build/fehost 2>&1 | tail -2
ls $T | tr '\n' ' '
python3 -c "
from PIL import Image
Image.open('$T/a_99.ppm').save('/mnt/c/Users/user/AppData/Local/Temp/x1o/fe2d.png')" 2>&1 | tail -1
