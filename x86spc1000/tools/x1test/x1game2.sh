#!/bin/bash
# 85개 남은 게임: 부팅 가능한 디스크(첫 바이트 01)를 A, 나머지 중 첫 번째를 B 로 (turbo, 15000 프레임)
D='/mnt/c/Users/user/Desktop/X1'
SRC='/mnt/c/Users/user/AppData/Local/Temp/x1g'
B=/mnt/c/Users/user/AppData/Local/Temp/x1gm2
FR="${FR:-15000}"
rm -rf $B; mkdir -p $B/n
cd /mnt/h/SPC-1000/x86spc1000
cp /mnt/c/Users/user/AppData/Local/Temp/x1gm1/still.txt $B/games.txt
python3 - <<'PY' > $B/cmds.txt
import os, struct
S = '/mnt/c/Users/user/AppData/Local/Temp/x1g'
def boot(f):
    try:
        b = open(f, 'rb').read(0x4000)
    except Exception:
        return None
    if f.lower().endswith('.2d'): return b[0]
    o = struct.unpack('<I', b[0x20:0x24])[0]
    try:
        return open(f, 'rb').read(o + 17)[o + 16]
    except Exception: return None
for g in open('/mnt/c/Users/user/AppData/Local/Temp/x1gm2/games.txt').read().split('\n'):
    if not g: continue
    files = []
    for r, _, fs in os.walk(os.path.join(S, g)):
        for f in fs:
            if f.lower().endswith(('.d88', '.2d')): files.append(os.path.join(r, f))
    files.sort()
    boots = [f for f in files if boot(f) == 1]
    a = boots[0] if boots else (files[0] if files else None)
    if not a: continue
    rest = [f for f in files if f != a]
    print(g + '\t' + a + '\t' + (rest[0] if rest else ''))
PY
run_game() {
  g="$1"; a="$2"; b="$3"
  args=(--disk "$a"); [ -n "$b" ] && args+=(--diskb "$b")
  timeout 600 ./build/x1run --ipl "$D/ipl.rom" --ank8 "$D/ank8.rom" --turbo "${args[@]}" --frames $FR \
    --key 20@2500+8 --key 0D@3500+8 --key 31@4500+8 --key 20@5500+8 --key 0D@7000+8 --key 31@9000+8 </dev/null > "$B/n/$g.txt" 2>&1
}
export -f run_game
export B D FR
tr '\n' '\0' < $B/cmds.txt | xargs -0 -P 14 -I{} bash -c 'IFS=$'"'"'\t'"'"' read -r g a b <<< "{}"; run_game "$g" "$a" "$b"'
python3 - <<'PY'
import glob, os, re
B = '/mnt/c/Users/user/AppData/Local/Temp/x1gm2'
gr = []; tx = []
for p in sorted(glob.glob(B + '/n/*.txt')):
    s = open(p, 'rb').read().decode('utf-8', 'replace')
    m = re.search(r'gram0 B/R/G=(\d+)/(\d+)/(\d+)', s); pc = re.search(r'pcg=(\d+)', s)
    g = sum(int(x) for x in m.groups()) if m else 0
    ok = g > 0 or (pc and int(pc.group(1)) > 0)
    (gr if ok else tx).append(os.path.basename(p)[:-4])
print('추가 그래픽 도달', len(gr), ':', ' '.join(gr))
print('여전히 텍스트', len(tx))
open(B + '/still.txt', 'w').write('\n'.join(tx))
PY
echo ALLDONE
