#!/bin/bash
# 갤러그(.2d): 제목 화면에서 Space 를 누르면 LEVEL 선택으로 넘어가는지 (기준 x1run 과 지금 x1run 비교)
W="${W:-/mnt/c/Users/Kimtaewoo/AppData/Local/Temp/x1regr}"
REPO=/mnt/h/SPC-1000
ROM="$REPO/x86spc1000/machines/X1"
D=$(find $W/g -iname "galaga.2d" | head -1)
for v in old new; do
  if [ $v = old ]; then bin=$W/old/x86spc1000/build/x1run; else bin=$REPO/x86spc1000/build/x1run; fi
  for F in 3000 5000 6500; do
    out=$($bin --ipl "$ROM/ipl.rom" --ank8 "$ROM/ank8.rom" --disk "$D" --frames 9000 --key 20@$F+8 </dev/null 2>&1)
    lv=$(echo "$out" | grep -c "LEVEL-1")
    ps=$(echo "$out" | grep -c "PUSH SPACE")
    echo "$v: Space@$F  LEVEL 화면=$lv  PUSH SPACE 화면=$ps"
  done
done
