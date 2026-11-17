#!/bin/bash
# 만든이: KimTaeWoo
# x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE)
# 디스크 자동 저장 시험: 프런트엔드(fehost)에 시험 디스크를 넣고 부팅 메뉴 C → 시험 프로그램이 디스크에 쓴 뒤,
# **종료·꺼내기 없이** 2초(가상 시계) 뒤 자동 저장 반복이 이미지 파일에 되써 주는지 본다.
#   (fehost 는 끝날 때 저장하는 길을 부르지 않으므로, 파일이 바뀌어 있다면 자동 저장 반복이 돈 것이다.
#    0.5.0~0.7.0 에서 이 반복이 `if (hd_dirty ...)` 한 줄에 매달려 안 돌았는데 시험이 못 잡았던 것을 막기 위한 시험)
#   저장은 "쓰기 2초 뒤"가 아니라 카드 모터가 멈춘 뒤 2초 뒤라(`!disk_motor()`), 가상 시계로 약 25초(1500프레임)에는 아직 안 되고 3000프레임쯤에 된다 → 4000프레임 돌림.
# 사용법: tests/autosave_test.sh   (먼저 make build/fehost_asan, ROM·글꼴·카드 펌웨어는 machines/SPC-1000/ 에)
set -e
cd "$(dirname "$0")/.."
ROOT=${AUTOSAVE_ROOT:-/tmp/spc_autosave_root}
DSK='Storage Device/DISK/fddtest.dsk'
[ -x build/fehost_asan ] || { echo "FAIL: build/fehost_asan 없음 (make build/fehost_asan)"; exit 1; }
python3 tools/mkfddtest.py build/fddtest.dsk > /dev/null
rm -rf "$ROOT"
mkdir -p "$ROOT/Machines/SPC-1000" "$ROOT/Storage Device/DISK"
cp machines/SPC-1000/* "$ROOT/Machines/SPC-1000/"
cp build/fddtest.dsk "$ROOT/$DSK"
ASAN_OPTIONS=detect_leaks=0 ROOT="$ROOT" FEDISK="0:\\Storage Device\\DISK\\fddtest.dsk" START=300 KEYS=c TAIL=4000 \
    timeout 600 ./build/fehost_asan > /tmp/autosave_fehost.log 2>&1 || true
python3 - build/fddtest.dsk "$ROOT/$DSK" <<'EOF'
import sys
a = open(sys.argv[1], 'rb').read()
b = open(sys.argv[2], 'rb').read()
if len(a) != len(b):
    print('FAIL: autosave changed the file size', len(a), '->', len(b)); sys.exit(1)
changed = sorted({i // 256 for i in range(len(a)) if a[i] != b[i]})
# fddtest.asm 의 T1~T4 (섹터 수, 실린더*2+면, 시작 섹터): 드라이브 B 쪽(T5~T7)은 호스트에 B 가 없어 쓰지 못함
exp = set()
for cnt, d, s in ((1, 11, 3), (4, 20, 1), (16, 21, 1), (1, 79, 16)):
    for k in range(cnt):
        exp.add(d * 16 + s - 1 + k)
if not changed:
    print('FAIL: image file untouched — disk autosave loop did not run (0 changed sectors)'); sys.exit(1)
if set(changed) != exp:
    print('FAIL: changed sectors differ from written ranges: %d changed, %d expected, outside=%d missing=%d' % (len(changed), len(exp), len(set(changed) - exp), len(exp - set(changed)))); sys.exit(1)
print('PASS: disk autosave wrote exactly the %d written sectors to the image file' % len(exp))
EOF
