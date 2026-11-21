#!/bin/bash
# 기종마다 메뉴를 탐색하는 키 순서로 키 한 번당 다시 보내는 면적(%)을 잼. CHECKDIRTY=1 이면 "바뀐 사각형만 옮긴 화면"이 실제 그림과 같은지도 확인(DIRTYMISS 가 0 이어야 함)
cd /mnt/h/SPC-1000/x86spc1000 || exit 1
make build/fehost 2>&1 | grep -E ' error|conflicting|redefin'
for M in ${MACHS:-SPC-1000 X1}; do echo "== $M"; CHECKDIRTY=${CHECKDIRTY:-} bash tools/x1test/menudirty.sh $M "$@"; done
