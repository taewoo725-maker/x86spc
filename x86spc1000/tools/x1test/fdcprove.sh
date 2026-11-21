#!/bin/bash
# 새 FDC 시험이 수정 전 코드에서는 실패하는지(시험이 쓸모 있는지) 확인: 수정 한 줄을 뺀 사본으로 빌드해 돌려 봄
cd /mnt/h/SPC-1000/x86spc1000 || exit 1
make build/x1fdc 2>&1 | grep -E ' error|\*\*\*'
echo "--- 수정 포함:"; ./build/x1fdc
W=/tmp/fdcprove; rm -rf $W; mkdir -p $W; cp -r src host $W/
before=$(grep -c 'NOT READY(bit 7)를 지움' $W/src/x1.c)
sed -i '/NOT READY(bit 7)를 지움/d' $W/src/x1.c
echo "수정 줄: 제거 전 $before 개 → 제거 후 $(grep -c 'NOT READY(bit 7)를 지움' $W/src/x1.c) 개"
( cd $W && cc -O2 -std=c11 -Isrc -o x1fdc_old src/z80.c src/x1.c src/x1vid.c src/psg.c host/x1_fdctest.c 2>&1 | grep -E ' error' )
echo "--- 수정 뺀 사본 (실패해야 정상):"; $W/x1fdc_old; echo "exit=$?"
