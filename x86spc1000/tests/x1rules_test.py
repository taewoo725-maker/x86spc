#!/usr/bin/env python3
# 만든이: KimTaeWoo
# x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE)
"""tools/x1rules.py 시험: 서명 맞추기·와일드카드·?? 유지·최대 횟수·잘못된 규칙 거부·남은 X1 접근 보고"""
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'tools'))
import x1rules as R  # noqa: E402

fails = 0


def check(cond, msg):
    global fails
    print(('ok   ' if cond else 'FAIL ') + msg)
    if not cond:
        fails += 1


d = bytearray(b'\x00' * 8 + bytes.fromhex('01 01 1A ED 78 CB 57') + b'\x00' * 3 + bytes.fromhex('01 01 1A ED 78 CB 57') + b'\x00' * 8)
secs = {(0, 1): (0, len(d))}
log = []
n = R.apply(d, secs, [R.Rule({'name': 'v', 'sig': '01 01 1A ED 78 CB 57', 'repl': '?? ?? ?? ?? ?? CB 7F'})], log)
check(n == 2 and d[8 + 6] == 0x7F and d[8 + 5] == 0xCB and d[8] == 0x01, 'wildcard keep + patch both sites')

d2 = bytearray(bytes.fromhex('AA .. BB'.replace('..', '11')) * 3)
n = R.apply(d2, {(0, 1): (0, len(d2))}, [R.Rule({'name': 'm', 'sig': 'AA .. BB', 'repl': 'CC ?? ??', 'max': 2})], [])
check(n == 2 and d2.count(0xCC) == 2, 'max limits the number of patches')

for bad, why in (({'name': 'x', 'sig': '01 02', 'repl': '01'}, 'length mismatch'), ({'name': 'y', 'sig': '01', 'repl': '??'}, 'all-wildcard repl')):
    try:
        R.Rule(bad)
        check(False, 'reject ' + why)
    except ValueError:
        check(True, 'reject ' + why)

d3 = bytearray(bytes.fromhex('01 F8 0F 3E E6 ED 79'))
lg = []
R.scan(d3, {(0, 1): (0, len(d3))}, lg)
check(any('MB8877' in x for x in lg) and any('E6' in x for x in lg), 'scan reports leftover X1-only access')

print('PASS: x1rules (5 checks)' if not fails else 'FAIL: %d' % fails)
sys.exit(1 if fails else 0)
