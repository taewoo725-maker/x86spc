cd /mnt/h/SPC-1000/x86spc1000
D="/mnt/c/Users/user/AppData/Local/Temp/x1g/scruiser/star cruiser_a.d88"
for BIN in ./build/x1run /mnt/c/Users/user/AppData/Local/Temp/x1run_old2; do
for F in 4600 6000 7000 8000 9000; do
 echo -n "$(basename $BIN) F=$F: "
 $BIN --ipl machines/X1turbo/ipl.rom --ank8 machines/X1turbo/ank8.rom --ank16 machines/X1turbo/ank16.rom --kanji machines/X1turbo --turbo --disk "$D" --diskb "/mnt/c/Users/user/AppData/Local/Temp/x1g/scruiser/star cruiser_b.d88" --frames $F --key 20@3500+8 --key 0D@4500+8 --key 31@5500+8 --key 20@6500+8 2>&1 | grep -a -E "^frames|^vram" | tr '\n' ' ' | sed 's/ram_bank=[0-9]* //; s/timing.*//; s/vram nonzero: //; s/im=2 //; s/key_vec=[0-9A-F]* ctc_vec=[0-9A-F]* //' | cut -c1-210
 echo
done; done
