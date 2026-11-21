#!/bin/bash
# SPC-1000·SPC-1500 카세트 게임 회귀 시험: 기준 커밋과 지금 소스의 시험기(spctape·spc15run)를 같은 테이프·같은 입력으로 돌려
# 최종 화면(텍스트 덤프·ppm)·상태 글을 바이트 단위로 견줌. 코어가 결정적이라 의도하지 않은 변화는 곧 차이.
# 사용: spcregr.sh [기준커밋]   (WSL)
BASE="${1:-c838871}"
REPO=/mnt/h/SPC-1000
R1000="$REPO/x86spc1000/machines/SPC-1000"
R1500="$REPO/x86spc1000/machines/SPC-1500"
W="${W:-/mnt/c/Users/Kimtaewoo/AppData/Local/Temp/spcregr}"
mkdir -p $W/t1000 $W/t1500
cd $REPO || exit 1
if [ ! -x $W/old/x86spc1000/build/spctape ]; then
  rm -rf $W/old; mkdir -p $W/old
  git archive "$BASE" x86spc1000 | tar -x -C $W/old
  ( cd $W/old/x86spc1000 && make build/spctape build/spc15run 2>&1 | grep -E ' error|\*\*\*' )
fi
( cd $REPO/x86spc1000 && make build/spctape build/spc15run 2>&1 | grep -E ' error|\*\*\*' )
OLDT=$W/old/x86spc1000/build/spctape; NEWT=$REPO/x86spc1000/build/spctape
OLD15=$W/old/x86spc1000/build/spc15run; NEW15=$REPO/x86spc1000/build/spc15run
if [ ! -f $W/.done ]; then
python3 - "$REPO/spc자료" "$W" <<'PY'
import sys, os, zipfile, glob
src, dst = sys.argv[1], sys.argv[2]
for sub, out in (('spc1000_cass', 't1000'), ('spc1500_cass', 't1500')):
    for z in sorted(glob.glob(src + '/' + sub + '/*.zip')):
        name = os.path.splitext(os.path.basename(z))[0]
        try:
            with zipfile.ZipFile(z) as zf:
                for i in zf.infolist():
                    if i.is_dir() or not i.filename.lower().endswith(('.tap', '.cas')): continue
                    o = os.path.join(dst, out, name + '__' + os.path.basename(i.filename))
                    open(o, 'wb').write(zf.read(i))
        except Exception as e:
            print('zip 실패', z, e)
PY
touch $W/.done
fi
ls $W/t1000 > $W/list1000.txt; ls $W/t1500 > $W/list1500.txt
echo "SPC-1000 테이프 $(wc -l < $W/list1000.txt)개, SPC-1500 테이프 $(wc -l < $W/list1500.txt)개"
rm -rf $W/o $W/n; mkdir -p $W/o $W/n
run_one() {
  kind="$1"; name="$2"; v="$3"
  if [ $kind = 1000 ]; then
    [ $v = o ] && bin=$OLDT || bin=$NEWT
    timeout 600 $bin --rom "$R1000/spcall.rom" --font "$R1000/MC6847.ROM" --in "$W/t1000/$name" --cmd $'LOAD\n' --extra 600 --cmd2 $'RUN\n' --extra2 1500 --max 30000 \
      --ppm "$W/$v/1000_$name.ppm" </dev/null > "$W/$v/1000_$name.txt" 2>&1
  else
    [ $v = o ] && bin=$OLD15 || bin=$NEW15
    timeout 600 $bin --dir "$R1500" --tapein "$W/t1500/$name" --frames 15000 --press 4:6@400 --typeat 1200 --type $'load\n' --hash \
      --ppm "$W/$v/1500_$name.ppm" </dev/null > "$W/$v/1500_$name.txt" 2>&1
  fi
}
export -f run_one
export W OLDT NEWT OLD15 NEW15 R1000 R1500
# 이름에 공백·괄호가 있는 테이프가 있으므로 널 문자로 나눠 인자 세 개씩 안전하게 넘김
( while IFS= read -r n; do printf '%s\0%s\0%s\0' 1000 "$n" o; printf '%s\0%s\0%s\0' 1000 "$n" n; done < $W/list1000.txt
  while IFS= read -r n; do printf '%s\0%s\0%s\0' 1500 "$n" o; printf '%s\0%s\0%s\0' 1500 "$n" n; done < $W/list1500.txt ) | xargs -0 -n3 -P 18 bash -c 'run_one "$0" "$1" "$2"'
python3 - "$W" <<'PY'
import sys, glob, os, re
W = sys.argv[1]
def rd(d, n, e):
    f = '%s/%s/%s.%s' % (W, d, n, e)
    return open(f, 'rb').read() if os.path.exists(f) else b''
tot = {'1000': 0, '1500': 0}; bad = []
loaded = {'1000': 0, '1500': 0}
errs = 0
for p in sorted(glob.glob(W + '/o/*.txt')):
    n = os.path.basename(p)[:-4]; kind = n[:4]
    tot[kind] += 1
    norm = lambda s: b'\n'.join(l for l in s.split(b'\n') if not l.startswith(b'wrote '))   # 출력 파일 경로 줄(o/ ↔ n/)은 비교에서 뺌
    a, b = norm(rd('o', n, 'txt')), norm(rd('n', n, 'txt'))
    if b'cannot open' in a or b'usage' in a.lower(): errs += 1
    if kind == '1000':
        m = re.search(rb'tape op finished at frame (-?\d+)', a)
        if m and int(m.group(1)) >= 0: loaded[kind] += 1
    elif b'Bytes free' in a: loaded[kind] += 1
    if a != b or rd('o', n, 'ppm') != rd('n', n, 'ppm'): bad.append(n)
listed = {k: len(open('%s/list%s.txt' % (W, k), encoding='utf-8', errors='replace').read().splitlines()) for k in ('1000', '1500')}
print('목록 SPC-1000 %d개·SPC-1500 %d개 중 실제로 돈 것 %d개·%d개' % (listed['1000'], listed['1500'], tot['1000'], tot['1500']))
print('SPC-1000 %d개 (테이프를 끝까지 읽은 것 %d), SPC-1500 %d개 (BASIC 까지 간 것 %d), 오류 출력 %d' % (tot['1000'], loaded['1000'], tot['1500'], loaded['1500'], errs))
print('기준과 다른 것: %d' % len(bad))
for n in bad[:40]: print('  다름', n)
PY
echo ALLDONE
