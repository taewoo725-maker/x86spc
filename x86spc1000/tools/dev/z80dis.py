import sys

R = ['B', 'C', 'D', 'E', 'H', 'L', '(HL)', 'A']
RP = ['BC', 'DE', 'HL', 'SP']
RP2 = ['BC', 'DE', 'HL', 'AF']
CC = ['NZ', 'Z', 'NC', 'C', 'PO', 'PE', 'P', 'M']
ALU = ['ADD A,', 'ADC A,', 'SUB ', 'SBC A,', 'AND ', 'XOR ', 'OR ', 'CP ']
ROT = ['RLC', 'RRC', 'RL', 'RR', 'SLA', 'SRA', 'SLL', 'SRL']


def dis(d, pc):
    op = d[pc]
    n = 1
    x, y, z = op >> 6, (op >> 3) & 7, op & 7
    p, q = y >> 1, y & 1

    def b(o): return d[pc + o]
    def w(o): return d[pc + o] | d[pc + o + 1] << 8
    def s8(o):
        v = d[pc + o]
        return v - 256 if v > 127 else v
    if op == 0xCB:
        o = d[pc + 1]
        xx, yy, zz = o >> 6, (o >> 3) & 7, o & 7
        t = ROT[yy] + ' ' + R[zz] if xx == 0 else ('BIT %d,%s' % (yy, R[zz]) if xx == 1 else ('RES %d,%s' % (yy, R[zz]) if xx == 2 else 'SET %d,%s' % (yy, R[zz])))
        return 2, t
    if op == 0xED:
        o = d[pc + 1]
        xx, yy, zz = o >> 6, (o >> 3) & 7, o & 7
        pp, qq = yy >> 1, yy & 1
        if xx == 1:
            if zz == 0: return 2, 'IN %s,(C)' % (R[yy] if yy != 6 else 'F')
            if zz == 1: return 2, 'OUT (C),%s' % (R[yy] if yy != 6 else '0')
            if zz == 2: return 2, ('SBC HL,%s' if qq == 0 else 'ADC HL,%s') % RP[pp]
            if zz == 3: return 4, ('LD (%04X),%s' % (w(2), RP[pp])) if qq == 0 else ('LD %s,(%04X)' % (RP[pp], w(2)))
            if zz == 4: return 2, 'NEG'
            if zz == 5: return 2, 'RETN' if yy != 1 else 'RETI'
            if zz == 6: return 2, 'IM %d' % [0, 0, 1, 2, 0, 0, 1, 2][yy]
            if zz == 7: return 2, ['LD I,A', 'LD R,A', 'LD A,I', 'LD A,R', 'RRD', 'RLD', 'NOP', 'NOP'][yy]
        if xx == 2 and yy >= 4 and zz < 4:
            return 2, ['LDI', 'CPI', 'INI', 'OUTI', 'LDD', 'CPD', 'IND', 'OUTD', 'LDIR', 'CPIR', 'INIR', 'OTIR', 'LDDR', 'CPDR', 'INDR', 'OTDR'][(yy - 4) * 4 + zz]
        return 2, 'db ED,%02X' % o
    if op in (0xDD, 0xFD):
        ix = 'IX' if op == 0xDD else 'IY'
        o = d[pc + 1]
        # simple common forms
        def m(): return '(%s%+d)' % (ix, s8(2))
        if o == 0x21: return 4, 'LD %s,%04X' % (ix, w(2))
        if o == 0x22: return 4, 'LD (%04X),%s' % (w(2), ix)
        if o == 0x2A: return 4, 'LD %s,(%04X)' % (ix, w(2))
        if o == 0x23: return 2, 'INC ' + ix
        if o == 0x2B: return 2, 'DEC ' + ix
        if o == 0xE9: return 2, 'JP (%s)' % ix
        if o == 0xE5: return 2, 'PUSH ' + ix
        if o == 0xE1: return 2, 'POP ' + ix
        if o == 0x36: return 4, 'LD %s,%02X' % (m(), d[pc + 3])
        if o in (0x34, 0x35): return 3, ('INC ' if o == 0x34 else 'DEC ') + m()
        if o in (0x09, 0x19, 0x29, 0x39): return 2, 'ADD %s,%s' % (ix, [('BC'), 'DE', ix, 'SP'][(o >> 4) & 3])
        if (o & 0xC7) == 0x46: return 3, 'LD %s,%s' % (R[(o >> 3) & 7], m())
        if (o & 0xF8) == 0x70: return 3, 'LD %s,%s' % (m(), R[o & 7])
        if (o & 0xC7) == 0x86: return 3, ALU[(o >> 3) & 7] + m()
        if o == 0xCB:
            o2 = d[pc + 3]
            xx, yy = o2 >> 6, (o2 >> 3) & 7
            return 4, (ROT[yy] + ' ' + m()) if xx == 0 else ('BIT %d,%s' % (yy, m()) if xx == 1 else ('RES %d,%s' % (yy, m()) if xx == 2 else 'SET %d,%s' % (yy, m())))
        return 2, 'db %02X,%02X' % (op, o)
    if x == 0:
        if z == 0:
            if y == 0: return 1, 'NOP'
            if y == 1: return 1, "EX AF,AF'"
            if y == 2: return 2, 'DJNZ %04X' % ((pc + 2 + s8(1)) & 0xFFFF)
            if y == 3: return 2, 'JR %04X' % ((pc + 2 + s8(1)) & 0xFFFF)
            return 2, 'JR %s,%04X' % (CC[y - 4], (pc + 2 + s8(1)) & 0xFFFF)
        if z == 1: return (3, 'LD %s,%04X' % (RP[p], w(1))) if q == 0 else (1, 'ADD HL,%s' % RP[p])
        if z == 2:
            if q == 0: return {0: (1, 'LD (BC),A'), 1: (1, 'LD (DE),A'), 2: (3, 'LD (%04X),HL' % w(1)), 3: (3, 'LD (%04X),A' % w(1))}[p]
            return {0: (1, 'LD A,(BC)'), 1: (1, 'LD A,(DE)'), 2: (3, 'LD HL,(%04X)' % w(1)), 3: (3, 'LD A,(%04X)' % w(1))}[p]
        if z == 3: return 1, ('INC %s' if q == 0 else 'DEC %s') % RP[p]
        if z == 4: return 1, 'INC ' + R[y]
        if z == 5: return 1, 'DEC ' + R[y]
        if z == 6: return 2, 'LD %s,%02X' % (R[y], b(1))
        if z == 7: return 1, ['RLCA', 'RRCA', 'RLA', 'RRA', 'DAA', 'CPL', 'SCF', 'CCF'][y]
    if x == 1:
        return (1, 'HALT') if op == 0x76 else (1, 'LD %s,%s' % (R[y], R[z]))
    if x == 2: return 1, ALU[y] + R[z]
    if z == 0: return 1, 'RET ' + CC[y]
    if z == 1:
        if q == 0: return 1, 'POP ' + RP2[p]
        return 1, ['RET', 'EXX', 'JP (HL)', 'LD SP,HL'][p]
    if z == 2: return 3, 'JP %s,%04X' % (CC[y], w(1))
    if z == 3:
        if y == 0: return 3, 'JP %04X' % w(1)
        if y == 2: return 2, 'OUT (%02X),A' % b(1)
        if y == 3: return 2, 'IN A,(%02X)' % b(1)
        if y == 4: return 1, 'EX (SP),HL'
        if y == 5: return 1, 'EX DE,HL'
        if y == 6: return 1, 'DI'
        if y == 7: return 1, 'EI'
    if z == 4: return 3, 'CALL %s,%04X' % (CC[y], w(1))
    if z == 5:
        if q == 0: return 1, 'PUSH ' + RP2[p]
        if p == 0: return 3, 'CALL %04X' % w(1)
    if z == 6: return 2, ALU[y] + '%02X' % b(1)
    if z == 7: return 1, 'RST %02X' % (y * 8)
    return 1, 'db %02X' % op


if __name__ == '__main__':
    f = sys.argv[1]
    d = open(f, 'rb').read()
    a, e = int(sys.argv[2], 16), int(sys.argv[3], 16)
    while a < e:
        n, t = dis(d, a)
        print('%04X  %-12s %s' % (a, d[a:a + n].hex(' '), t))
        a += n
