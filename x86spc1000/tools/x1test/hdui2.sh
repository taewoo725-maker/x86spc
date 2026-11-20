#!/bin/bash
# 하드 기억 시험 (WSL): 꽂고 ini 저장 → 새 프로세스에서 자동으로 다시 꽂힘 → 사용자가 꺼내면 기억도 지워짐 → 기종 바꿨다 돌아오면 다시 꽂힘
cd /mnt/h/SPC-1000/x86spc1000 || exit 1
make build/fehost 2>&1 | grep -i " error"
T=/mnt/c/Users/user/AppData/Local/Temp/hdui2; rm -rf $T; R=$T/root
mkdir -p $R/Machines "$R/Storage Device/HARDDISK" $R/States
ln -s $PWD/machines/X1turbo $R/Machines/X1turbo
ln -s $PWD/machines/SPC-1000 $R/Machines/SPC-1000
cp assets/hdd/LDHDD_fat16_10MB.hdf "$R/Storage Device/HARDDISK/a.hdf"
printf "[State]\nMachine=X1turbo\nLanguage=ko\n" > $R/x86spc.ini
A='0:\Storage Device\HARDDISK\a.hdf'
run() { ROOT=$R MACHINE=X1turbo W=1280 H=800 TAIL=${TAIL:-120} START=1 ./build/fehost 2>&1 | grep -aE "^HD"; }
echo "== 1) 꽂고 ini 저장"
FEHD="$A" FEHD_F=10 FEACT=inisave FEACT_F=60 HDINFO_F=100 run
grep -a HdPath $R/x86spc.ini
echo "== 2) 새 프로세스: 아무것도 안 꽂았는데 자동 복원?"
HDINFO_F=50 run
echo "== 3) 사용자 꺼내기(hdeject) 뒤 ini"
FEACT=hdeject FEACT_F=20 FEACT2=inisave FEACT2_F=30 HDINFO_F=60 run
grep -a -c HdPath $R/x86spc.ini
echo "== 4) 다시 꽂고 → SPC-1000 → X1turbo 로 돌아오면"
FEHD="$A" FEHD_F=10 FEACT=mach:SPC-1000 FEACT_F=40 FEACT2=mach:X1turbo FEACT2_F=80 HDINFO_F=60 run
HDINFO_F=110 FEHD="$A" FEHD_F=10 FEACT=mach:SPC-1000 FEACT_F=40 FEACT2=mach:X1turbo FEACT2_F=80 run
echo "== 5) X1HdBoot=0 이면 하드를 꽂아도 DIP 가 2D(01) 그대로"
printf "[State]\nMachine=X1turbo\nLanguage=ko\nX1HdBoot=0\n" > $R/x86spc.ini
FEHD="$A" FEHD_F=10 HDINFO_F=60 run
printf "[State]\nMachine=X1turbo\nLanguage=ko\n" > $R/x86spc.ini
FEHD="$A" FEHD_F=10 HDINFO_F=60 run
