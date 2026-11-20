#!/bin/bash
# 전체 디스크 게임 일괄: 예전 x1run(x1run_old) 과 새 x1run 을 같은 조건으로 돌려 "그래픽 화면 도달" 여부 비교
D='/mnt/c/Users/user/Desktop/X1'
SRC='/mnt/c/Users/user/AppData/Local/Temp/x1g'
OLD='/mnt/c/Users/user/AppData/Local/Temp/x1run_old'
B=/mnt/c/Users/user/AppData/Local/Temp/x1reg
FR="${FR:-7000}"
rm -rf $B; mkdir -p $B/o $B/n
cd /mnt/h/SPC-1000/x86spc1000
find "$SRC" -type f \( -iname "*.d88" -o -iname "*.2d" \) | sort > $B/list.txt
echo "disks: $(wc -l < $B/list.txt)"
run_one() {
  f="$1"
  key=$(echo "$f" | sed "s#$SRC/##; s#[/ ()]#_#g")
  for v in o n; do
    if [ $v = o ]; then bin="$OLD"; else bin=./build/x1run; fi
    timeout 300 $bin --ipl "$D/ipl.rom" --ank8 "$D/ank8.rom" --disk "$f" --frames $FR \
      --key 20@2500+8 --key 0D@3500+8 --key 31@4500+8 --key 20@5500+8 </dev/null > "$B/$v/$key.txt" 2>&1
  done
}
export -f run_one
export B D FR SRC OLD
cat $B/list.txt | xargs -d '\n' -P 14 -I{} bash -c 'run_one "$@"' _ {}
python3 - <<'PY'
import glob, os, re
B = "/mnt/c/Users/user/AppData/Local/Temp/x1reg"
def cls(p):
    s = open(p, 'rb').read().decode('utf-8', 'replace')
    m = re.search(r'gram0 B/R/G=(\d+)/(\d+)/(\d+).*?', s)
    pc = re.search(r'pcg=(\d+)', s)
    g = sum(int(x) for x in m.groups()) if m else 0
    return (g > 0) or (pc and int(pc.group(1)) > 0)
reg, imp, both, none = [], [], 0, 0
for p in sorted(glob.glob(B + '/o/*.txt')):
    n = os.path.basename(p)
    o, nw = cls(p), cls(B + '/n/' + n)
    if o and not nw: reg.append(n)
    elif nw and not o: imp.append(n)
    elif o: both += 1
    else: none += 1
print('graphic both', both, ' neither', none, ' regressed', len(reg), ' improved', len(imp))
print('REGRESSED:', *reg, sep='\n  ')
print('IMPROVED:', *imp, sep='\n  ')
PY
echo ALLDONE
