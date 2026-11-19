#!/bin/bash
# turbo IPL(32KB) 필요 게임: ipl.x1t + 키 F,0,0 → 그래픽 도달 여부
D='/mnt/c/Users/user/Desktop/X1'
SRC='/mnt/c/Users/user/AppData/Local/Temp/x1g'
B=/mnt/c/Users/user/AppData/Local/Temp/x1tg
FR="${FR:-16000}"
rm -rf $B; mkdir -p $B/n
cd /mnt/h/SPC-1000/x86spc1000
python3 - <<'PY' > $B/cmds.txt
import os, struct
S = '/mnt/c/Users/user/AppData/Local/Temp/x1g'
def boot(f):
    try:
        b = open(f, 'rb').read(0x4000)
        if f.lower().endswith('.2d'): return b[0]
        o = struct.unpack('<I', b[0x20:0x24])[0]
        return open(f, 'rb').read(o + 17)[o + 16]
    except Exception: return None
for g in "arctic aressha csoldier jesus lupin makaifuk powermj sangoku2a tankent2 uedabgm1 uedabgm2 valis worldgl2 x1tdemo xdos ishinara nobuseng sangoku2 suikoden produce".split():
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
  timeout 600 ./build/x1run --ipl "$D/ipl.x1t" --ank8 "$D/ank8.rom" --turbo "${args[@]}" --frames $FR \
    --key 46@800+3 --key 30@1200+3 --key 30@1600+3 --key 20@5000+8 --key 0D@7000+8 --key 31@9000+8 --key 20@11000+8 </dev/null > "$B/n/$g.txt" 2>&1
}
export -f run_game
export B D FR
tr '\n' '\0' < $B/cmds.txt | xargs -0 -P 14 -I{} bash -c 'IFS=$'"'"'\t'"'"' read -r g a b <<< "{}"; run_game "$g" "$a" "$b"'
python3 - <<'PY'
import glob, os, re
B = '/mnt/c/Users/user/AppData/Local/Temp/x1tg'
for p in sorted(glob.glob(B + '/n/*.txt')):
    s = open(p, 'rb').read().decode('utf-8', 'replace')
    m = re.search(r'gram0 B/R/G=(\d+)/(\d+)/(\d+)', s); pc = re.search(r'pcg=(\d+)', s)
    g = sum(int(x) for x in m.groups()) if m else 0
    ok = g > 0 or (pc and int(pc.group(1)) > 0)
    i = s.find('---- text'); lines = [l.strip() for l in s[i:].split('\n')[1:] if l.strip()]
    first = re.sub(r'\s+', ' ', lines[0])[:34] if lines else '(blank)'
    rb = re.search(r'ram_bank=(\w+)', s)
    print(('GFX ' if ok else 'txt '), os.path.basename(p)[:-4].ljust(10), rb.group(1) if rb else '?', first)
PY
echo ALLDONE
