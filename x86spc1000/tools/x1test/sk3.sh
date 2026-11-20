cd /mnt/h/SPC-1000/x86spc1000
D=/mnt/c/Users/user/AppData/Local/Temp/x1g/skugyokd/shin9_1.d88
./build/x1run --ipl machines/X1turbo/ipl.rom --ank8 machines/X1turbo/ank8.rom --ank16 machines/X1turbo/ank16.rom --kanji machines/X1turbo --turbo --disk $D --frames 1200 --dump 480:60 > /tmp/sk3.txt 2>&1
grep -a -v "^ *$" /tmp/sk3.txt | tail -12
