#!/bin/bash
# X1 게임 회귀 시험: 기준 커밋(BASE)과 지금 소스의 x1run 을 같은 디스크·같은 조건으로 돌려 최종 화면(ppm)·덤프 글을 견줌.
# 코어는 결정적이므로 의도하지 않은 변화는 곧 차이로 나옴.  사용: x1regr.sh [기준커밋] [프레임수]   (WSL, 이 저장소 안에서)
BASE="${1:-c838871}"; FR="${2:-7000}"
REPO=/mnt/h/SPC-1000
SRCZ="$REPO/spc자료/x1_flop"
ROM="$REPO/x86spc1000/machines/X1"
W="${W:-/mnt/c/Users/Kimtaewoo/AppData/Local/Temp/x1regr}"
mkdir -p $W/g $W/o $W/n
cd $REPO || exit 1

echo "== 기준 x1run 빌드 ($BASE)"
rm -rf $W/old; mkdir -p $W/old
git archive "$BASE" x86spc1000 | tar -x -C $W/old
( cd $W/old/x86spc1000 && make build/x1run 2>&1 | grep -E ' error|\*\*\*' )
OLD=$W/old/x86spc1000/build/x1run
echo "== 지금 x1run 빌드"
( cd $REPO/x86spc1000 && make build/x1run 2>&1 | grep -E ' error|\*\*\*' )
NEW=$REPO/x86spc1000/build/x1run
ls -l $OLD $NEW | awk '{print $5, $9}'

echo "== 디스크 풀기"
if [ ! -f $W/g/.done ]; then
python3 - "$SRCZ" "$W/g" <<'PY'
import sys, os, zipfile, glob
src, dst = sys.argv[1], sys.argv[2]
for z in sorted(glob.glob(src + '/*.zip')):
    name = os.path.splitext(os.path.basename(z))[0]
    try:
        with zipfile.ZipFile(z) as zf:
            for i in zf.infolist():
                if i.is_dir() or not i.filename.lower().endswith(('.d88', '.2d')): continue
                out = os.path.join(dst, name, os.path.basename(i.filename))
                os.makedirs(os.path.dirname(out), exist_ok=True)
                open(out, 'wb').write(zf.read(i))
    except Exception as e:
        print('zip 실패', z, e)
PY
touch $W/g/.done
fi
find $W/g -type f \( -iname "*.d88" -o -iname "*.2d" \) | sort > $W/list.txt
echo "disks: $(wc -l < $W/list.txt)"

rm -rf $W/o $W/n; mkdir -p $W/o $W/n
run_one() {
  f="$1"
  key=$(echo "$f" | sed "s#$W/g/##; s#[/ ()]#_#g")
  for v in o n; do
    if [ $v = o ]; then bin="$OLD"; else bin="$NEW"; fi
    timeout 300 $bin --ipl "$ROM/ipl.rom" --ank8 "$ROM/ank8.rom" --disk "$f" --frames $FR \
      --key 20@2500+8 --key 0D@3500+8 --key 31@4500+8 --key 20@5500+8 --ppm "$W/$v/$key.ppm" </dev/null > "$W/$v/$key.txt" 2>&1
  done
}
export -f run_one
export W OLD NEW ROM FR
echo "== 실행 ($FR 프레임, 병렬 18)"
cat $W/list.txt | xargs -d '\n' -P 18 -I{} bash -c 'run_one "$@"' _ {}
echo "== 비교"
python3 - "$W" <<'PY'
import sys, glob, os, hashlib
W = sys.argv[1]
same = diff_txt = diff_ppm = missing = 0
bad = []
for p in sorted(glob.glob(W + '/o/*.txt')):
    n = os.path.basename(p)[:-4]
    q = W + '/n/' + n
    if not os.path.exists(q + '.txt'): missing += 1; bad.append((n, 'missing')); continue
    a, b = open(p, 'rb').read(), open(q + '.txt', 'rb').read()
    pa = open(W + '/o/' + n + '.ppm', 'rb').read() if os.path.exists(W + '/o/' + n + '.ppm') else b''
    pb = open(q + '.ppm', 'rb').read() if os.path.exists(q + '.ppm') else b''
    t, g = a != b, pa != pb
    if not t and not g: same += 1
    else:
        if t: diff_txt += 1
        if g: diff_ppm += 1
        bad.append((n, ('덤프 ' if t else '') + ('화면' if g else '')))
print('총', same + len(bad), ' 완전히 같음', same, ' 덤프 다름', diff_txt, ' 화면 다름', diff_ppm, ' 빠짐', missing)
for n, w in bad[:80]: print('  ', w, n)
PY
echo ALLDONE
