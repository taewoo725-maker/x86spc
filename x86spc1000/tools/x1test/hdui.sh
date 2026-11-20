#!/bin/bash
# 하드 UI 시험 (WSL): 하드 0·1 꽂기 → 상태 저장 → 새 프로세스에서 불러와 경로가 복원되는지, 꺼내기, 기종 상태 이어하기
cd /mnt/h/SPC-1000/x86spc1000 || exit 1
make build/fehost 2>&1 | grep -i " error"
T=/tmp/hdui; rm -rf $T; R=$T/root
mkdir -p $R/Machines "$R/Storage Device/HARDDISK" $R/States
ln -s $PWD/machines/X1turbo $R/Machines/X1turbo
cp assets/hdd/LDHDD_fat16_10MB.hdf "$R/Storage Device/HARDDISK/a.hdf"
cp assets/hdd/LDHDD_fat16_10MB.hdf "$R/Storage Device/HARDDISK/b.hdf"
printf "[State]\nMachine=X1turbo\nLanguage=ko\n" > $R/x86spc.ini
A='0:\Storage Device\HARDDISK\a.hdf'; B='0:\Storage Device\HARDDISK\b.hdf'
echo "== 1) 하드 0·1 꽂고 상태 저장"
FEHD="$A" FEHD1="$B" HDINFO_F=300 FESAVE_F=310 ROOT=$R MACHINE=X1turbo W=1280 H=800 TAIL=320 START=1 ./build/fehost 2>&1 | grep -E "^HD|FAIL|saved|저장" | head
ls $R/States
echo "== 2) 새 프로세스(하드 없음)에서 불러오기"
HDINFO_F=5 FELOAD_F=20 ROOT=$R MACHINE=X1turbo W=1280 H=800 TAIL=60 START=1 ./build/fehost 2>&1 | grep -E "^HD" | head
echo "== 3) 불러온 뒤 경로"
HDINFO_F=50 FELOAD_F=20 ROOT=$R MACHINE=X1turbo W=1280 H=800 TAIL=60 START=1 ./build/fehost 2>&1 | grep -E "^HD" | head
echo "== 4) 불러오고 하드 0 꺼내기"
HDINFO_F=50 FELOAD_F=20 FEACT=hdeject FEACT_F=30 ROOT=$R MACHINE=X1turbo W=1280 H=800 TAIL=60 START=1 ./build/fehost 2>&1 | grep -E "^HD" | head
