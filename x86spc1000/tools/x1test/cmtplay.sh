#!/bin/bash
# X1 데이터 레코더 메뉴에서 재생을 눌러 테이프 위치가 움직이는지 봄 (WSL).  사용: cmtplay.sh <출력 ppm> [키 목록] [기종]
OUT="$1"; KEYS="$2"; MACH="${3:-X1}"
cd /mnt/h/SPC-1000/x86spc1000 || exit 1
make build/fehost 2>&1 | grep -i " error"
T=/tmp/cmtp; rm -rf $T; R=$T/root
mkdir -p $R/Machines "$R/Storage Device/CAS/$MACH"
ln -s $PWD/machines/$MACH $R/Machines/$MACH
python3 - "$R/Storage Device/CAS/$MACH/t.tap" <<'EOF'
import sys
h = bytearray(0x28); h[0:4] = b'TAPE'; h[0x1C] = 8000 & 255; h[0x1D] = 8000 >> 8
open(sys.argv[1], 'wb').write(bytes(h) + bytes(200000))
EOF
printf "[State]\nMachine=$MACH\nLanguage=ko\n" > $R/x86spc.ini
FETAPE="$R/Storage Device/CAS/$MACH/t.tap" ROOT=$R MACHINE=$MACH W=1280 H=800 KEYS="$KEYS" START=90 GAP=25 TAIL=120 SHOT=$T/a SHOTALL=1 ./build/fehost > $T/log.txt 2>&1
last=$(ls $T/a_*.ppm 2>/dev/null | tail -1)
cp "$last" "$OUT"
