#!/bin/bash
# 게임을 돌리는 중에 메뉴(파일 > 미디어 > FDD 0 > 삽입)로 다른 디스크를 고르는 흐름.  사용: swapdisk.sh <출력 ppm> [기종 X1] [첫 디스크 zip 이름] [키 목록]
OUT="$1"; MACH="${2:-X1}"; FIRST="${3:-1942.zip}"
KEYS="${4:-f10,enter,enter,enter,enter,down,enter}"
REPO=/mnt/h/SPC-1000
cd $REPO/x86spc1000 || exit 1
T=/tmp/sw_$MACH; rm -rf $T; R=$T/root
mkdir -p $R/Machines "$R/Storage Device/DISK/$MACH"
ln -s $PWD/machines/$MACH $R/Machines/$MACH
for z in 1942 galaga ldrun arkanoid; do [ -f "$REPO/spc자료/x1_flop/$z.zip" ] && cp "$REPO/spc자료/x1_flop/$z.zip" "$R/Storage Device/DISK/$MACH/"; done
printf "[State]\nMachine=$MACH\nLanguage=ko\n" > $R/x86spc.ini
P='0:\Storage Device\DISK\'"$MACH"'\'"$FIRST"
FEDISK="$P" FEDISK_F=2 ROOT=$R MACHINE=$MACH W=1280 H=800 KEYS="$KEYS" START=900 GAP=40 TAIL=200 SHOT=$T/a SHOTALL=1 ./build/fehost > $T/log.txt 2>&1
ls "$R/Storage Device/DISK/$MACH/" | tr '\n' ' '; echo
last=$(ls $T/a_*.ppm | tail -1); cp "$last" "$OUT"
