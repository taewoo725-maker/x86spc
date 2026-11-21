#!/bin/bash
# 속성 창(에뮬레이션·비디오·사운드 탭)을 기종마다 찍음 (WSL).  사용: propshots.sh <출력폴더(WSL 경로)> [기종...]
OUT="$1"; shift
MACHS="${@:-SPC-1000 SPC-1500 X1 X1turbo}"
cd /mnt/h/SPC-1000/x86spc1000 || exit 1
make build/fehost 2>&1 | grep -i " error"
mkdir -p "$OUT"
for MACH in $MACHS; do
  for ACT in ${ACTS:-emuprops vidprops sndprops}; do
    T=/tmp/ps_$MACH; rm -rf $T; R=$T/root
    mkdir -p $R/Machines
    ln -s $PWD/machines/$MACH $R/Machines/$MACH
    printf "[State]\nMachine=$MACH\nLanguage=ko\n" > $R/x86spc.ini
    FEACT=$ACT FEACT_F=60 ROOT=$R MACHINE=$MACH W=1280 H=800 START=1 TAIL=100 SHOT=$T/a SHOTALL=1 ./build/fehost > $T/log.txt 2>&1
    last=$(ls $T/a_*.ppm 2>/dev/null | tail -1)
    [ -n "$last" ] && cp "$last" "$OUT/${MACH}_${ACT}.ppm"
  done
done
ls "$OUT"
