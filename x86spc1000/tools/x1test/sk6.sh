cd /mnt/h/SPC-1000/x86spc1000
G=${G:-skugyokd/shin9_1.d88}
D="/mnt/c/Users/user/AppData/Local/Temp/x1g/$G"
O=/mnt/c/Users/user/AppData/Local/Temp/x1o
./build/x1run --ipl machines/X1turbo/ipl.rom --ank8 machines/X1turbo/ank8.rom --ank16 machines/X1turbo/ank16.rom --kanji machines/X1turbo --turbo --disk "$D" --frames ${FR:-3200} --io 3000000 --iofrom 0 --iohi 1F-1F > $O/sk6.txt 2>&1
grep -a "io W 1FD0\|io W 1FE0" $O/sk6.txt | awk '{print $3,$4,$6}' | uniq -c | head -${N:-60}
