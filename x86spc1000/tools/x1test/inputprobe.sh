#!/bin/bash
# 방향키·Space 등을 누른 동안 X1 코어가 보는 입력값을 출력 (게임 키 E3 3바이트, 조이스틱 1·2, 키 코드).  사용: inputprobe.sh <키 목록> [Joy1 설정 0/1] [기종]
KEYS="$1"; JOY="${2:-0}"; MACH="${3:-X1}"
cd /mnt/h/SPC-1000/x86spc1000 || exit 1
make build/fehost 2>&1 | grep -i " error"
T=/tmp/ip_$MACH; rm -rf $T; R=$T/root
mkdir -p $R/Machines
ln -s $PWD/machines/$MACH $R/Machines/$MACH
if [ "$JOY" = "-" ]; then printf "[State]\nMachine=$MACH\nLanguage=ko\n" > $R/x86spc.ini; else printf "[State]\nMachine=$MACH\nLanguage=ko\nJoy1=$JOY\n" > $R/x86spc.ini; fi
FEINPUT=20 ROOT=$R MACHINE=$MACH W=1280 H=800 KEYS="$KEYS" START=100 GAP=100 TAIL=60 ./build/fehost 2>&1 | grep "^INPUT" | awk '{k=$3" "$4" "$5" "$6" "$7" "$8; if (k!=prev) {print; prev=k}}'
