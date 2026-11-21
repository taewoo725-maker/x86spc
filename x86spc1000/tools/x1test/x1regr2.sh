#!/bin/bash
# x1regr.sh 에서 기준과 다르게 나온 디스크만, "R15(조이스틱 2) 읽기 한 줄만 되돌린" 빌드로 다시 돌려 기준과 견줌.
# 이 변경이 차이의 유일한 원인이면 전부 '같음' 이 나옴.  사용: x1regr2.sh [기준커밋] [프레임수]
BASE="${1:-c838871}"; FR="${2:-7000}"
REPO=/mnt/h/SPC-1000
ROM="$REPO/x86spc1000/machines/X1"
W="${W:-/mnt/c/Users/Kimtaewoo/AppData/Local/Temp/x1regr}"
OLD=$W/old/x86spc1000/build/x1run
cd $REPO || exit 1
python3 - "$W" > $W/difflist.txt <<'PY'
import sys, glob, os
W = sys.argv[1]
for p in sorted(glob.glob(W + '/o/*.txt')):
    n = os.path.basename(p)[:-4]
    q = W + '/n/' + n
    a, b = open(p, 'rb').read(), open(q + '.txt', 'rb').read()
    pa = open(W + '/o/' + n + '.ppm', 'rb').read() if os.path.exists(W + '/o/' + n + '.ppm') else b''
    pb = open(q + '.ppm', 'rb').read() if os.path.exists(q + '.ppm') else b''
    if a != b or pa != pb: print(n)
PY
echo "다른 디스크: $(wc -l < $W/difflist.txt)"
echo "== R15 한 줄을 뺀 변형 빌드"
rm -rf $W/var; mkdir -p $W/var
cp -r $REPO/x86spc1000/src $REPO/x86spc1000/host $W/var/
grep -n 'r == 15' $W/var/src/x1.c
sed -i '/if (r == 15) return/d' $W/var/src/x1.c
grep -c 'r == 15' $W/var/src/x1.c
( cd $W/var && cc -O2 -std=c11 -Isrc -o x1run_var src/z80.c src/x1.c src/x1vid.c src/psg.c host/x1_headless.c 2>&1 | grep -E ' error' )
VAR=$W/var/x1run_var
rm -rf $W/v; mkdir -p $W/v
run_one() {
  n="$1"
  f=$(find $W/g -type f | sed "s#^#&#" | while read x; do k=$(echo "$x" | sed "s#$W/g/##; s#[/ ()]#_#g"); [ "$k" = "$n" ] && echo "$x" && break; done)
  timeout 300 $VAR --ipl "$ROM/ipl.rom" --ank8 "$ROM/ank8.rom" --disk "$f" --frames $FR \
    --key 20@2500+8 --key 0D@3500+8 --key 31@4500+8 --key 20@5500+8 --ppm "$W/v/$n.ppm" </dev/null > "$W/v/$n.txt" 2>&1
}
export -f run_one
export W VAR ROM FR
cat $W/difflist.txt | xargs -d '\n' -P 18 -I{} bash -c 'run_one "$@"' _ {}
python3 - "$W" <<'PY'
import sys, os
W = sys.argv[1]
names = [l.strip() for l in open(W + '/difflist.txt') if l.strip()]
same_old = still = 0
rest = []
for n in names:
    def rd(d, e):
        p = '%s/%s/%s.%s' % (W, d, n, e)
        return open(p, 'rb').read() if os.path.exists(p) else b''
    if rd('v', 'txt') == rd('o', 'txt') and rd('v', 'ppm') == rd('o', 'ppm'): same_old += 1
    else:
        still += 1; rest.append(n)
print('R15 줄을 되돌리면 기준과 같아짐:', same_old, ' 그래도 다름:', still)
for n in rest: print('  그래도 다름', n)
PY
echo ALLDONE
