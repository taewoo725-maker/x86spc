import struct, sys
src, dst = sys.argv[1], sys.argv[2]
d = open(src, 'rb').read()
name = d[:17].split(b'\0')[0]
wp, media, size = d[0x1A], d[0x1B], struct.unpack_from('<I', d, 0x1C)[0]
offs = [struct.unpack_from('<I', d, 0x20 + 4 * i)[0] for i in range(164)]
print('name', name, 'wp', wp, 'media', hex(media), 'size', size, 'file', len(d))
tracks = {}
ssizes = set(); nsec = set(); ints = []
for t, o in enumerate(offs):
    if not o: continue
    p = o; secs = []
    while True:
        c, h, r, n, ns, dens, dd, st = struct.unpack_from('<BBBBHBBB', d, p)
        ln = struct.unpack_from('<H', d, p + 14)[0]
        data = d[p + 16:p + 16 + ln]
        secs.append((c, h, r, n, ns, dens, ln, data))
        p += 16 + ln
        if len(secs) >= ns: break
    tracks[t] = secs
    ssizes.update(s[6] for s in secs); nsec.add(len(secs))
print('tracks present', len(tracks), 'sector sizes', ssizes, 'sec/track', nsec, 'density', {s[5] for v in tracks.values() for s in v})
t0 = tracks[0]
print('track0 order R:', [s[2] for s in t0], 'C,H:', {(s[0], s[1]) for s in t0}, 'N:', {s[3] for s in t0})
t1 = tracks.get(1)
if t1: print('track1 (head1) order R:', [s[2] for s in t1], 'C,H:', {(s[0], s[1]) for s in t1})
# raw: 트랙(실린더) 순, 면 0 -> 1, 섹터 R 순
raw = bytearray()
for t in sorted(tracks):
    for s in sorted(tracks[t], key=lambda s: s[2]):
        raw += s[7]
print('raw size', len(raw))
open(dst, 'wb').write(bytes(raw))
print('boot sector first 32 bytes:', bytes(raw[:32]).hex(' '))
