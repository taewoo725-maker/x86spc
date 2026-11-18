#!/usr/bin/env python3
# 만든이: KimTaeWoo
# x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE)
"""X1 → SPC-1500 변환기의 패치 규칙 엔진. 게임마다 코드를 고치지 않고 "서명(바이트 열) → 바꿀 바이트" 규칙으로 고친다.

규칙 파일(JSON, 목록):
  [ {"name": "수직 귀선 대기", "sig": "01 01 1A .. .. .. ED 78 CB 57", "repl": "?? ?? ?? ?? ?? ?? ?? ?? CB 7F",
     "note": "설명(선택)", "max": 0 } , ... ]
  sig  : 16진수 바이트들을 공백으로 나눔. ".." 또는 "??" = 아무 값.
  repl : sig 와 같은 길이. "??" 는 원래 바이트를 그대로 둠. (길이가 다르면 거부)
  max  : 한 디스크에서 최대 몇 곳까지 고칠지 (0 = 제한 없음)
  group: (선택) 같은 이름 묶음으로 로그에 합쳐 보임
규칙은 디스크 이미지의 섹터마다 (섹터 경계를 넘는 서명은 못 찾음) 적용된다.
규칙을 찾는 자리(뒤에 나온 것이 앞의 같은 이름을 덮지는 않고 모두 적용): ① 변환기에 들어 있는 기본 규칙 ② 변환기 옆 x1rules/*.json ③ 원본 파일 옆 '<파일이름>.x1rules.json'
"""
import glob
import json
import os
import sys


def parse_hex(s):
    out = []
    for tok in s.replace(',', ' ').split():
        out.append(None if tok in ('..', '??') else int(tok, 16))
    return out


class Rule:
    def __init__(self, d, src='기본'):
        self.name = d.get('name', '(이름 없음)')
        self.sig = parse_hex(d['sig'])
        self.repl = parse_hex(d['repl'])
        self.note = d.get('note', '')
        self.max = int(d.get('max', 0))
        self.src = src
        if not self.sig or len(self.sig) != len(self.repl):
            raise ValueError('규칙 "%s": sig 와 repl 의 길이가 다릅니다' % self.name)
        if all(b is None for b in self.repl):
            raise ValueError('규칙 "%s": repl 이 전부 ?? 입니다' % self.name)


def load_file(path, src):
    with open(path, encoding='utf-8') as f:
        data = json.load(f)
    return [Rule(d, src) for d in data]


def find_rules(disk_path, tools_dir):
    """사용자 규칙 파일들을 읽는다. 오류가 있는 파일은 (규칙 없이, 오류 문구) 로 돌려준다"""
    rules, errs = [], []
    dirs = [tools_dir]
    if getattr(sys, 'frozen', False):                    # exe 로 묶였으면 exe 옆의 x1rules 폴더도 찾음
        dirs.append(os.path.dirname(os.path.abspath(sys.executable)))
    cands = []
    for dd in dirs:
        cands += sorted(glob.glob(os.path.join(dd, 'x1rules', '*.json')))
    if disk_path:
        cands.append(disk_path + '.x1rules.json')
        cands.append(os.path.splitext(disk_path)[0] + '.x1rules.json')
    seen = set()
    for p in cands:
        if p in seen or not os.path.exists(p):
            continue
        seen.add(p)
        try:
            rules += load_file(p, os.path.basename(p))
        except Exception as e:      # noqa: BLE001
            errs.append('규칙 파일 %s 를 읽지 못함: %s' % (os.path.basename(p), e))
    return rules, errs


def match_at(buf, sig, pos):
    for k, s in enumerate(sig):
        if s is not None and buf[pos + k] != s:
            return False
    return True


def apply(d, sectors, rules, log):
    """d(bytearray) 의 sectors({키: (위치, 길이)}) 마다 규칙을 적용. 규칙별 고친 곳 수를 로그에 남기고 총수를 돌려준다"""
    total = 0
    for rule in rules:
        n = 0
        for key, (off, ln) in sectors.items():
            buf = bytes(d[off:off + ln])
            i = 0
            while i <= ln - len(rule.sig):
                if rule.max and n >= rule.max:
                    break
                if match_at(buf, rule.sig, i):
                    for k, r in enumerate(rule.repl):
                        if r is not None:
                            d[off + i + k] = r
                    n += 1
                    i += len(rule.sig)
                else:
                    i += 1
        if n:
            log.append('규칙 [%s] %s: %d 곳%s' % (rule.src, rule.name, n, (' — ' + rule.note) if rule.note else ''))
            total += n
    return total


# 남은 X1 전용 접근을 찾는 서명 (고쳐지지 않은 곳을 알려 주기 위함)
SCAN = [
    ('MB8877 플로피 포트(0FF8~0FFC)', parse_hex('01 F8 0F'), '플로피 읽기·쓰기 루틴이 아직 X1 용 — 라이브러리 교체 서명이 안 맞았거나 다른 판'),
    ('MB8877 플로피 포트(0FF9)', parse_hex('01 F9 0F'), ''),
    ('MB8877 플로피 포트(0FFB)', parse_hex('01 FB 0F'), ''),
    ('MB8877 플로피 포트(0FFC)', parse_hex('01 FC 0F'), ''),
    ('보조 CPU 키보드 명령(LD A,E6 / OUT (C),A)', parse_hex('3E E6 ED 79'), 'X1 키 입력(E6)이 SPC-1500 키 행렬을 읽도록 고쳐야 함'),
    ('보조 CPU 키보드 명령(LD A,E4)', parse_hex('3E E4 ED 79'), ''),
    ('보조 CPU 응답 대기(1A01 bit5)', parse_hex('01 01 1A ED 78 CB 6F'), ''),
    ('보조 CPU 응답 대기(1A01 bit6)', parse_hex('01 01 1A ED 78 CB 77'), ''),
    ('수직 귀선 대기(1A01 bit2)', parse_hex('01 01 1A ED 78 CB 57'), 'SPC-1500 은 bit7'),
    ('모든 포트 지우기(LD BC,4000 … OUT)', parse_hex('01 00 40 AF 0B ED 79'), '1D/1E(ROM/RAM 선택)·08/0C(FDC) 까지 0 을 씀'),
    ('IM 2 설정(IM 2 = ED 5E)', parse_hex('ED 5E'), 'IM 2 표가 SPC-1500 IRQ(버스 FF) 벡터와 맞는지 확인'),
    ('RAM/ROM 전환 쓰기(LD BC,1D00 / 1E00)', parse_hex('01 00 1D'), ''),
]


def scan(d, sectors, log):
    """고친 뒤에도 남은 X1 전용 접근을 로그로 보고한다 (게임 코드를 더 고쳐야 하는 곳의 단서)"""
    found = []
    for name, sig, note in SCAN:
        cnt = 0
        for key, (off, ln) in sectors.items():
            buf = bytes(d[off:off + ln])
            i = buf.find(bytes(sig)) if None not in sig else -1
            while i >= 0:
                cnt += 1
                i = buf.find(bytes(sig), i + 1)
        if cnt:
            found.append((name, cnt, note))
    if found:
        log.append('--- 변환 뒤에도 남은 X1 전용 접근 (게임이 안 돌면 규칙을 추가할 곳) ---')
        for name, cnt, note in found:
            log.append('  %s: %d 곳%s' % (name, cnt, (' — ' + note) if note else ''))
    return found
