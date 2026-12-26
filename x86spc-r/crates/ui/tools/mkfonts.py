#!/usr/bin/env python3
# made in Kim.T.W.
"""X86MSX 의 화면 글꼴(rust/crates/shell/data/uifont/*.uifz = u32 푼 길이 + zlib)을 풀어 usb/fonts/*.uif 로, 글꼴 라이선스도 함께.
원본 저장소는 읽기만 한다. 사용: python -I crates/ui/tools/mkfonts.py [NEWmsx 저장소] [커밋]"""
import os
import struct
import subprocess
import sys
import zlib

REPO = sys.argv[1] if len(sys.argv) > 1 else 'H:/msx/NEWmsx'
REV = sys.argv[2] if len(sys.argv) > 2 else 'cb9bdfa7'
OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', '..', '..', 'usb', 'fonts')
DATA = 'rust/crates/shell/data/uifont/'


def show(path):
    return subprocess.check_output(['git', '-c', 'safe.directory=*', '-C', REPO, 'show', f'{REV}:{path}'])


def put(name, data):
    with open(os.path.join(OUT, name), 'wb') as f:
        f.write(data)
    print(name, len(data))


os.makedirs(OUT, exist_ok=True)
for n in ['ui400', 'ui600', 'ui700', 'mono500']:
    p = show(DATA + n + '.uifz')
    d = zlib.decompress(p[4:])
    assert len(d) == struct.unpack('<I', p[:4])[0] and d[:4] == b'UIF1'
    put(n + '.uif', d)
for n in ['LICENSE-Inter-OFL.txt', 'LICENSE-JetBrainsMono-OFL.txt']:
    put(n, show(DATA + n))
# 한글 글자는 Noto Sans KR 에서 구웠음
with open(os.path.join(REPO, 'X86MSX_USB', 'fonts', 'LICENSE-NotoSansCJK.txt'), 'rb') as f:
    put('LICENSE-NotoSansCJK.txt', f.read())
