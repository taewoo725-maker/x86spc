#!/bin/bash
# X1 장치 상태 창(도구 > 장치 상태)을 찍음 (WSL).  사용: x1devshot.sh <출력 ppm> <기종> [내려가는 횟수=5]
OUT="$1"; MACH="${2:-X1turbo}"; N="${3:-5}"
cd /mnt/h/SPC-1000/x86spc1000 || exit 1
make build/fehost 2>&1 | grep -i " error"
T=/tmp/xd_$MACH; rm -rf $T; R=$T/root
mkdir -p $R/Machines
ln -s $PWD/machines/$MACH $R/Machines/$MACH
printf "[State]\nMachine=$MACH\nLanguage=ko\n" > $R/x86spc.ini
KEYS="f10,right,right,right,enter"
for i in $(seq 1 $N); do KEYS="$KEYS,down"; done
KEYS="$KEYS,enter"
ROOT=$R MACHINE=$MACH W=1280 H=800 KEYS="$KEYS" START=150 GAP=20 TAIL=40 SHOT=$T/a SHOTALL=1 ./build/fehost > $T/log.txt 2>&1
echo "exit=$?"
last=$(ls $T/a_*.ppm 2>/dev/null | tail -1)
cp "$last" "$OUT"
