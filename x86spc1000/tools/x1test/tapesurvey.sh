#!/bin/bash
# 카세트(.tap) 일괄 (WSL): spc자료/x1_cass 의 zip 을 풀어 일반 X1 IPL 로 C 키 → 로딩 → 그래픽 도달 여부 분류. 결과 Temp\x1c\summary.txt
FR="${FR:-60000}"
Z=/mnt/h/SPC-1000/spc자료/x1_cass
B=/mnt/c/Users/user/AppData/Local/Temp/x1c
cd /mnt/h/SPC-1000/x86spc1000 || exit 1
D=machines/X1
rm -rf $B/o; mkdir -p $B/t $B/o
for z in "$Z"/*.zip; do n=$(basename "$z" .zip); [ -d "$B/t/$n" ] || (mkdir -p "$B/t/$n" && unzip -q -o "$z" -d "$B/t/$n"); done
find "$B/t" -type f -iname "*.tap" | sort > $B/list.txt
echo "taps: $(wc -l < $B/list.txt)"
run_one() {
  f="$1"; key=$(echo "$f" | sed "s#.*/t/##; s#[/ ()]#_#g")
  timeout 600 ./build/x1run --ipl machines/X1/ipl.rom --ank8 machines/X1/ank8.rom --tape "$f" --frames $FR \
    --key 43@800+3 --key 35@2500+3 --key 35@4000+3 --key 20@6000+3 </dev/null > "$B/o/$key.txt" 2>&1
}
export -f run_one; export B FR
cat $B/list.txt | xargs -d '\n' -P ${PAR:-10} -I{} bash -c 'run_one "$@"' _ {}
python3 - <<'PY'
import glob, os, re
B = '/mnt/c/Users/user/AppData/Local/Temp/x1c'
rows = []
for p in sorted(glob.glob(B + '/o/*.txt')):
    s = open(p, 'rb').read().decode('utf-8', 'replace')
    ok = any(sum(map(int, m.groups())) > 0 for m in re.finditer(r'gram[01] B/R/G=(\d+)/(\d+)/(\d+)', s))
    pc = re.search(r'pcg=(\d+)', s)
    ok = ok or bool(pc and int(pc.group(1)) > 0)
    t = s.split('---- text', 1)[-1]
    msg = ' | '.join(x.strip() for x in t.split('\n')[1:12] if x.strip())[:70]
    rows.append((os.path.basename(p)[:-4], 'G' if ok else '-', msg))
with open(B + '/summary.txt', 'w') as f:
    for r in rows: f.write('%s\t%s\t%s\n' % r)
print('graphic', sum(1 for r in rows if r[1] == 'G'), 'of', len(rows))
PY
echo ALLDONE
