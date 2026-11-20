#!/bin/bash
# turbo 게임 299개 중 FM(YM2151, 포트 0700/0701) 에 쓰는 게임 찾기 (WSL). 결과: Temp\x1fm\fm.txt
SRC='/mnt/c/Users/user/AppData/Local/Temp/x1g'
B=/mnt/c/Users/user/AppData/Local/Temp/x1fm
FR="${FR:-7000}"
cd /mnt/h/SPC-1000/x86spc1000 || exit 1
rm -rf $B; mkdir -p $B/o
python3 - <<'PY' > $B/cmds.txt
import os, struct
S = '/mnt/c/Users/user/AppData/Local/Temp/x1g'
def boot(f):
    try:
        if f.lower().endswith('.2d'): return open(f, 'rb').read(1)[0]
        b = open(f, 'rb').read(0x2c0)
        o = struct.unpack('<I', b[0x20:0x24])[0]
        return open(f, 'rb').read(o + 17)[o + 16]
    except Exception: return None
for g in sorted(os.listdir(S)):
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
  timeout 300 ./build/x1run --ipl machines/X1turbo/ipl.rom --ank8 machines/X1turbo/ank8.rom --turbo "${args[@]}" --frames $FR --io 6 --iofrom 0 --iohi 07-07 \
    --key 20@3500+8 --key 0D@4500+8 --key 31@5500+8 </dev/null 2>&1 | grep -a "^  io" | head -6 > "$B/o/$g.txt"
}
export -f run_game
export B FR
tr '\n' '\0' < $B/cmds.txt | xargs -0 -P ${PAR:-10} -I{} bash -c 'IFS=$'"'"'\t'"'"' read -r g a b <<< "{}"; run_game "$g" "$a" "$b"'
cd $B/o && for f in *.txt; do [ -s "$f" ] && echo "${f%.txt}: $(head -2 $f | tr -s ' ' | tr '\n' ';' | cut -c1-120)"; done > $B/fm.txt
wc -l < $B/fm.txt; echo ALLDONE
