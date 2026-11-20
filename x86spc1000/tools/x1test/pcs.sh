cd /mnt/h/SPC-1000/x86spc1000
# 사용: G=폴더/파일 [GB=폴더/파일B] FR=프레임 STEP=간격 pcs.sh  — turbo 로 돌려 PC 표본
D="/mnt/c/Users/user/AppData/Local/Temp/x1g/$G"
B=""; [ -n "$GB" ] && B="--diskb /mnt/c/Users/user/AppData/Local/Temp/x1g/$GB"
./build/x1run --ipl machines/X1turbo/ipl.rom --ank8 machines/X1turbo/ank8.rom --ank16 machines/X1turbo/ank16.rom --kanji machines/X1turbo --turbo --disk "$D" $B --frames ${FR:-6000} --pcsample ${STEP:-500} 2>&1 | grep -a "^PC@\|^frames\|^dma\|^pal\|^vram" | sed 's/ram_bank=[0-9]* //' | tr '\n' ';' | sed 's/;/;\n/g' | cut -c1-220
