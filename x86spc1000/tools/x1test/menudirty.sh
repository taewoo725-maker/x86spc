#!/bin/bash
# 메뉴 키 한 번에 화면을 얼마나 다시 그리는지 (DIRTY=1): 키마다 다시 그린 면적(%)과 걸린 시간.  사용: menudirty.sh [기종=SPC-1000] [키 목록]
MACH="${1:-SPC-1000}"
KEYS="${2:-f10,down,down,down,right,down,down,up,esc,f10,right,down,down,right,down,esc,esc}"
cd /mnt/h/SPC-1000/x86spc1000 || exit 1
make build/fehost 2>&1 | grep -i " error"
T=/tmp/md_$MACH; rm -rf $T; R=$T/root
mkdir -p $R/Machines
ln -s $PWD/machines/$MACH $R/Machines/$MACH
printf "[State]\nMachine=$MACH\nLanguage=ko\n" > $R/x86spc.ini
DIRTY=1 ROOT=$R MACHINE=$MACH W=1280 H=800 KEYS="$KEYS" START=200 GAP=30 TAIL=30 ./build/fehost 2>&1 | grep -E "^f[0-9]+ key|^fehost" | awk '
/^f[0-9]+ key/ { split($0,a," "); k=$2; ph=$3; if (ph=="ph0") { printf "%-8s %-8s %s %s %s %s\n", k, ph, $5, $6, $7, $9 } }
/^fehost/ { print }'
