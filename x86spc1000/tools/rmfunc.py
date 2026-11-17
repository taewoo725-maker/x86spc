#!/usr/bin/env python3
# 만든이: KimTaeWoo
# x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE)
"""최상위 함수 정의를 이름으로 지운다 (정리 도우미). 사용법: rmfunc.py 파일 이름 [이름...]"""
import re
import sys

path = sys.argv[1]
s = open(path, encoding='utf-8', newline='').read()
for name in sys.argv[2:]:
    m = re.search(r'^(?:static\s+)?(?:inline\s+)?[A-Za-z_][\w \*]*?\b%s\([^;{]*\)\s*(\{|\n\{)' % re.escape(name), s, flags=re.M)
    if not m:
        print('not found', name)
        continue
    st = m.start()
    i = s.index('{', m.start(1) if m.group(1) == '{' else m.start(1) + 1)
    depth = 0
    j = i
    while True:
        c = s[j]
        if c == '{':
            depth += 1
        elif c == '}':
            depth -= 1
            if depth == 0:
                break
        j += 1
    e = s.index('\n', j) + 1
    s = s[:st] + s[e:]
    print('removed', name)
open(path, 'w', encoding='utf-8', newline='').write(s)
