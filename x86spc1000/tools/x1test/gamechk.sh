#!/bin/bash
# 사용: gamechk.sh 게임1 게임2 ...  (WSL) — turbo 로 부팅 디스크(A)+다른 디스크(B) 를 넣고 FR(기본 9000) 프레임 뒤 화면을 Temp\x1o\chk_<게임>.png 로 저장하고 한 장 몽타주(chk_all.png)도 만듦
# 환경변수: FR 프레임, MODEL=X1 이면 일반 X1(turbo IPL 없이)
cd /mnt/h/SPC-1000/x86spc1000 || exit 1
O=/mnt/c/Users/user/AppData/Local/Temp/x1o; mkdir -p $O; [ -n "$OUT" ] && O=$O/$OUT; mkdir -p $O
S=/mnt/c/Users/user/AppData/Local/Temp/x1g
FR="${FR:-9000}"
python3 - "$@" <<'PY'
import os, struct, subprocess, sys
from PIL import Image
S = '/mnt/c/Users/user/AppData/Local/Temp/x1g'
O = '/mnt/c/Users/user/AppData/Local/Temp/x1o' + ('/' + os.environ['OUT'] if os.environ.get('OUT') else '')
FR = os.environ.get('FR', '9000')
MODEL = os.environ.get('MODEL', 'X1turbo')
KEYS = os.environ.get('KEYS', '').split()
def boot(f):
    try:
        if f.lower().endswith('.2d'): return open(f, 'rb').read(1)[0]
        b = open(f, 'rb').read(0x2c0)
        o = struct.unpack('<I', b[0x20:0x24])[0]
        return open(f, 'rb').read(o + 17)[o + 16]
    except Exception: return None
ims = []
for g in sys.argv[1:]:
    fs = []
    for r, _, ff in os.walk(os.path.join(S, g)):
        for f in ff:
            if f.lower().endswith(('.d88', '.2d')): fs.append(os.path.join(r, f))
    fs.sort()
    bs = [f for f in fs if boot(f) == 1]
    a = bs[0] if bs else (fs[0] if fs else None)
    if not a: print(g, 'no disk'); continue
    rest = [f for f in fs if f != a]
    cmd = ['./build/x1run', '--ipl', 'machines/%s/ipl.rom' % MODEL, '--ank8', 'machines/%s/ank8.rom' % MODEL, '--ank16', 'machines/%s/ank16.rom' % MODEL, '--disk', a]
    if MODEL == 'X1turbo': cmd += ['--turbo', '--kanji', 'machines/X1turbo']
    if rest: cmd += ['--diskb', rest[0]]
    for k in KEYS: cmd += ['--key', k]
    cmd += os.environ.get('XOPT', '').split()
    ppm = '%s/chk_%s.ppm' % (O, g)
    cmd += ['--frames', FR, '--ppm', ppm]
    out = subprocess.run(cmd, capture_output=True, text=True, timeout=600).stdout
    st = [l for l in out.splitlines() if l.startswith('vram nonzero')]
    print(g, os.path.basename(a), '|', st[0][:110] if st else '')
    try:
        im = Image.open(ppm); im.save('%s/chk_%s.png' % (O, g)); ims.append((g, im.resize((320, 200))))
    except Exception as e: print('  ppm?', e)
if ims:
    W = Image.new('RGB', (320 * 3, 200 * ((len(ims) + 2) // 3)))
    for i, (g, im) in enumerate(ims): W.paste(im, ((i % 3) * 320, (i // 3) * 200))
    W.save(O + '/chk_all.png')
PY
