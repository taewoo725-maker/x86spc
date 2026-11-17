#!/usr/bin/env python3
# 만든이: KimTaeWoo
# x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE)
"""쓰이지 않는 static 함수·변수 지우기 (정리 단계용 도우미).
   kernel/fe.c 를 gcc -O1 로 컴파일해 "defined but not used" 경고를 모아, 그 정의를 지우고 다시 확인하기를 되풀이한다.
   지운 뒤 fehost 가 빌드되지 않으면 그 회차를 되돌리고 멈춘다.
   사용법: python tools/unused_loop.py [최대 회차]"""
import os
import re
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
WSL_ROOT = '/mnt/h/SPC-1000/x86spc1000'


def wsl(cmd):
    return subprocess.run(['wsl', 'bash', '-c', cmd], capture_output=True, text=True, encoding='utf-8', errors='replace')


def warnings():
    cmd = ("cd %s && gcc -std=c11 -Wall -Wextra -D_DEFAULT_SOURCE -O1 -c -o /dev/null -Isrc -Ikernel -Ihost kernel/fe.c 2>&1 "
           "| grep -E \"defined but not used\"" % WSL_ROOT)
    out = wsl(cmd).stdout
    res = []
    for line in out.splitlines():
        m = re.match(r'.*?kernel/([A-Za-z0-9_]+\.(?:c|inc)):(\d+):\d+: warning: .(\w+). defined but not used', line)
        if m:
            res.append((m.group(1), int(m.group(2)), m.group(3)))
    return sorted(set(res))


WARNED = set()


def delete_def(lines, i, name):
    """lines[i] 에서 시작하는 정의를 지운다. 지울 수 없으면 False"""
    l = lines[i]
    if name not in l:
        return False
    st = re.sub(r'\s*/\*.*\*/\s*$', '', l.strip())
    st = re.sub(r'\s*//.*$', '', st)
    if not (st.startswith('static ') or st.startswith('const ') or st.startswith('#define') or st.startswith('MENU(')):
        return False
    if st.startswith('MENU('):
        j = i
        while j < len(lines) and not lines[j].rstrip().endswith(');'):
            j += 1
        if j < len(lines) and j - i < 40:
            del lines[i:j + 1]
            return True
        return False
    # 함수: 다음 줄이 '{' 이거나 같은 줄에 { ... } 로 끝남
    if st.endswith(';') and '(' not in st.split('=')[0]:
        if st.count(',') > 0 and '{' not in st:                # 여러 개 선언: 이름이 전부 경고에 있을 때만
            decl = st[:st.rindex(';')]
            names = set()
            for piece in decl.split(','):
                m = re.search(r'(\w+)\s*(\[[^\]]*\])*\s*(=.*)?$', piece.strip())
                if m:
                    names.add(m.group(1))
            if not names <= WARNED:
                return False
        del lines[i]
        return True
    if '(' in st and st.endswith('}') and st.count('{') == st.count('}'):
        del lines[i]
        return True
    if i + 1 < len(lines) and lines[i + 1].startswith('{'):
        j = i + 1
        while j < len(lines) and not lines[j].startswith('}'):
            j += 1
        if j >= len(lines):
            return False
        del lines[i:j + 1]
        return True
    # 여러 줄 초기화 (static const ... = { ... };)
    if '=' in st and st.endswith('{') or st.endswith(',') or st.endswith('{'):
        j = i
        while j < len(lines) and not lines[j].rstrip().endswith('};'):
            j += 1
        if j < len(lines) and j - i < 80:
            del lines[i:j + 1]
            return True
    return False


def build_ok():
    r = wsl('cd %s && make build/fehost_asan 2>&1 | grep -E " error |undefined reference" | head -3' % WSL_ROOT)
    return not r.stdout.strip(), r.stdout


def main():
    rounds = int(sys.argv[1]) if len(sys.argv) > 1 else 6
    for rd in range(rounds):
        ws = warnings()
        if not ws:
            print('no more warnings')
            return
        WARNED.clear(); WARNED.update(nm for _, _, nm in ws)
        files = {}
        for f, ln, nm in ws:
            files.setdefault(f, []).append((ln, nm))
        saved = {}
        removed = []
        for f, items in files.items():
            p = os.path.join(ROOT, 'kernel', f)
            raw = open(p, encoding='utf-8', newline='').read()
            nl = '\r\n' if '\r\n' in raw else '\n'
            saved[p] = raw
            lines = raw.split(nl)
            for ln, nm in sorted(items, reverse=True):
                if delete_def(lines, ln - 1, nm):
                    removed.append('%s:%s' % (f, nm))
            open(p, 'w', encoding='utf-8', newline='').write(nl.join(lines))
        ok, msg = build_ok()
        print('round', rd + 1, 'removed', len(removed), 'build', 'ok' if ok else 'FAIL')
        if not ok:
            print(msg)
            for p, raw in saved.items():
                open(p, 'w', encoding='utf-8', newline='').write(raw)
            print('reverted')
            return
        if not removed:
            print('nothing removable; remaining:', ws)
            return


if __name__ == '__main__':
    main()
