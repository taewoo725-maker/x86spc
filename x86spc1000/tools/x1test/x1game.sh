#!/bin/bash
# 게임(폴더)마다: 정렬 첫 디스크 = A, 둘째 = B (turbo, 15000 프레임) → 그래픽 도달 여부
D='/mnt/c/Users/user/Desktop/X1'
SRC='/mnt/c/Users/user/AppData/Local/Temp/x1g'
B=/mnt/c/Users/user/AppData/Local/Temp/x1gm1
FR="${FR:-15000}"
rm -rf $B; mkdir -p $B/n
cd /mnt/h/SPC-1000/x86spc1000
ls "$SRC" > $B/games.txt
run_game() {
  g="$1"
  mapfile -t ds < <(find "$SRC/$g" -type f \( -iname "*.d88" -o -iname "*.2d" \) | sort)
  [ ${#ds[@]} -ge 1 ] || exit 0
  args=(--disk "${ds[0]}")
  [ ${#ds[@]} -ge 2 ] && args+=(--diskb "${ds[1]}")
  timeout 600 ./build/x1run --ipl "$D/ipl.rom" --ank8 "$D/ank8.rom" --turbo "${args[@]}" --frames $FR \
    --key 20@2500+8 --key 0D@3500+8 --key 31@4500+8 --key 20@5500+8 --key 0D@7000+8 --key 31@9000+8 </dev/null > "$B/n/$g.txt" 2>&1
}
export -f run_game
export B D FR SRC
cat $B/games.txt | xargs -d '\n' -P 14 -I{} bash -c 'run_game "$@"' _ {}
python3 - <<'PY'
import glob, os, re, collections
B = '/mnt/c/Users/user/AppData/Local/Temp/x1gm1'
gr = []; tx = []
for p in sorted(glob.glob(B + '/n/*.txt')):
    s = open(p, 'rb').read().decode('utf-8', 'replace')
    m = re.search(r'gram0 B/R/G=(\d+)/(\d+)/(\d+)', s); pc = re.search(r'pcg=(\d+)', s)
    g = sum(int(x) for x in m.groups()) if m else 0
    ok = g > 0 or (pc and int(pc.group(1)) > 0)
    n = os.path.basename(p)[:-4]
    (gr if ok else tx).append(n)
print('게임 그래픽 도달', len(gr), ' 여전히 텍스트', len(tx))
open(B + '/still.txt', 'w').write('\n'.join(tx))
PY
echo ALLDONE
