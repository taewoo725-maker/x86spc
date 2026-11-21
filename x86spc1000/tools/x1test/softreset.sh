#!/bin/bash
# 소프트 리셋 시험 (WSL): 기종마다 RAM 한 바이트(9000h)에 표식을 쓰고 리셋한 뒤 그 값이 남는지 봄.
#   X1·X1 turbo: 소프트 리셋 = CPU 만 리셋(RAM 유지) → 5A 가 남아야 함, 하드 리셋 = 전원 껐다 켜기 → 00 이어야 함
#   SPC-1000·1500: 소프트 리셋 = 처음부터 (이 시험은 결과만 보임)
cd /mnt/h/SPC-1000/x86spc1000 || exit 1
make build/fehost 2>&1 | grep -i " error"
for MACH in X1 X1turbo SPC-1000 SPC-1500; do
  for ACT in softreset hardreset; do
    T=/tmp/sr_$MACH_$ACT; rm -rf $T; R=$T/root
    mkdir -p $R/Machines
    ln -s $PWD/machines/$MACH $R/Machines/$MACH
    printf "[State]\nMachine=$MACH\nLanguage=ko\n" > $R/x86spc.ini
    out=$(FEPOKE=9000:5A@100 FEPEEK=9000@130 FEACT=$ACT FEACT_F=110 ROOT=$R MACHINE=$MACH W=1280 H=800 START=1 TAIL=200 ./build/fehost 2>&1 | grep -E '^PEEK')
    echo "$MACH $ACT: $out"
    out2=$(FEPOKE=9000:5A@100 FEPEEK=9000@300 FEACT=$ACT FEACT_F=110 ROOT=$R MACHINE=$MACH W=1280 H=800 START=1 TAIL=400 ./build/fehost 2>&1 | grep -E '^PEEK')
    echo "$MACH $ACT (나중): $out2"
  done
done
