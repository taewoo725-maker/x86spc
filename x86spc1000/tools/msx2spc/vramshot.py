#!/usr/bin/env python3
# vramshot.py - msxsnap 의 .snap 에서 VRAM·VDP 레지스터로 TMS9918 화면(그래픽 I·II)을 PNG 로 (분석용)
import sys, zlib, struct
PAL = [(0,0,0),(0,0,0),(33,200,66),(94,220,120),(84,85,237),(125,118,252),(212,82,77),(66,235,245),(252,85,84),(255,121,120),(212,193,84),(230,206,128),(33,176,59),(201,91,186),(204,204,204),(255,255,255)]
d = open(sys.argv[1], 'rb').read()
vdp = d[33:41]; vram = d[57 + 65536:57 + 65536 + 16384]
r0, r1, r2, r3, r4, r5, r6, r7 = vdp
nt = (r2 & 0x0F) * 0x400
W, H = 256, 192
px = [[PAL[r7 & 15]] * W for _ in range(H)]
g2 = bool(r0 & 2); text = bool(r1 & 0x10)
if g2:
    pg = (r4 & 4) * 0x800; ct = (r3 & 0x80) * 0x40
    for row in range(24):
        for col in range(32):
            n = vram[nt + row * 32 + col]
            bank = (row // 8) * 256
            for y in range(8):
                p = vram[pg + (bank + n) * 8 + y]; c = vram[ct + (bank + n) * 8 + y]
                for x in range(8):
                    on = (p >> (7 - x)) & 1; col_i = (c >> 4) if on else (c & 15)
                    px[row * 8 + y][col * 8 + x] = PAL[col_i or (r7 & 15)]
elif not text:
    pg = (r4 & 7) * 0x800; ct = r3 * 0x40
    for row in range(24):
        for col in range(32):
            n = vram[nt + row * 32 + col]; c = vram[ct + (n >> 3)]
            for y in range(8):
                p = vram[pg + n * 8 + y]
                for x in range(8):
                    px[row * 8 + y][col * 8 + x] = PAL[((c >> 4) if (p >> (7 - x)) & 1 else (c & 15)) or (r7 & 15)]
# 스프라이트(16x16 또는 8x8, 확대 무시): 속성표 R5*0x80
sa = (r5 & 0x7F) * 0x80; sp = (r6 & 7) * 0x800; big = bool(r1 & 2); mag = bool(r1 & 1)
for i in range(32):
    y, x, pat, col = vram[sa + i * 4: sa + i * 4 + 4]
    if y == 0xD0: break
    y = (y + 1) & 255
    if col & 0x80: x -= 32
    size = 16 if big else 8
    for yy in range(size):
        for xx in range(size):
            q = pat & (0xFC if big else 0xFF)
            off = sp + q * 8 + (yy if not big else (yy % 8 + (8 if yy >= 8 else 0))) + (16 if (big and xx >= 8) else 0)
            if (vram[off] >> (7 - (xx % 8))) & 1:
                X = x + xx; Y = y + yy
                if 0 <= X < W and 0 <= Y < H and (col & 15): px[Y][X] = PAL[col & 15]
raw = b''.join(b'\0' + b''.join(bytes(c) for c in row) for row in px)
def ch(t, b): c = struct.pack('>I', len(b)) + t + b; return c + struct.pack('>I', zlib.crc32(t + b))
open(sys.argv[2], 'wb').write(b'\x89PNG\r\n\x1a\n' + ch(b'IHDR', struct.pack('>IIBBBBB', W, H, 8, 2, 0, 0, 0)) + ch(b'IDAT', zlib.compress(raw)) + ch(b'IEND', b''))
print('R0..R7', vdp.hex(' '), 'mode', 'G2' if g2 else ('text' if text else 'G1'), '이름표 %04X' % nt)
