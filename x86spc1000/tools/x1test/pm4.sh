cd /mnt/h/SPC-1000/x86spc1000
D="/mnt/c/Users/user/AppData/Local/Temp/x1g/powermj/power mahjong_a.d88"
O=/mnt/c/Users/user/AppData/Local/Temp/x1o
./build/x1run --ipl machines/X1turbo/ipl.rom --ank8 machines/X1turbo/ank8.rom --ank16 machines/X1turbo/ank16.rom --kanji machines/X1turbo --turbo --disk "$D" --frames 6000 --key 46@800+3 --key 30@1200+3 --key 30@1600+3 --shots 700,1500,2000,3000,5000 --ppm $O/p.ppm >/dev/null 2>&1
python3 - <<'PY'
from PIL import Image
import glob
O='/mnt/c/Users/user/AppData/Local/Temp/x1o/'
fs=sorted(glob.glob(O+'p.ppm.*.ppm'))
ims=[Image.open(f).resize((320,200)) for f in fs]
W=Image.new('RGB',(320*3,200*2))
for i,im in enumerate(ims): W.paste(im,((i%3)*320,(i//3)*200))
W.save(O+'pm4.png'); print(fs)
PY
