#!/bin/bash
set -e
cd /mnt/h/SPC-1000
# 사용법: WSL 에서 tools/pack_release.sh 지난판 새판   (예: 0.6.2 0.6.3)
# 먼저 빌드·make test 통과, 이미지(/tmp/x86spc_새판.img = tools/mkimage.py --no-roms), 커밋·태그(vX.Y.Z) 를 끝내 둘 것.
# 만드는 것: BOOTX64.EFI, img zip, src zip, 기획안·설계서 md, 문서 zip, 변경파일 zip(지난 태그 이후 바뀐 파일만)
P=$1; V=$2
D="X86SPC1000 $V"
rm -rf "$D"; mkdir -p "$D"
cp x86spc1000/build/BOOTX64.EFI "$D/"
cp /tmp/x86spc_$V.img /tmp/X86SPC1000_v$V.img
(cd /tmp && zip -q "/mnt/h/SPC-1000/$D/X86SPC1000_v$V.img.zip" X86SPC1000_v$V.img)
git archive --format=zip -o "$D/X86SPC1000_src_v$V.zip" v$V
cp docs/01_기획안.md "$D/X86SPC1000_기획안_v$V.md"
cp docs/02_설계서.md "$D/X86SPC1000_설계서_v$V.md"
zip -q -r "$D/X86SPC1000_문서_v$V.zip" docs X86SPC1000_진행상황.md
# 변경 파일만 (지난 판 태그 이후)
git -c core.quotepath=off diff --name-only --diff-filter=d v$P v$V > /tmp/chg.txt
git -c core.quotepath=off diff --name-only --diff-filter=D v$P v$V > /tmp/del.txt
rm -rf /tmp/full /tmp/chg; mkdir -p /tmp/full /tmp/chg
git archive v$V | tar -x -C /tmp/full
while IFS= read -r f; do mkdir -p "/tmp/chg/$(dirname "$f")"; cp "/tmp/full/$f" "/tmp/chg/$f"; done < /tmp/chg.txt
if [ -s /tmp/del.txt ]; then cp /tmp/del.txt /tmp/chg/삭제된파일.txt; fi
cp /tmp/chg.txt /tmp/chg/변경된파일목록.txt
(cd /tmp/chg && zip -q -r "/mnt/h/SPC-1000/$D/X86SPC1000_변경파일_v$V.zip" .)
echo "changed: $(wc -l < /tmp/chg.txt) deleted: $(wc -l < /tmp/del.txt)"
unzip -l "/mnt/h/SPC-1000/$D/X86SPC1000_변경파일_v$V.zip" | tail -12
ls -la "$D"
