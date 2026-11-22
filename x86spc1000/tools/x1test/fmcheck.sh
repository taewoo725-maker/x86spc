#!/bin/bash
# X1 turbo FM 음원 보드 켜기/끄기 프런트엔드 시험 (WSL): 기본 꽂힘 → 메뉴 동작(fmtoggle)으로 끔 → ini FmBoard=0 → 다시 켜도 끈 채 → 다시 켬. 일반 X1 에서는 동작 없음
cd /mnt/h/SPC-1000/x86spc1000 || exit 1
make build/fehost 2>&1 | grep -i " error"
T=/tmp/fmchk; rm -rf $T; R=$T/root; mkdir -p $R/Machines
for M in SPC-1000 SPC-1500 X1 X1turbo; do ln -s $PWD/machines/$M $R/Machines/$M; done
printf "[State]\nMachine=X1turbo\nLanguage=ko\nResume=0\n" > $R/x86spc.ini
ok=1; chk() { if [ "$2" != "$3" ]; then echo "FAIL $1: [$2] != [$3]"; ok=0; fi; }
run() { sed -i "s/^Machine=.*/Machine=$1/" $R/x86spc.ini; ROOT=$R MACHINE=$1 W=1280 H=800 START=1 TAIL=400 ./build/fehost 2>&1 | grep -E "^FM:"; }
export FMINFO_F=40
chk "기본" "$(run X1turbo)" "FM: 1"
chk "끄기" "$(FEACT=fmtoggle FEACT_F=20 run X1turbo)" "FM: 0"
grep -q "FmBoard=0" $R/x86spc.ini && echo "ini 에 FmBoard=0" || { echo "FAIL ini 에 FmBoard=0 없음"; ok=0; }
chk "다시 시작해도 끈 채" "$(run X1turbo)" "FM: 0"
chk "다른 기종 갔다 와도 끈 채" "$(FEACT=mach:SPC-1000 FEACT_F=20 FEACT2=mach:X1turbo FEACT2_F=60 FMINFO_F=120 run X1turbo)" "FM: 0"
chk "다시 켜기" "$(FEACT=fmtoggle FEACT_F=20 run X1turbo)" "FM: 1"
grep -q "FmBoard=1" $R/x86spc.ini && echo "ini 에 FmBoard=1" || { echo "FAIL ini 에 FmBoard=1 없음"; ok=0; }
# 일반 X1: FM 없음, 메뉴 동작도 없음 (ini 의 FmBoard 는 그대로 1)
chk "일반 X1" "$(FEACT=fmtoggle FEACT_F=20 run X1)" "FM: 0"
grep -q "FmBoard=1" $R/x86spc.ini && echo "일반 X1 에서 토글해도 FmBoard=1 그대로" || { echo "FAIL 일반 X1 에서 FmBoard 가 바뀜"; ok=0; }
[ $ok = 1 ] && echo "fmcheck: ok" || echo "fmcheck: FAIL"
