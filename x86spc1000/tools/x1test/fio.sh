cd /mnt/h/SPC-1000/x86spc1000
# 사용: G=.. [GB=..] F0=시작프레임 N=개수 fio.sh — FDC 포트(0F xx) 입출력 (그 프레임 이후)
D="/mnt/c/Users/user/AppData/Local/Temp/x1g/$G"
B=""; [ -n "$GB" ] && B="--diskb /mnt/c/Users/user/AppData/Local/Temp/x1g/$GB"
O=/mnt/c/Users/user/AppData/Local/Temp/x1o
./build/x1run --ipl machines/X1turbo/ipl.rom --ank8 machines/X1turbo/ank8.rom --turbo --disk "$D" $B --frames $((${F0:-3000}+${W:-60})) --io 5000000 --iofrom 0 --iohi ${IH:-0F-0F} > $O/fio.txt 2>&1
grep -a "^  io" $O/fio.txt | awk -v f0=${F0:-3000} '{f=$0; sub(/.*f=/,"",f); sub(/ .*/,"",f); if (f+0>=f0) print}' | grep -v "${EX:-R 0FF8}" | head -${N:-60} | awk '{print $2,$3,$4,$6}' | tr '\n' ';' | fold -w 200
