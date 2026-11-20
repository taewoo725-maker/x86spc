#!/bin/bash
# 사용: run1.sh <출력이름> <디스크A> [디스크B] -- <x1run 추가 옵션...>   (WSL) → 화면을 PNG 로 Temp\x1o\<이름>.png 에 저장하고 콘솔 출력 끝부분을 보임
N="$1"; A="$2"; shift 2
B=""; if [ "$1" != "--" ] && [ -n "$1" ]; then B="--diskb $1"; shift; fi
[ "$1" = "--" ] && shift
D='/mnt/c/Users/user/Desktop/X1'
O=/mnt/c/Users/user/AppData/Local/Temp/x1o; mkdir -p $O
cd /mnt/h/SPC-1000/x86spc1000
M=${MODEL:-machines/X1}
args=(--ipl $M/ipl.rom --ank8 $M/ank8.rom)
[ -f $M/ank16.rom ] && args+=(--ank16 $M/ank16.rom)
[ "$MODEL" = "machines/X1turbo" ] && args+=(--turbo --kanji machines/X1turbo)
./build/x1run "${args[@]}" --disk "$A" $B --frames ${FR:-9000} --ppm $O/$N.ppm "$@" 2>&1 | tail -${TL:-15}
python3 - <<PY
try:
    from PIL import Image
    Image.open('$O/$N.ppm').save('$O/$N.png')
except Exception as e: print('png fail', e)
PY
