#!/bin/bash
# fehost 의 MENUDUMP 출력 형식 확인용
MACH="${1:-SPC-1000}"
cd /mnt/h/SPC-1000/x86spc1000 || exit 1
T=/tmp/md2_$MACH; rm -rf $T; R=$T/root
mkdir -p $R/Machines
ln -s $PWD/machines/$MACH $R/Machines/$MACH
printf "[State]\nMachine=$MACH\nLanguage=ko\n" > $R/x86spc.ini
ROOT=$R MACHINE=$MACH MENUDUMP=1 ./build/fehost 2>&1 | head -${2:-12} | cat -A | cut -c1-140
