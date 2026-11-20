cd /mnt/h/SPC-1000/x86spc1000
D="/mnt/c/Users/user/AppData/Local/Temp/x1g/scruiser/star cruiser_a.d88"
Bd="/mnt/c/Users/user/AppData/Local/Temp/x1g/scruiser/star cruiser_b.d88"
O=/mnt/c/Users/user/AppData/Local/Temp/x1o
BIN=${BIN:-./build/x1run}
$BIN --ipl machines/X1turbo/ipl.rom --ank8 machines/X1turbo/ank8.rom --ank16 machines/X1turbo/ank16.rom --kanji machines/X1turbo --turbo --disk "$D" --diskb "$Bd" --frames ${FR:-4600} --io 20000 --iofrom 0 --iohi 1F-1F > $O/sc3.txt 2>&1
grep -a "io [WR] 1F8" $O/sc3.txt | awk '{print $4, $5, $6}' | tr '\n' ' ' | fold -w 200 | head -${N:-12}
echo; grep -a -c "io" $O/sc3.txt
