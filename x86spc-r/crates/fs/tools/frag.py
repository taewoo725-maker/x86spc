# made in Kim.T.W. 수정일 : 2026-11-24
"""FRAG.BIN 을 실제로 조각낸다: 사슬 뒤쪽 절반을 볼륨 끝쪽 빈 클러스터로 옮기고 FAT 연결을 고친다(FAT16·FAT32).
사용: frag.py <이미지> <파티션 시작 바이트>"""
import sys, struct
def frag(path, base):
    d = bytearray(open(path, 'rb').read())
    bs = d[base:base+512]
    bps, spc, rsv, nf = struct.unpack_from('<HBHB', bs, 11)
    fs16 = struct.unpack_from('<H', bs, 22)[0]
    fs = fs16 or struct.unpack_from('<I', bs, 36)[0]
    root = struct.unpack_from('<H', bs, 17)[0]
    tot = struct.unpack_from('<H', bs, 19)[0] or struct.unpack_from('<I', bs, 32)[0]
    rootsecs = (root*32 + 511)//512
    data0 = rsv + nf*fs + rootsecs
    ncl = (tot - data0)//spc
    fat32 = ncl >= 65525
    esz = 4 if fat32 else 2
    fat_off = base + rsv*512
    def get(c):
        v = int.from_bytes(d[fat_off + c*esz: fat_off + c*esz + esz], 'little')
        return v & 0x0FFFFFFF if fat32 else v
    def put(c, v):
        for k in range(nf):
            o = base + (rsv + k*fs)*512 + c*esz
            cur = int.from_bytes(d[o:o+esz], 'little')
            if fat32: v2 = (cur & 0xF0000000) | v
            else: v2 = v
            d[o:o+esz] = v2.to_bytes(esz, 'little')
    # 디렉터리 항목 찾기
    pos = d.find(b'FRAG    BIN')
    while pos % 32 != 0 and pos >= 0: pos = d.find(b'FRAG    BIN', pos+1)
    first = struct.unpack_from('<H', d, pos+26)[0] | ((struct.unpack_from('<H', d, pos+20)[0] << 16) if fat32 else 0)
    chain = [first]
    while True:
        n = get(chain[-1])
        if n >= (0x0FFFFFF8 if fat32 else 0xFFF8): break
        chain.append(n)
    half = len(chain)//2
    tail = chain[half:]
    free = [c for c in range(ncl, 1, -1) if get(c) == 0][:len(tail)]   # 볼륨 끝쪽 빈 클러스터(마지막 번호는 일부 도구가 거절해 피함)
    assert len(free) == len(tail)
    csz = spc*512
    for old, new in zip(tail, free):
        so = base + (data0 + (old-2)*spc)*512
        dn = base + (data0 + (new-2)*spc)*512
        d[dn:dn+csz] = d[so:so+csz]
    EOC = 0x0FFFFFFF if fat32 else 0xFFFF
    for old in tail: put(old, 0)
    for i, new in enumerate(free): put(new, free[i+1] if i+1 < len(free) else EOC)
    put(chain[half-1], free[0])
    open(path, 'wb').write(d)
    print(path, 'FRAG.BIN', len(chain), 'clusters, tail', len(tail), 'moved to', free[0], '..', free[-1])

frag(sys.argv[1], int(sys.argv[2]))
