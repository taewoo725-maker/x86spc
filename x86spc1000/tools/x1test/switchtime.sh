#!/bin/bash
# 기종 바꾸기(메뉴의 기종 선택과 같은 동작)에 걸리는 시간을 잼 (WSL, 헤드리스 프런트엔드). 사용: switchtime.sh
cd /mnt/h/SPC-1000/x86spc1000 || exit 1
make build/fehost 2>&1 | grep -i " error"
run() {   # $1 시작 기종, $2 바꿀 기종(없으면 바꾸지 않음)
  T=/tmp/st_$$; rm -rf $T; R=$T/root
  mkdir -p $R/Machines
  for M in SPC-1000 SPC-1500 X1 X1turbo; do ln -s $PWD/machines/$M $R/Machines/$M; done
  printf "[State]\nMachine=$1\nLanguage=ko\n" > $R/x86spc.ini
  if [ -n "$2" ]; then export FEACT="mach:$2" FEACT_F=30; else unset FEACT FEACT_F; fi
  s=$(date +%s.%N)
  ROOT=$R MACHINE=$1 W=1280 H=800 START=1 TAIL=60 ./build/fehost > $T/log.txt 2>&1
  e=$(date +%s.%N)
  printf "%.3f" $(echo "$e - $s" | bc)
}
for pair in "SPC-1000 X1turbo" "X1turbo SPC-1000" "SPC-1000 SPC-1500" "SPC-1500 X1" "X1 X1turbo" "X1turbo X1"; do
  set -- $pair
  base=$(run $1 ""); sw=$(run $1 $2)
  printf "%-9s -> %-9s  전환 없이 %ss, 전환하면 %ss, 차이 %.3fs\n" $1 $2 $base $sw $(echo "$sw - $base" | bc)
done
