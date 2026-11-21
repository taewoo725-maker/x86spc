#!/bin/bash
# 메뉴 키를 무작위로 많이 눌러 CHECKDIRTY 로 화면 불일치(DIRTYMISS)를 찾음.  사용: menufuzz.sh [기종] [횟수 30] [키 수 60]
MACH="${1:-SPC-1000}"; RUNS="${2:-30}"; LEN="${3:-60}"
cd /mnt/h/SPC-1000/x86spc1000 || exit 1
T=/tmp/mf_$MACH; rm -rf $T; R=$T/root
mkdir -p $R/Machines
ln -s $PWD/machines/$MACH $R/Machines/$MACH
printf "[State]\nMachine=$MACH\nLanguage=ko\n" > $R/x86spc.ini
python3 - "$RUNS" "$LEN" > $T/seqs.txt <<'PY'
import random, sys
runs, ln = int(sys.argv[1]), int(sys.argv[2])
for s in range(runs):
    r = random.Random(1000 + s)
    ks = ['f10']
    for _ in range(ln):
        ks.append(r.choice(['down'] * 5 + ['up'] * 3 + ['right'] * 3 + ['left'] * 3 + ['esc'] * 2 + ['enter']))
        if ks[-1] == 'enter' and r.random() < 0.7: ks.append('esc'); ks.append('esc')   # 열린 창은 대개 바로 닫음
    print(','.join(ks))
PY
bad=0; n=0
while read -r k; do
  n=$((n+1))
  out=$(CHECKDIRTY=1 ROOT=$R MACHINE=$MACH W=1280 H=800 KEYS="$k" START=100 GAP=6 TAIL=20 timeout 120 ./build/fehost 2>&1)
  m=$(echo "$out" | grep -c DIRTYMISS)
  if [ "$m" != "0" ]; then bad=$((bad+1)); echo "  불일치(시드 $n): $m 회"; echo "$out" | grep DIRTYMISS | head -2; echo "  키: $k" | cut -c1-300; fi
done < $T/seqs.txt
echo "$MACH: 무작위 키 $n 회 시험, 화면 불일치 $bad 회"
