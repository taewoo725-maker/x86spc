cd /mnt/h/SPC-1000/x86spc1000
D="/mnt/c/Users/user/AppData/Local/Temp/x1g/scruiser/star cruiser_a.d88"
Bd="/mnt/c/Users/user/AppData/Local/Temp/x1g/scruiser/star cruiser_b.d88"
./build/x1run --ipl machines/X1turbo/ipl.rom --ank8 machines/X1turbo/ank8.rom --ank16 machines/X1turbo/ank16.rom --kanji machines/X1turbo --turbo --disk "$D" --diskb "$Bd" --frames ${FR:-1195} --dump ${DUMP:-300:60} 2>&1 | grep -a -E "^[0-9A-F]{4}:"
