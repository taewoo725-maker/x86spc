cd /mnt/h/SPC-1000/x86spc1000
D="/mnt/c/Users/user/AppData/Local/Temp/x1g/scruiser/star cruiser_a.d88"
Bd="/mnt/c/Users/user/AppData/Local/Temp/x1g/scruiser/star cruiser_b.d88"
O=/mnt/c/Users/user/AppData/Local/Temp/x1o
./build/x1run --ipl machines/X1turbo/ipl.rom --ank8 machines/X1turbo/ank8.rom --ank16 machines/X1turbo/ank16.rom --kanji machines/X1turbo --turbo --disk "$D" --diskb "$Bd" --frames 1700 --io 3000000 --iofrom 0 --iohi 0F-0F > $O/sc5.txt 2>&1
grep -a "^  io" $O/sc5.txt | awk '{f=$0; sub(/.*f=/,"",f); sub(/ .*/,"",f); if (f+0>=1322) print}' | head -${N:-70} | cut -c1-70
