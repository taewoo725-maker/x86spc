#!/usr/bin/env python3
# 만든이: KimTaeWoo
# mk_shimh.py - shim.asm 을 pasmo 로 조립해 shim_data.h (바이트 배열 + 레이블 번지)를 만든다 (msx2spc.exe 용, 0.13.9)
#   사용: mk_shimh.py [pasmo경로]
import os, sys, subprocess
HERE = os.path.dirname(os.path.abspath(__file__))
asm = sys.argv[1] if len(sys.argv) > 1 else os.environ.get('PASMO', r'H:\공용\도구\pasmo\pasmo.exe')
out = os.path.join(HERE, 'shim.bin')
r = subprocess.run([asm, '-d', '--bin', os.path.join(HERE, 'shim.asm'), out], check=True, capture_output=True, text=True)
labs = {}
for ln in (r.stdout + r.stderr).splitlines():
    p = ln.split()
    if len(p) == 3 and p[1] == 'label' and len(p[0]) == 5 and p[0].endswith(':'): labs[p[2]] = int(p[0][:4], 16)
d = open(out, 'rb').read()
assert len(d) == 0x600
with open(os.path.join(HERE, 'shim_data.h'), 'w', encoding='utf-8') as f:
    f.write('/* mk_shimh.py 가 만든 파일 - 고치지 말 것 (shim.asm 을 고치고 다시 만들기) */\n')
    for k in ('UPLOAD', 'START2', 'EIPATCH', 'STREG', 'STSP', 'STPC', 'STVDP', 'STPSG'):
        f.write('#define SH_%s 0x%04X\n' % (k, labs[k]))
    f.write('static const unsigned char SHIM[0x600] = {\n')
    for i in range(0, len(d), 16): f.write('    ' + ', '.join('0x%02X' % b for b in d[i:i + 16]) + ',\n')
    f.write('};\n')
print('shim_data.h', len(d), 'bytes')
