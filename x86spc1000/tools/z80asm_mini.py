#!/usr/bin/env python3
# 만든이: KimTaeWoo
# x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE)
"""아주 작은 Z80 어셈블러 (tools/x1cpm2spc1500.py 용). 필요한 명령만 지원한다.
   사용: asm(원본 텍스트, 시작 주소, 바깥 기호 {이름: 주소}) -> (바이트열, 기호표)
   줄 모양:  [라벨:] 명령  ; 주석     DB 값,값,...    DW 값,...    DS 개수[,채움]    ORG 주소(선택)
   값 = 10진수 / 0x16진수 / nnH 16진수 / 'c' 글자 / 기호 / 기호+상수"""
import re

R8 = {'B': 0, 'C': 1, 'D': 2, 'E': 3, 'H': 4, 'L': 5, '(HL)': 6, 'A': 7}
R16 = {'BC': 0, 'DE': 1, 'HL': 2, 'SP': 3}
R16PP = {'BC': 0, 'DE': 1, 'HL': 2, 'AF': 3}
CC = {'NZ': 0, 'Z': 1, 'NC': 2, 'C': 3, 'PO': 4, 'PE': 5, 'P': 6, 'M': 7}
ALU = {'ADD': 0, 'ADC': 1, 'SUB': 2, 'SBC': 3, 'AND': 4, 'XOR': 5, 'OR': 6, 'CP': 7}
SIMPLE = {'NOP': [0x00], 'RLCA': [0x07], 'RRCA': [0x0F], 'RLA': [0x17], 'RRA': [0x1F], 'DAA': [0x27], 'CPL': [0x2F], 'SCF': [0x37], 'CCF': [0x3F],
          'DI': [0xF3], 'EI': [0xFB], 'EXX': [0xD9], 'HALT': [0x76], 'RET': [0xC9], 'LDIR': [0xED, 0xB0], 'LDDR': [0xED, 0xB8], 'RETI': [0xED, 0x4D]}


class AsmError(Exception):
    pass


def num(tok, syms, pc=None):
    tok = tok.strip()
    if not tok:
        raise AsmError('빈 값')
    m = re.match(r'^(.*?)([+-])(\w+)$', tok)
    if m and not tok.startswith("'") and not re.match(r'^[0-9A-Fa-f]+H$', tok) and not tok.lower().startswith('0x'):
        a = num(m.group(1), syms, pc)
        b = num(m.group(3), syms, pc)
        return a + b if m.group(2) == '+' else a - b
    if tok == '$':
        return pc
    if tok[0] == "'" and tok[-1] == "'" and len(tok) == 3:
        return ord(tok[1])
    if re.match(r'^[0-9]+$', tok):
        return int(tok)
    if tok.lower().startswith('0x'):
        return int(tok, 16)
    if re.match(r'^[0-9A-Fa-f]+[Hh]$', tok):
        return int(tok[:-1], 16)
    if tok in syms:
        return syms[tok]
    raise KeyError(tok)


def split_ops(s):
    out, cur, q = [], '', False
    for ch in s:
        if ch == "'":
            q = not q
        if ch == ',' and not q:
            out.append(cur.strip()); cur = ''
        else:
            cur += ch
    if cur.strip():
        out.append(cur.strip())
    return out


def enc(mn, ops, syms, pc, final):
    """한 줄을 바이트로. 기호를 못 찾으면 (첫 패스) 0 으로 두고 크기만 맞춘다."""
    def v(tok):
        try:
            return num(tok, syms, pc)
        except KeyError:
            if final:
                raise AsmError('모르는 기호: ' + tok)
            return 0
    o = [x.upper() if re.match(r'^\(?[A-Za-z]{1,2}\)?$', x) else x for x in ops]

    def mem(x): return x.startswith('(') and x.endswith(')')
    def inner(x): return x[1:-1].strip()

    if mn in SIMPLE and not o:
        return SIMPLE[mn]
    if mn == 'EX':
        if o == ['DE', 'HL']: return [0xEB]
        if o == ['AF', "AF'"]: return [0x08]
        if o == ['(SP)', 'HL']: return [0xE3]
    if mn == 'LD':
        d, s = o
        if d in R8 and s in R8 and not (d == '(HL)' and s == '(HL)'):
            return [0x40 | R8[d] << 3 | R8[s]]
        if d in R8 and not mem(s) and s not in R16 and s not in R8:
            return [0x06 | R8[d] << 3, v(s) & 0xFF]
        if d in R8 and d != '(HL)' and s == '(BC)' and d == 'A': return [0x0A]
        if d == 'A' and s == '(DE)': return [0x1A]
        if d == '(DE)' and s == 'A': return [0x12]
        if d == 'A' and mem(s) and inner(s) not in R8 and inner(s) not in R16:
            n = v(inner(s)); return [0x3A, n & 255, n >> 8]
        if s == 'A' and mem(d) and inner(d) not in R8 and inner(d) not in R16:
            n = v(inner(d)); return [0x32, n & 255, n >> 8]
        if d == 'HL' and mem(s):
            n = v(inner(s)); return [0x2A, n & 255, n >> 8]
        if s == 'HL' and mem(d):
            n = v(inner(d)); return [0x22, n & 255, n >> 8]
        if d in R16 and mem(s):
            n = v(inner(s)); return [0xED, 0x4B | R16[d] << 4, n & 255, n >> 8]
        if s in R16 and mem(d):
            n = v(inner(d)); return [0xED, 0x43 | R16[s] << 4, n & 255, n >> 8]
        if d in R16 and not mem(s):
            n = v(s); return [0x01 | R16[d] << 4, n & 255, n >> 8]
        if d == 'SP' and s == 'HL': return [0xF9]
    if mn in ALU:
        if mn == 'ADD' and o and o[0] == 'HL':
            return [0x09 | R16[o[1]] << 4]
        x = o[-1]
        if len(o) == 2 and o[0] == 'A': pass
        if x in R8: return [0x80 | ALU[mn] << 3 | R8[x]]
        return [0xC6 | ALU[mn] << 3, v(x) & 0xFF]
    if mn in ('INC', 'DEC'):
        x = o[0]
        if x in R8: return [(0x04 if mn == 'INC' else 0x05) | R8[x] << 3]
        if x in R16: return [(0x03 if mn == 'INC' else 0x0B) | R16[x] << 4]
    if mn == 'PUSH': return [0xC5 | R16PP[o[0]] << 4]
    if mn == 'POP': return [0xC1 | R16PP[o[0]] << 4]
    if mn == 'CALL':
        if len(o) == 2:
            n = v(o[1]); return [0xC4 | CC[o[0]] << 3, n & 255, n >> 8]
        n = v(o[0]); return [0xCD, n & 255, n >> 8]
    if mn == 'JP':
        if o == ['(HL)']: return [0xE9]
        if len(o) == 2:
            n = v(o[1]); return [0xC2 | CC[o[0]] << 3, n & 255, n >> 8]
        n = v(o[0]); return [0xC3, n & 255, n >> 8]
    if mn in ('JR', 'DJNZ'):
        if mn == 'JR' and len(o) == 2:
            op = 0x20 | CC[o[0]] << 3; tgt = v(o[1])
        else:
            op = 0x10 if mn == 'DJNZ' else 0x18; tgt = v(o[0])
        rel = tgt - (pc + 2)
        if final and not -128 <= rel <= 127:
            raise AsmError('JR 범위 밖: %s %04X -> %04X' % (mn, pc, tgt))
        return [op, rel & 0xFF]
    if mn == 'RET' and len(o) == 1: return [0xC0 | CC[o[0]] << 3]
    if mn == 'IN':
        if o == ['A', '(C)']: return [0xED, 0x78]
        if o[0] in R8 and o[1] == '(C)': return [0xED, 0x40 | R8[o[0]] << 3]
        if o[0] == 'A' and mem(o[1]): return [0xDB, v(inner(o[1])) & 0xFF]
    if mn == 'OUT':
        if o == ['(C)', 'A']: return [0xED, 0x79]
        if o[0] == '(C)' and o[1] in R8: return [0xED, 0x41 | R8[o[1]] << 3]
        if mem(o[0]) and o[1] == 'A': return [0xD3, v(inner(o[0])) & 0xFF]
    if mn in ('RLC', 'RRC', 'RL', 'RR', 'SLA', 'SRA', 'SLL', 'SRL'):
        k = ['RLC', 'RRC', 'RL', 'RR', 'SLA', 'SRA', 'SLL', 'SRL'].index(mn)
        return [0xCB, k << 3 | R8[o[0]]]
    if mn in ('BIT', 'SET', 'RES'):
        base = {'BIT': 0x40, 'RES': 0x80, 'SET': 0xC0}[mn]
        return [0xCB, base | (v(o[0]) & 7) << 3 | R8[o[1]]]
    if mn == 'IM':
        return [0xED, {0: 0x46, 1: 0x56, 2: 0x5E}[v(o[0])]]
    raise AsmError('지원 안 하는 명령: %s %s' % (mn, ','.join(ops)))


def asm(src, org, ext=None, lenient=False):
    lines = []
    for raw in src.splitlines():
        t = raw.split(';')[0].rstrip() if "'" not in raw.split(';')[0] else raw.rstrip()
        if not t.strip():
            continue
        m = re.match(r'^\s*([A-Za-z_][\w]*):\s*(.*)$', t)
        label = None
        if m:
            label, t = m.group(1), m.group(2)
        parts = t.strip().split(None, 1)
        mn = parts[0].upper() if parts else ''
        ops = split_ops(parts[1]) if len(parts) > 1 else []
        lines.append((label, mn, ops))
    syms = dict(ext or {})
    for final in ((False,) if lenient else (False, True)):
        pc = org
        out = bytearray()
        for label, mn, ops in lines:
            if label:
                if not final and label in syms and label not in (ext or {}):
                    raise AsmError('라벨 겹침: ' + label)
                syms[label] = pc
            if not mn:
                continue
            if mn == 'ORG':
                pc = num(ops[0], syms); continue
            if mn == 'EQU':
                continue
            if mn == 'DB':
                bs = []
                for x in ops:
                    if x.startswith('"') and x.endswith('"'):
                        bs += [ord(c) for c in x[1:-1]]
                    else:
                        try:
                            bs.append(num(x, syms, pc) & 0xFF)
                        except KeyError:
                            if final: raise AsmError('모르는 기호: ' + x)
                            bs.append(0)
            elif mn == 'DW':
                bs = []
                for x in ops:
                    try:
                        n = num(x, syms, pc)
                    except KeyError:
                        if final: raise AsmError('모르는 기호: ' + x)
                        n = 0
                    bs += [n & 255, n >> 8 & 255]
            elif mn == 'DS':
                n = num(ops[0], syms); fill = num(ops[1], syms) if len(ops) > 1 else 0
                bs = [fill] * n
            else:
                bs = enc(mn, ops, syms, pc, final)
            if final:
                out += bytes(bs)
            pc += len(bs)
    if lenient:
        # 첫 패스만 돌렸으니 크기는 두 번째로 다시 계산 (기호가 없는 곳은 0 으로)
        pc = org
        total = 0
        for label, mn, ops in lines:
            if not mn or mn in ('EQU',):
                continue
            if mn == 'ORG':
                pc = num(ops[0], syms); continue
            if mn == 'DB':
                total += sum(len(x) - 2 if x.startswith('"') else 1 for x in ops)
            elif mn == 'DW':
                total += 2 * len(ops)
            elif mn == 'DS':
                total += num(ops[0], syms)
            else:
                total += len(enc(mn, ops, syms, pc, False))
        return total, syms
    return bytes(out), syms
