# 구운 두 장(title_rgb.png, title_mask.png)을 타이틀이 읽는 한 장(RGBA, A = 모니터 화면 자리)으로 묶는다
# 쓰는 법: python join.py <구운 폴더> <room.png>
import sys
from PIL import Image
d, out = sys.argv[1], sys.argv[2]
rgb = Image.open(d + "/title_rgb.png").convert("RGB")
mask = Image.open(d + "/title_mask.png").convert("L")
assert rgb.size == mask.size == (1920, 1080), rgb.size
rgb.putalpha(mask)
rgb.save(out, optimize=True)
print("wrote", out, rgb.size)
