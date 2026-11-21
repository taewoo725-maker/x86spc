#!/bin/bash
# X1·X1 turbo ROM 카드 프런트엔드 시험 (WSL): 꽂기 → ini 저장 → 다른 기종으로 갔다 오면 다시 꽂힘 → 다시 켜도 ini 에서 꽂힘 → 다른 기종에는 안 꽂힘
cd /mnt/h/SPC-1000/x86spc1000 || exit 1
make build/fehost 2>&1 | grep -i " error"
T=/tmp/cartchk; rm -rf $T; R=$T/root; mkdir -p $R/Machines $R/Storage\ Device/ROMS
for M in SPC-1000 SPC-1500 X1 X1turbo; do ln -s $PWD/machines/$M $R/Machines/$M; done
head -c 70000 /dev/urandom > "$R/Storage Device/ROMS/card.rom"
ok=1; chk() { if [ "$2" != "$3" ]; then echo "FAIL $1: [$2] != [$3]"; ok=0; fi; }
printf "[State]\nMachine=X1turbo\nLanguage=ko\nResume=0\n" > $R/x86spc.ini
# ini 는 처음 한 번만 만들고, 이후에는 Machine 줄만 바꿈 (CartPath 가 실행 사이에 남아야 함). 설정 저장은 2초 타이머라 TAIL 을 넉넉히
run() { sed -i "s/^Machine=.*/Machine=$1/" $R/x86spc.ini; ROOT=$R MACHINE=$1 W=1280 H=800 START=1 TAIL=400 ./build/fehost 2>&1 | grep -E "^CART:"; }
P='0:\Storage Device\ROMS\card.rom'
# 1) X1 turbo 에서 꽂기 → 경로가 보이고 ini 에 CartPath
export FECART="$P" FECART_F=20 CARTINFO_F=40
out=$(run X1turbo); chk "꽂기" "$out" "CART: [$P]"
grep -q "CartPath=" $R/x86spc.ini && echo "ini 에 CartPath 있음" || { echo "FAIL ini 에 CartPath 없음"; ok=0; }
unset FECART FECART_F
# 2) 다시 켜기(ini 만): 자동으로 꽂힘
out=$(CARTINFO_F=40 run X1turbo); chk "재시작 복원" "$out" "CART: [$P]"
# 3) 다른 기종(SPC-1000)에서는 안 꽂힘 + 그 뒤 ini 의 CartPath 는 유지
out=$(CARTINFO_F=40 run SPC-1000); chk "SPC-1000" "$out" "CART: []"
grep -q "CartPath=" $R/x86spc.ini && echo "SPC-1000 을 거친 뒤에도 CartPath 유지" || { echo "FAIL CartPath 사라짐"; ok=0; }
# 4) 기종 전환 X1turbo → SPC-1000 → (ini) X1turbo : 전환 도중 떼였다가 돌아오면 다시 꽂힘
out=$(FEACT="mach:SPC-1000" FEACT_F=45 FEACT2="mach:X1turbo" FEACT2_F=90 CARTINFO_F=150 run X1turbo); chk "기종 갔다 옴" "$out" "CART: [$P]"
# 5) 일반 X1 에서는 메뉴에서 숨기고 꽂지도 않음 (ROM 카드는 X1 turbo 만): 꽂으라고 해도 안 꽂힘, CartPath 는 그대로
out=$(FECART="$P" FECART_F=20 CARTINFO_F=40 run X1); chk "일반 X1" "$out" "CART: []"
grep -q "CartPath=" $R/x86spc.ini && echo "일반 X1 을 거친 뒤에도 CartPath 유지" || { echo "FAIL 일반 X1 에서 CartPath 사라짐"; ok=0; }
[ $ok = 1 ] && echo "cartcheck: ok" || echo "cartcheck: FAIL"
