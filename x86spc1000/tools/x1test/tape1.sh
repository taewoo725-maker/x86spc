cd /mnt/h/SPC-1000/x86spc1000
# 사용: T=테이프경로(x1c/t 아래 상대) FR=프레임 tape1.sh — 일반 X1 IPL, C 키, 속도 5
F="/mnt/c/Users/user/AppData/Local/Temp/x1c/t/$T"
O=/mnt/c/Users/user/AppData/Local/Temp/x1o
./build/x1run --ipl machines/X1/ipl.rom --ank8 machines/X1/ank8.rom --tape "$F" --frames ${FR:-120000} --key 43@800+3 --key 35@2500+3 --key 35@4000+3 --key 20@6000+3 --ppm $O/tp.ppm --pcsample ${STEP:-20000} 2>&1 | grep -a -v "^ *$" | grep -a -E "^PC@|^frames|^vram|^---|^[ A-Za-z]" | sed 's/ram_bank=[0-9]* //' | head -${N:-30} | cut -c1-110
python3 -c "
from PIL import Image
Image.open('$O/tp.ppm').save('$O/tp.png')" 2>/dev/null
