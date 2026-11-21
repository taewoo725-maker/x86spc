#!/bin/bash
# 대조: 리셋 없이 9000h 에 쓴 표식이 읽히는지 (FEPOKE 가 기종에서 먹는지 확인). 사용: pokecheck.sh [주소=9000]
A="${1:-9000}"
cd /mnt/h/SPC-1000/x86spc1000 || exit 1
for MACH in X1 SPC-1000 SPC-1500; do
  T=/tmp/pc_$MACH; rm -rf $T; R=$T/root
  mkdir -p $R/Machines
  ln -s $PWD/machines/$MACH $R/Machines/$MACH
  printf "[State]\nMachine=$MACH\nLanguage=ko\n" > $R/x86spc.ini
  out=$(FEPOKE=$A:5A@100 FEPEEK=$A@130 ROOT=$R MACHINE=$MACH W=1280 H=800 START=1 TAIL=200 ./build/fehost 2>&1 | grep -E '^PEEK')
  echo "$MACH (리셋 없음): $out"
done
