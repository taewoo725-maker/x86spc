cd /mnt/h/SPC-1000/x86spc1000
D="/mnt/c/Users/user/AppData/Local/Temp/x1g/scruiser/star cruiser_a.d88"
Bd="/mnt/c/Users/user/AppData/Local/Temp/x1g/scruiser/star cruiser_b.d88"
for BIN in ./build/x1run /mnt/c/Users/user/AppData/Local/Temp/x1run_old2; do
echo "== $(basename $BIN)"
$BIN --ipl machines/X1turbo/ipl.rom --ank8 machines/X1turbo/ank8.rom --ank16 machines/X1turbo/ank16.rom --kanji machines/X1turbo --turbo --disk "$D" --diskb "$Bd" --frames 1400 --pcsample 10 2>&1 | grep -a "^PC@1[12]" | sed 's/ram_bank=[0-9]* //' | tr '\n' ';'
echo
done
