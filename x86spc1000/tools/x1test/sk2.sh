cd /mnt/h/SPC-1000/x86spc1000
D=/mnt/c/Users/user/AppData/Local/Temp/x1g/skugyokd/shin9_1.d88
for F in 15000 30000; do
echo "== $F"
./build/x1run --ipl machines/X1turbo/ipl.rom --ank8 machines/X1turbo/ank8.rom --ank16 machines/X1turbo/ank16.rom --kanji machines/X1turbo --turbo --disk $D --frames $F --key 46@800+3 --key 30@1200+3 --key 30@1600+3 --pcsample 5000 2>&1 | grep -E "pc=|PC|^pal|^vram|^dma|^crtc|fdc" | tail -14
done
