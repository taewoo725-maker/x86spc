#!/bin/bash
# 메뉴 다시 그리기 검증 일괄: 모든 메뉴 항목 + 무작위 키, 네 기종
for M in SPC-1000 SPC-1500 X1 X1turbo; do
  bash /mnt/h/SPC-1000/x86spc1000/tools/x1test/menusweep.sh $M 2>&1 | tail -3
  bash /mnt/h/SPC-1000/x86spc1000/tools/x1test/menufuzz.sh $M 20 60 2>&1 | tail -4
done
