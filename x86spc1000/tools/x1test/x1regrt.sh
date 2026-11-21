#!/bin/bash
# X1 turbo 게임 회귀 시험: 32 KB turbo IPL + 한자 ROM, 게임 폴더마다 첫 디스크 = A·둘째 = B, 부팅 키 F,0,0 → 기준 커밋과 지금 x1run 의
# 최종 화면(ppm)·덤프를 바이트 단위로 견줌. 달라진 게임은 "R15(조이스틱 2) 읽기 한 줄만 뺀" 변형으로 다시 돌려 원인을 확인.
# 사용: x1regrt.sh [기준커밋] [프레임수]   (WSL). x1regr.sh 를 먼저 돌려 두면 기준 빌드·압축 푼 디스크를 재사용.
BASE="${1:-c838871}"; FR="${2:-12000}"
REPO=/mnt/h/SPC-1000
ROM="$REPO/x86spc1000/machines/X1turbo"
W="${W:-/mnt/c/Users/Kimtaewoo/AppData/Local/Temp/x1regr}"
T=$W/turbo
mkdir -p $W/g $T
cd $REPO || exit 1
if [ ! -x $W/old/x86spc1000/build/x1run ]; then
  rm -rf $W/old; mkdir -p $W/old
  git archive "$BASE" x86spc1000 | tar -x -C $W/old
  ( cd $W/old/x86spc1000 && make build/x1run 2>&1 | grep -E ' error|\*\*\*' )
fi
OLD=$W/old/x86spc1000/build/x1run
( cd $REPO/x86spc1000 && make build/x1run 2>&1 | grep -E ' error|\*\*\*' )
NEW=$REPO/x86spc1000/build/x1run
if [ ! -f $W/g/.done ]; then echo "먼저 x1regr.sh 로 디스크를 풀어 두세요"; exit 1; fi
ls "$W/g" > $T/games.txt
# R15 변형 빌드
rm -rf $W/var; mkdir -p $W/var
cp -r $REPO/x86spc1000/src $REPO/x86spc1000/host $W/var/
sed -i '/if (r == 15) return/d' $W/var/src/x1.c
( cd $W/var && cc -O2 -std=c11 -Isrc -o x1run_var src/z80.c src/x1.c src/x1vid.c src/psg.c host/x1_headless.c 2>&1 | grep -E ' error' )
VAR=$W/var/x1run_var
rm -rf $T/o $T/n $T/v; mkdir -p $T/o $T/n $T/v
run_game() {
  g="$1"; v="$2"
  case $v in o) bin="$OLD";; n) bin="$NEW";; v) bin="$VAR";; esac
  mapfile -t ds < <(find "$W/g/$g" -type f \( -iname "*.d88" -o -iname "*.2d" \) | sort)
  [ ${#ds[@]} -ge 1 ] || exit 0
  args=(--disk "${ds[0]}"); [ ${#ds[@]} -ge 2 ] && args+=(--diskb "${ds[1]}")
  timeout 400 $bin --ipl "$ROM/ipl.rom" --ank8 "$ROM/ank8.rom" --ank16 "$ROM/ank16.rom" --kanji "$ROM" --turbo "${args[@]}" --frames $FR \
    --key 46@800+3 --key 30@1200+3 --key 30@1600+3 --key 20@5000+8 --key 0D@7000+8 --key 31@9000+8 --ppm "$T/$v/$g.ppm" </dev/null > "$T/$v/$g.txt" 2>&1
}
export -f run_game
export W T OLD NEW VAR ROM FR
echo "== 실행: 게임 $(wc -l < $T/games.txt)개 x (기준·지금), $FR 프레임"
( while read g; do echo "$g o"; echo "$g n"; done < $T/games.txt ) | xargs -d '\n' -P 18 -I{} bash -c 'set -- {}; run_game "$1" "$2"'
python3 - "$T" <<'PY' > $T/difflist.txt
import sys, glob, os
T = sys.argv[1]
for p in sorted(glob.glob(T + '/o/*.txt')):
    n = os.path.basename(p)[:-4]
    def rd(d, e):
        f = '%s/%s/%s.%s' % (T, d, n, e)
        return open(f, 'rb').read() if os.path.exists(f) else b''
    if rd('o', 'txt') != rd('n', 'txt') or rd('o', 'ppm') != rd('n', 'ppm'): print(n)
PY
echo "기준과 다른 게임: $(wc -l < $T/difflist.txt)"
echo "== 달라진 게임을 R15 한 줄을 뺀 변형으로 재시험"
( while read g; do echo "$g v"; done < $T/difflist.txt ) | xargs -d '\n' -P 18 -I{} bash -c 'set -- {}; run_game "$1" "$2"'
python3 - "$T" <<'PY'
import sys, os, re, glob
T = sys.argv[1]
names = [l.strip() for l in open(T + '/difflist.txt') if l.strip()]
total = len(open(T + '/games.txt').read().split())
def rd(d, n, e):
    f = '%s/%s/%s.%s' % (T, d, n, e)
    return open(f, 'rb').read() if os.path.exists(f) else b''
same_after = [n for n in names if rd('v', n, 'txt') == rd('o', n, 'txt') and rd('v', n, 'ppm') == rd('o', n, 'ppm')]
left = [n for n in names if n not in same_after]
def gfx(n, d):
    s = rd(d, n, 'txt').decode('utf-8', 'replace')
    m = re.search(r'gram0 B/R/G=(\d+)/(\d+)/(\d+)', s); p = re.search(r'pcg=(\d+)', s)
    g = sum(int(x) for x in m.groups()) if m else 0
    return g > 0 or (p is not None and int(p.group(1)) > 0)
print('게임 %d개: 기준과 완전히 같음 %d, 다름 %d' % (total, total - len(names), len(names)))
print('다른 %d개 중 R15 줄을 빼면 기준과 같아짐 %d, 그래도 다름 %d' % (len(names), len(same_after), len(left)))
for n in left:
    print('  그래도 다름: %-24s 그래픽(기준→지금) %s→%s' % (n[:24], gfx(n, 'o'), gfx(n, 'n')))
lost = [n for n in names if gfx(n, 'o') and not gfx(n, 'n')]
print('그래픽 도달이 사라진 게임:', lost if lost else '없음')
PY
echo ALLDONE
