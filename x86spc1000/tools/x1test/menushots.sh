#!/bin/bash
# 상단 메뉴(파일>미디어, 옵션)를 기종마다 찍음 (WSL).  사용: menushots.sh <출력폴더(WSL 경로)> [기종...]
OUT="$1"; shift
MACHS="${@:-SPC-1000 SPC-1500 X1 X1turbo}"
cd /mnt/h/SPC-1000/x86spc1000 || exit 1
mkdir -p "$OUT"
for MACH in $MACHS; do
  for K in "f10,enter,enter:media" "f10,right,right,enter:options" "f10,right,right,right,enter:tools"; do
    KEYS="${K%%:*}"; NM="${K##*:}"
    T=/tmp/ms_$MACH; rm -rf $T; R=$T/root
    mkdir -p $R/Machines
    ln -s $PWD/machines/$MACH $R/Machines/$MACH
    printf "[State]\nMachine=$MACH\nLanguage=ko\n" > $R/x86spc.ini
    ROOT=$R MACHINE=$MACH W=1280 H=800 KEYS="$KEYS" START=60 GAP=20 TAIL=60 SHOT=$T/a SHOTALL=1 ./build/fehost > $T/log.txt 2>&1
    last=$(ls $T/a_*.ppm 2>/dev/null | tail -1)
    [ -n "$last" ] && cp "$last" "$OUT/${MACH}_${NM}.ppm"
  done
done
ls "$OUT" | grep -c ppm
