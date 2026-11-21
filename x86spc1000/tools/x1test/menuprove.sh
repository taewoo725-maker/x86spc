#!/bin/bash
# 검증이 쓸모 있는지: 일부러 망가뜨린 필터(바뀐 조각을 하나도 안 보냄)로 같은 시험을 돌리면 화면 불일치가 잡혀야 함.
cd /mnt/h/SPC-1000/x86spc1000 || exit 1
cp kernel/fe.c /tmp/fe.c.good
sed -i 's/if (dh_ep\[y\] != dh_epoch || h != dh_seg\[y\]\[s\]) mask |= 1u << s;/if (0) mask |= 1u << s;/' kernel/fe.c
echo "망가뜨린 줄 수: $(diff /tmp/fe.c.good kernel/fe.c | grep -c '^>')"
make build/fehost 2>&1 | grep -E ' error'
bash tools/x1test/menusweep.sh SPC-1000 2>&1 | tail -4
cp /tmp/fe.c.good kernel/fe.c
make build/fehost 2>&1 | grep -E ' error'
echo "복원 확인: $(diff -q /tmp/fe.c.good kernel/fe.c && echo 같음)"
