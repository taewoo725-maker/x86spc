#!/usr/bin/env python3
# 만든이: KimTaeWoo
# x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE)
"""kernel/lang.h 에서 어디에서도 쓰지 않는 문자열(StrId) 을 enum 과 표에서 같이 지운다. 사용법: prune_lang.py [--dry]"""
import glob
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
P = os.path.join(ROOT, 'kernel', 'lang.h')
s = open(P, encoding='utf-8', newline='').read()
nl = '\r\n' if '\r\n' in s else '\n'

e0 = s.index('typedef enum {')
e1 = s.index('} StrId;')
enum_body = s[e0 + len('typedef enum {'):e1]
t0 = s.index('static const char *const lang_ko[S_COUNT] = {')
t1 = s.index('};', t0)
tab_body = s[t0 + len('static const char *const lang_ko[S_COUNT] = {'):t1]

# enum 항목 (주석 제외)
eb = re.sub(r'/\*.*?\*/', '', enum_body, flags=re.S)
ids = [x.strip() for x in eb.replace('\n', ' ').split(',') if x.strip()]
assert ids[-1] == 'S_COUNT', ids[-3:]
ids = ids[:-1]

# 표 항목: 문자열 하나씩 (이어 붙인 문자열은 한 항목)
STR = r'"(?:[^"\\]|\\.)*"'
tb = re.sub(r'/\*.*?\*/', lambda m: ' ', tab_body, flags=re.S)
entries = re.findall(r'(?:%s\s*)+' % STR, tb)
print('enum', len(ids), 'table', len(entries))
assert len(ids) == len(entries), 'count mismatch'

# 쓰임 찾기
others = ''
for pat in ('kernel/*.c', 'kernel/*.inc', 'kernel/*.h', 'uefi/*.c', 'src/*.c', 'tests/*.c'):
    for f in glob.glob(os.path.join(ROOT, pat)):
        if os.path.abspath(f) == os.path.abspath(P):
            continue
        others += open(f, encoding='utf-8', errors='replace').read() + '\n'
used = set(re.findall(r'\bS_[A-Z0-9_]+\b', others))
keep = [i for i, n in enumerate(ids) if n in used]
print('keep', len(keep), 'drop', len(ids) - len(keep))
if '--dry' in sys.argv:
    sys.exit(0)

head = s[:e0]
mid = s[e1 + len('} StrId;'):t0]
tail = s[t1 + 2:]
out_enum = 'typedef enum {' + nl
line = '   '
for i in keep:
    item = ' ' + ids[i] + ','
    if len(line) + len(item) > 150:
        out_enum += line + nl
        line = '   '
    line += item
out_enum += line + nl + '    S_COUNT' + nl + '} StrId;'
out_tab = 'static const char *const lang_ko[S_COUNT] = {' + nl
for i in keep:
    out_tab += '    ' + ' '.join(re.findall(STR, entries[i])) + ',' + nl
out_tab += '};'
open(P, 'w', encoding='utf-8', newline='').write(head + out_enum + mid + out_tab + tail)
