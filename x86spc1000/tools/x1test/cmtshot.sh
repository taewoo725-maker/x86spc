#!/bin/bash
# X1 데이터 레코더 메뉴(재생·정지·빨리감기·뒤로 감기)를 찍음 (WSL).  사용: cmtshot.sh <출력 ppm> [기종 X1|X1turbo]
OUT="$1"; MACH="${2:-X1}"
cd /mnt/h/SPC-1000/x86spc1000 || exit 1
make build/fehost 2>&1 | grep -i " error"
T=/tmp/cmts; rm -rf $T; R=$T/root
mkdir -p $R/Machines "$R/Storage Device/CAS/$MACH"
ln -s $PWD/machines/$MACH $R/Machines/$MACH
python3 - "$R/Storage Device/CAS/$MACH/t.tap" <<'EOF'
import sys
h = bytearray(0x28); h[0:4] = b'TAPE'; h[0x1C] = 8000 & 255; h[0x1D] = 8000 >> 8
open(sys.argv[1], 'wb').write(bytes(h) + bytes(8192))
EOF
printf "[State]\nMachine=$MACH\nLanguage=ko\n" > $R/x86spc.ini
FETAPE="$R/Storage Device/CAS/$MACH/t.tap" ROOT=$R MACHINE=$MACH W=1280 H=800 KEYS="f10,enter,enter,down,down,enter" START=90 GAP=20 TAIL=60 SHOT=$T/a SHOTALL=1 ./build/fehost > $T/log.txt 2>&1
last=$(ls $T/a_*.ppm 2>/dev/null | tail -1)
cp "$last" "$OUT"
grep -iE "tape|테이프" $T/log.txt | head -3
