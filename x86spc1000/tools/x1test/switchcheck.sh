#!/bin/bash
# 기종 전환 동작이 실제로 일어났는지: SPC-1000 으로 시작 → 프레임 30 에 X1turbo 로 전환 → 마지막 화면 저장
OUT="$1"
cd /mnt/h/SPC-1000/x86spc1000 || exit 1
T=/tmp/sc_chk; rm -rf $T; R=$T/root
mkdir -p $R/Machines
for M in SPC-1000 SPC-1500 X1 X1turbo; do ln -s $PWD/machines/$M $R/Machines/$M; done
printf "[State]\nMachine=SPC-1000\nLanguage=ko\n" > $R/x86spc.ini
FEACT="mach:X1turbo" FEACT_F=30 ROOT=$R MACHINE=SPC-1000 W=1280 H=800 START=1 TAIL=200 SHOT=$T/a SHOTALL=1 ./build/fehost > $T/log.txt 2>&1
last=$(ls $T/a_*.ppm | tail -1)
cp "$last" "$OUT"
grep -iE "machine|기종" $T/log.txt | head -3
