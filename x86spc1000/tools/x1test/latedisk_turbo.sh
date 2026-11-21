#!/bin/bash
# X1 turbo: 메뉴가 뜬 뒤(프레임 1500)에 디스크를 꽂고 F·0·0 으로 부팅되는지 (turbo IPL 은 키가 세 번)
G="${1:-1942}"
W="${W:-/mnt/c/Users/Kimtaewoo/AppData/Local/Temp/x1regr}"
cd /mnt/h/SPC-1000/x86spc1000 || exit 1
D=$(find $W/g/$G -type f \( -iname "*.2d" -o -iname "*.d88" \) | sort | head -1)
M=machines/X1turbo; A="--ipl $M/ipl.rom --ank8 $M/ank8.rom --ank16 $M/ank16.rom --kanji $M --turbo"
echo "== turbo: 늦게 꽂고 F,0,0"
./build/x1run $A --late-disk "$D@1500" --key 46@2000+3 --key 30@2600+3 --key 30@3200+3 --frames 9000 | grep -E "late disk|frames=|vram nonzero"
echo "== turbo: 처음부터 꽂고 F,0,0 (대조)"
./build/x1run $A --disk "$D" --key 46@800+3 --key 30@1200+3 --key 30@1600+3 --frames 9000 | grep -E "frames=|vram nonzero"
