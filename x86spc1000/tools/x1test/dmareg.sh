#!/bin/bash
# 전체 299 게임 turbo(turbo IPL, 디스크 A 부팅디스크 + B) 일괄: 고치기 전 x1run(OLD) 과 새 x1run 을 같은 조건으로 돌려 그래픽 도달 비교
#   OLD 만들기: 고친 줄을 잠깐 빼고 빌드한 바이너리를 OLD 에 복사 (MKOLD=1 로 이 스크립트가 직접 함)
SRC='/mnt/c/Users/user/AppData/Local/Temp/x1g'
OLD='/mnt/c/Users/user/AppData/Local/Temp/x1run_old2'
B=/mnt/c/Users/user/AppData/Local/Temp/x1dr
FR="${FR:-9000}"
cd /mnt/h/SPC-1000/x86spc1000 || exit 1
if [ -n "$MKOLD" ]; then
  cp src/x1.c $B.x1c.bak 2>/dev/null || { mkdir -p $(dirname $B); cp src/x1.c $B.x1c.bak; }
  grep -v 'case 0xAB: d->int_en = 1\|case 0xAF: d->int_en = 0' $B.x1c.bak > src/x1.c
  make build/x1run 2>&1 | grep -iE " error"; cp build/x1run $OLD
  cp $B.x1c.bak src/x1.c; make build/x1run 2>&1 | grep -iE " error"
fi
rm -rf $B; mkdir -p $B/o $B/n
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
echo "games: $(wc -l < $B/cmds.txt)"
run_game() {
  g="$1"; a="$2"; b="$3"
  args=(--disk "$a"); [ -n "$b" ] && args+=(--diskb "$b")
  for v in o n; do
    if [ $v = o ]; then bin="$OLD"; else bin=./build/x1run; fi
    timeout 600 $bin --ipl machines/X1turbo/ipl.rom --ank8 machines/X1turbo/ank8.rom --ank16 machines/X1turbo/ank16.rom --kanji machines/X1turbo --turbo "${args[@]}" --frames $FR \
      --key 20@3500+8 --key 0D@4500+8 --key 31@5500+8 --key 20@6500+8 </dev/null > "$B/$v/$g.txt" 2>&1
  done
}
export -f run_game
export B FR OLD
tr '\n' '\0' < $B/cmds.txt | xargs -0 -P ${PAR:-8} -I{} bash -c 'IFS=$'"'"'\t'"'"' read -r g a b <<< "{}"; run_game "$g" "$a" "$b"'
python3 - <<'PY'
import glob, os, re
B = '/mnt/c/Users/user/AppData/Local/Temp/x1dr'
def cls(p):
    s = open(p, 'rb').read().decode('utf-8', 'replace')
    ok = False
    for m in re.finditer(r'gram[01] B/R/G=(\d+)/(\d+)/(\d+)', s):
        if sum(int(x) for x in m.groups()) > 0: ok = True
    pc = re.search(r'pcg=(\d+)', s)
    return ok or bool(pc and int(pc.group(1)) > 0)
reg, imp, both, none = [], [], 0, 0
for p in sorted(glob.glob(B + '/o/*.txt')):
    n = os.path.basename(p)
    o, nw = cls(p), cls(B + '/n/' + n)
    if o and not nw: reg.append(n[:-4])
    elif nw and not o: imp.append(n[:-4])
    elif o: both += 1
    else: none += 1
print('graphic both', both, ' neither', none, ' regressed', len(reg), ' improved', len(imp))
print('REGRESSED:', ' '.join(reg))
print('IMPROVED:', ' '.join(imp))
PY
echo ALLDONE
