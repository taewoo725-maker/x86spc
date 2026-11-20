cd /mnt/h/SPC-1000/x86spc1000
D="/mnt/c/Users/user/AppData/Local/Temp/x1g/scruiser/star cruiser_a.d88"
O=/mnt/c/Users/user/AppData/Local/Temp/x1o
BIN=${BIN:-./build/x1run}
$BIN --ipl machines/X1turbo/ipl.rom --ank8 machines/X1turbo/ank8.rom --ank16 machines/X1turbo/ank16.rom --kanji machines/X1turbo --turbo --disk "$D" --frames ${FR:-3000}  --pcsample 500 --key 20@3500+8 --key 0D@4500+8 --key 31@5500+8 --key 20@6500+8 > $O/sc1.txt 2>&1
grep -a "^PC@" $O/sc1.txt | tr '\n' ' '; echo
grep -a "io [WR] 1F8" $O/sc1.txt | tail -${N:-40} | cut -c1-60
