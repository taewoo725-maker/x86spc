#!/bin/bash
# 실행 메뉴에서 NMI·IPL 리셋을 눌러 보고 화면·로그를 남김 (WSL).  사용: resetpress.sh <출력 폴더> <기종> <내려가는 횟수>
OUT="$1"; MACH="$2"; N="$3"
cd /mnt/h/SPC-1000/x86spc1000 || exit 1
make build/fehost 2>&1 | grep -i " error"
mkdir -p "$OUT"
T=/tmp/rp_$MACH_$N; rm -rf $T; R=$T/root
mkdir -p $R/Machines
ln -s $PWD/machines/$MACH $R/Machines/$MACH
printf "[State]\nMachine=$MACH\nLanguage=ko\n" > $R/x86spc.ini
KEYS="f10,right,enter"
for i in $(seq 1 $N); do KEYS="$KEYS,down"; done
KEYS="$KEYS,enter"
ROOT=$R MACHINE=$MACH W=1280 H=800 KEYS="$KEYS" START=200 GAP=20 TAIL=8 SHOT=$T/a SHOTALL=1 ./build/fehost > $T/log.txt 2>&1
echo "exit=$?"
last=$(ls $T/a_*.ppm 2>/dev/null | tail -1)
cp "$last" "$OUT/${MACH}_reset_$N.ppm"
tail -3 $T/log.txt
