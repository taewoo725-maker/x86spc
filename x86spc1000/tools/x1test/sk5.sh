cd /mnt/h/SPC-1000/x86spc1000
D=/mnt/c/Users/user/AppData/Local/Temp/x1g/skugyokd/shin9_1.d88
./build/x1run --ipl machines/X1turbo/ipl.rom --ank8 machines/X1turbo/ank8.rom --ank16 machines/X1turbo/ank16.rom --kanji machines/X1turbo --turbo --disk $D --frames 700 --io 4000 --iofrom 0 --iohi 1F-1F > /mnt/c/Users/user/AppData/Local/Temp/x1o/sk5.txt 2>&1
grep -a "io [WR] 1F8" /mnt/c/Users/user/AppData/Local/Temp/x1o/sk5.txt | tail -${N:-50} | cut -c1-80
