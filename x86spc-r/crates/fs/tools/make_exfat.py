# made in Kim.T.W. 수정일 : 2026-11-24
"""exFAT 시험 이미지에 파일을 넣는다(mkfs.exfat 으로 빈 이미지를 만든 뒤). 쓸 수 있는 도구가 없어 직접 쓴다.
사용: make_exfat.py <이미지>   — 결과는 fsck.exfat 으로 확인한다.

규칙(make_fixtures.sh 와 같은 파일 내용): content(seed, n).
- 폴더·대부분의 파일은 클러스터를 이어 붙여 넣고(NoFatChain), FRAG.BIN 은 일부러 떨어진 두 덩어리를 FAT 로 이어서 FAT 사슬 읽기도 시험한다.
"""
import struct
import sys


def content(seed, n):
    return bytes(((i * 7 + seed) + i // 251) & 0xFF for i in range(n))


class ExFat:
    def __init__(self, path):
        self.path = path
        self.d = bytearray(open(path, 'rb').read())
        v = self.d
        assert v[3:11] == b'EXFAT   '
        self.fat_off, self.fat_len, self.heap_off, self.ncl, self.root = struct.unpack_from('<IIIII', v, 80)
        self.bps = 1 << v[108]
        self.spc = 1 << v[109]
        self.csz = self.bps * self.spc
        self.nfats = v[110]
        # 할당 비트맵(0x81)·업케이스(0x82) 찾기 (루트 폴더)
        self.bitmap = None
        ro = self.cl_off(self.root)
        i = 0
        while self.d[ro + i] != 0:
            t = self.d[ro + i]
            if t == 0x81:
                first, ln = struct.unpack_from('<IQ', self.d, ro + i + 20)
                self.bitmap = (first, ln)
            i += 32
        assert self.bitmap
        self.root_used = i  # 루트 폴더에서 다음에 쓸 위치
        self.nameent = 0

    def cl_off(self, c):
        return self.heap_off * self.bps + (c - 2) * self.csz

    def used(self, c):
        o = self.cl_off(self.bitmap[0]) + (c - 2) // 8
        return bool(self.d[o] & (1 << ((c - 2) % 8)))

    def mark(self, c):
        o = self.cl_off(self.bitmap[0]) + (c - 2) // 8
        self.d[o] |= 1 << ((c - 2) % 8)

    def alloc_run(self, n, start=2):
        c = start
        while c + n <= self.ncl + 2:
            if all(not self.used(c + k) for k in range(n)):
                for k in range(n):
                    self.mark(c + k)
                return c
            c += 1
        raise RuntimeError('no space')

    def fat_set(self, c, v):
        for k in range(self.nfats):
            o = (self.fat_off + k * self.fat_len) * self.bps + c * 4
            struct.pack_into('<I', self.d, o, v)

    def write_data(self, c, data):
        o = self.cl_off(c)
        self.d[o:o + len(data)] = data

    @staticmethod
    def upper_hash(name):
        h = 0
        for ch in name:
            u = ord(ch)
            if 0x61 <= u <= 0x7A:
                u -= 0x20  # ASCII 만 대문자로(업케이스 표의 한글 등은 그대로)
            for b in struct.pack('<H', u):
                h = (((h << 15) | (h >> 1)) + b) & 0xFFFF
        return h

    def entry_set(self, name, attr, first, size, contiguous):
        u16 = name.encode('utf-16-le')
        units = len(u16) // 2
        names = [u16[i:i + 30] for i in range(0, len(u16), 30)]
        sec = 1 + len(names)
        e = bytearray(32 * (1 + sec))
        e[0] = 0x85
        e[1] = sec
        struct.pack_into('<H', e, 4, attr)
        s = 32
        e[s] = 0xC0
        e[s + 1] = 0x01 | (0x02 if contiguous else 0)
        e[s + 3] = units
        struct.pack_into('<H', e, s + 4, self.upper_hash(name))
        struct.pack_into('<Q', e, s + 8, size)
        struct.pack_into('<I', e, s + 20, first)
        struct.pack_into('<Q', e, s + 24, size)
        for i, nm in enumerate(names):
            o = 64 + 32 * i
            e[o] = 0xC1
            e[o + 2:o + 2 + len(nm)] = nm
        # 항목 묶음 검사합 (첫 항목의 바이트 2·3 제외)
        cs = 0
        for i, b in enumerate(e):
            if i in (2, 3):
                continue
            cs = (((cs << 15) | (cs >> 1)) + b) & 0xFFFF
        struct.pack_into('<H', e, 2, cs)
        return bytes(e)

    def add_to(self, dir_off, dir_used_ref, ent):
        o = dir_off + dir_used_ref[0]
        assert dir_used_ref[0] + len(ent) < self.csz, 'directory cluster full'
        self.d[o:o + len(ent)] = ent
        dir_used_ref[0] += len(ent)

    def mkdir(self, parent, name):
        c = self.alloc_run(1)
        self.fat_set(c, 0xFFFFFFFF)  # 사슬 끝(NoFatChain 이라 안 읽지만 fsck 가 좋아함)
        ent = self.entry_set(name, 0x10, c, self.csz, True)
        self.add_to(parent['off'], parent['used'], ent)
        return {'off': self.cl_off(c), 'used': [0]}

    def add_file(self, parent, name, data, fragmented=False):
        n = max(1, -(-len(data) // self.csz)) if data else 0
        if n == 0:
            ent = self.entry_set(name, 0x20, 0, 0, False)  # 빈 파일: 첫 클러스터 0, NoFatChain 아님
            self.add_to(parent['off'], parent['used'], ent)
            return
        if not fragmented:
            c = self.alloc_run(n)
            self.write_data(c, data)
            ent = self.entry_set(name, 0x20, c, len(data), True)
        else:
            h = n // 2
            c1 = self.alloc_run(h)
            far = self.alloc_run(n - h, start=self.ncl - 2 * n)  # 볼륨 끝쪽
            for k in range(h):
                self.fat_set(c1 + k, c1 + k + 1 if k + 1 < h else far)
            for k in range(n - h):
                self.fat_set(far + k, far + k + 1 if k + 1 < n - h else 0xFFFFFFFF)
            self.write_data(c1, data[:h * self.csz])
            self.write_data(far, data[h * self.csz:])
            ent = self.entry_set(name, 0x20, c1, len(data), False)
        self.add_to(parent['off'], parent['used'], ent)

    def save(self):
        open(self.path, 'wb').write(self.d)


x = ExFat(sys.argv[1])
root = {'off': x.cl_off(x.root), 'used': [x.root_used]}
x.add_file(root, 'README.TXT', b'hello fat\n')
x.add_file(root, 'Long File Name Test.txt', b'long name ok\n')
x.add_file(root, '한글 파일.txt', '한글 파일 내용\n'.encode('utf-8'))
x.add_file(root, 'EMPTY.TXT', b'')
x.add_file(root, 'X86MSX.WRT', content(20, 8192))
roms = x.mkdir(root, 'ROMS')
konami = x.mkdir(roms, 'KONAMI')
x.add_file(konami, 'GAME.ROM', content(1, 300000))
x.add_file(konami, 'small.rom', content(2, 700))
for i in (1, 3, 5):
    x.add_file(root, 'gap%d.bin' % i, content(10 + i, 5000))
x.add_file(root, 'FRAG.BIN', content(3, 200000), fragmented=True)
x.save()
print('exFAT', x.path, 'clusters', x.ncl, 'cluster bytes', x.csz)
