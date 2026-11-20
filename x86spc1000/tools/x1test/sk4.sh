cd /mnt/h/SPC-1000/x86spc1000
# 사용: G=폴더/파일.d88 FR=프레임 SHOTS=a,b,c sk4.sh — turbo 로 돌려 그 프레임들의 화면을 몽타주(Temp\x1o\sk4.png)
G=${G:-skugyokd/shin9_1.d88}
D="/mnt/c/Users/user/AppData/Local/Temp/x1g/$G"
O=/mnt/c/Users/user/AppData/Local/Temp/x1o
rm -f $O/s.ppm.*.ppm
./build/x1run --ipl machines/X1turbo/ipl.rom --ank8 machines/X1turbo/ank8.rom --ank16 machines/X1turbo/ank16.rom --kanji machines/X1turbo --turbo --disk "$D" --frames ${FR:-12000} --shots ${SHOTS:-1000,2000,3000,4000,5000,6000,7000,8000,9000,10000,11000,12000} --ppm $O/s.ppm >/dev/null 2>&1
python3 - <<'PY'
from PIL import Image
import glob
O = '/mnt/c/Users/user/AppData/Local/Temp/x1o/'
fs = sorted(glob.glob(O + 's.ppm.*.ppm'), key=lambda f: int(f.split('.')[-2]))
ims = [Image.open(f).resize((320, 200)) for f in fs]
W = Image.new('RGB', (320 * 4, 200 * ((len(ims) + 3) // 4)))
for i, im in enumerate(ims): W.paste(im, ((i % 4) * 320, (i // 4) * 200))
W.save(O + 'sk4.png'); print([f.split('.')[-2] for f in fs])
PY
