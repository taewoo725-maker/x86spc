#!/bin/bash
# 코어 수준: 부팅 메뉴가 뜬 뒤(프레임 600)에 디스크를 꽂고 F(0x46)·0(0x30) 키로 부팅되는지.  사용: latedisk.sh [게임=1942] [turbo?]
G="${1:-1942}"; TURBO="$2"
W="${W:-/mnt/c/Users/Kimtaewoo/AppData/Local/Temp/x1regr}"
cd /mnt/h/SPC-1000/x86spc1000 || exit 1
make build/x1run 2>&1 | grep -E ' error'
D=$(find $W/g/$G -type f \( -iname "*.2d" -o -iname "*.d88" \) | sort | head -1)
M=machines/X1; ARGS=""
[ -n "$TURBO" ] && { M=machines/X1turbo; ARGS="--turbo --ank16 $M/ank16.rom --kanji $M"; }
echo "== 늦게 꽂고 F,0"
./build/x1run --ipl $M/ipl.rom --ank8 $M/ank8.rom $ARGS --late-disk "$D@600" --key 46@800+3 --key 30@1200+3 --frames 4000 | grep -E "late disk|frames=|fdc:|vram nonzero"
echo "== 처음부터 꽂고(자동 부팅)"
./build/x1run --ipl $M/ipl.rom --ank8 $M/ank8.rom $ARGS --disk "$D" --frames 4000 | grep -E "frames=|fdc:|vram nonzero"
echo "== 처음부터 꽂고 있어도 F,0 을 누르면 (대조)"
./build/x1run --ipl $M/ipl.rom --ank8 $M/ank8.rom $ARGS --disk "$D" --key 46@800+3 --key 30@1200+3 --frames 4000 | grep -E "frames=|fdc:|vram nonzero"
