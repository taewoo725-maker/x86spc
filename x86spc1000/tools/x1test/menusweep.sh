#!/bin/bash
# 모든 메뉴 항목을 키로 열어 보면서 CHECKDIRTY=1 로 "바뀐 사각형만 옮긴 화면" 이 실제 그림과 같은지 확인 (DIRTYMISS 가 0 이어야 함).
# 사용: menusweep.sh [기종 SPC-1000]   (MENUDUMP 가 주는 "키 목록<TAB>이름" 줄마다 f10 부터 그 항목까지 눌러 봄)
MACH="${1:-SPC-1000}"
cd /mnt/h/SPC-1000/x86spc1000 || exit 1
make build/fehost 2>&1 | grep -E ' error'
T=/tmp/ms_$MACH; rm -rf $T; R=$T/root
mkdir -p $R/Machines
ln -s $PWD/machines/$MACH $R/Machines/$MACH
printf "[State]\nMachine=$MACH\nLanguage=ko\n" > $R/x86spc.ini
ROOT=$R MACHINE=$MACH MENUDUMP=1 ./build/fehost 2>&1 | grep -P "^\d+\tf10" > $T/items.txt
echo "$MACH: 메뉴 항목 $(wc -l < $T/items.txt)개"
bad=0; n=0; worst=0
while IFS=$'\t' read -r depth keys name; do
  [ -z "$keys" ] && continue
  k="$keys"
  out=$(CHECKDIRTY=1 DIRTY=1 ROOT=$R MACHINE=$MACH W=1280 H=800 KEYS="$k" START=120 GAP=12 TAIL=20 ./build/fehost 2>&1)
  m=$(echo "$out" | grep -c DIRTYMISS)
  n=$((n+1))
  if [ "$m" != "0" ]; then bad=$((bad+1)); echo "  불일치: [$keys] $name  ($m 회)"; echo "$out" | grep DIRTYMISS | head -2; fi
done < $T/items.txt
echo "$MACH: 시험한 항목 $n, 화면 불일치가 있었던 항목 $bad"
