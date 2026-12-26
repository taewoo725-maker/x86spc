#!/usr/bin/env python3
"""C 판(정답지)과 Rust 판을 같은 입력으로 돌려 프레임마다 화면·소리 해시를 비교한다.
Windows 에서: python tools/golden/run.py   (C 판은 WSL gcc 로 빌드, 테이프는 ../spc자료/spc1000_cass 의 zip)"""
import os, subprocess, sys, zipfile

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
OUT = os.path.join(ROOT, "target", "golden")
CSRC = os.path.join(ROOT, "..", "x86spc1000")
TAPES = os.path.join(ROOT, "..", "spc자료", "spc1000_cass")
os.makedirs(OUT, exist_ok=True)

def wsl(path):
    p = os.path.abspath(path).replace("\\", "/")
    return "/mnt/" + p[0].lower() + p[2:]

KEYS = {"1": (1, 7), "2": (2, 7), "3": (3, 7), "4": (4, 7), "5": (5, 7), "6": (6, 7), "7": (7, 7), "8": (8, 7), "9": (9, 7), "0": (9, 3),
        "Q": (1, 6), "W": (2, 6), "E": (3, 6), "R": (4, 6), "T": (5, 6), "Y": (6, 6), "U": (7, 6), "I": (8, 6), "O": (9, 6), "P": (7, 3),
        "A": (1, 5), "S": (2, 5), "D": (3, 5), "F": (4, 5), "G": (5, 5), "H": (6, 5), "J": (7, 5), "K": (8, 5), "L": (9, 5),
        "Z": (2, 2), "X": (6, 3), "C": (1, 4), "V": (2, 4), "B": (3, 4), "N": (4, 4), "M": (5, 4),
        " ": (1, 2), "\n": (1, 3), "-": (9, 2), ",": (6, 4), ".": (7, 4), "/": (8, 4)}

class Sc:
    def __init__(self):
        self.ev, self.f, self.joys, self.extra, self.reload = [], 0, [], [], []
    def key(self, line, bit, frames=6):
        self.ev.append((self.f, line, bit, 1)); self.f += frames
        self.ev.append((self.f, line, bit, 0)); self.f += frames
    def type(self, text):
        for ch in text:
            if ch == '"':
                self.ev.append((self.f, 0, 1, 1)); self.key(2, 7); self.ev.append((self.f, 0, 1, 0))
            else:
                self.key(*KEYS[ch])
    def wait(self, n):
        self.f += n
    def boot_basic(self):
        self.key(3, 4, 60)

def tape_of(name):
    z = zipfile.ZipFile(os.path.join(TAPES, name + ".zip"))
    n = next(n for n in z.namelist() if n.lower().endswith((".cas", ".tap")))
    p = os.path.join(OUT, name + os.path.splitext(n)[1].lower())
    open(p, "wb").write(z.read(n))
    return p

def vdp_tape(name):
    z = zipfile.ZipFile(os.path.join(TAPES, name + "_vdp.zip"))
    n = z.namelist()[0]
    p = os.path.join(OUT, name + "_vdp" + os.path.splitext(n)[1].lower())
    open(p, "wb").write(z.read(n))
    return p

def test_disk():
    """시험 디스크 (읽기·쓰기 검사 프로그램이 부트 섹터)"""
    sys.path.insert(0, os.path.join(CSRC, "tools"))
    import mkfddtest
    p = os.path.join(OUT, "fddtest.dsk")
    open(p, "wb").write(mkfddtest.build(open(os.path.join(CSRC, "tests", "fdd", "fddtest.bin"), "rb").read()))
    return p

def scenarios():
    fddrom = os.path.join(CSRC, "machines", "SPC-1000", "sd725a.bin")
    for name, disk in (("fddtest", test_disk()), ("system.d88", os.path.join(ROOT, "..", "자료보관", "ref", "meesokim", "system.d88"))):
        s = Sc(); s.key(1, 4, 60)                       # 'C' = 디스크 부팅
        s.extra = [("fdd", fddrom), ("disk", disk)]
        yield "disk " + name, None, s, 3000
    for name in ("goonies", "galaga", "rally-x", "frogger"):
        s = Sc(); s.boot_basic(); s.type("LOAD\n"); s.wait(100)
        s.extra = [("vdp", None)]
        total = 90000
        for f in range(62000, total, 500):              # 불러온 뒤: 1 키, 스페이스, 조이스틱
            s.f = f; s.key(1, 7, 20); s.key(1, 2, 20)
            s.joys += [(f + 100, 1), (f + 160, 4), (f + 220, 8), (f + 280, 0)]
        yield "vdp " + name, vdp_tape(name), s, total
        if name == "frogger":                          # 상태 저장 → 새 기계에 불러오기 (테이프 읽는 중·게임 중)
            s.reload = [1234, 30000, 64001, 80000]
            yield "vdp " + name + " + 상태 저장", vdp_tape(name), s, total
    s = Sc(); s.key(1, 4, 60)
    s.extra = [("fdd", fddrom), ("disk", test_disk())]
    s.reload = [65, 100, 150, 2000]
    yield "disk fddtest + 상태 저장", None, s, 3000
    s = Sc(); s.boot_basic()
    s.type('10 PRINT 12345\nRUN\n'); s.wait(60)
    s.type('PLAY "CDEFGAB"\n'); s.wait(300)
    s.type('SAVE "A"\n'); s.wait(1500)
    yield "basic", None, s, s.f
    for name in ("goonies", "galagwar"):
        s = Sc(); s.boot_basic(); s.type("LOAD\n"); s.wait(200)
        total = 30000
        for f in range(20000, total, 600):   # 불러온 뒤 게임에서 스페이스·방향키
            s.f = f; s.key(1, 2, 20); s.key(4, 2, 30)
        yield name, tape_of(name), s, total

srcs = [wsl(os.path.join(ROOT, "tools", "golden", "golden.c"))] + [wsl(os.path.join(CSRC, "src", n)) for n in ("spc.c", "psg.c", "mc6847.c", "z80.c", "spcfdd.c", "spcvdp.c", "vdp.c")]
cbin = wsl(os.path.join(OUT, "golden_c"))
subprocess.run(["wsl.exe", "gcc", "-O2", "-I" + wsl(os.path.join(CSRC, "src")), *srcs, "-o", cbin], check=True)
subprocess.run(["cargo", "build", "--offline", "--release", "-p", "spc-core", "--example", "golden"], cwd=ROOT, check=True)
rbin = os.path.join(ROOT, "target", "release", "examples", "golden.exe")

rom = os.path.join(CSRC, "machines", "SPC-1000", "spcall.rom")
font = os.path.join(CSRC, "machines", "SPC-1000", "MC6847.ROM")
bad = 0
only = sys.argv[1] if len(sys.argv) > 1 else ""
for name, tape, sc, end in scenarios():
    if only not in name:
        continue
    res = []
    for conv, cmd in ((wsl, ["wsl.exe", cbin]), (os.path.abspath, [rbin])):
        lines = [f"rom {conv(rom)}", f"font {conv(font)}"]
        if tape:
            lines.append(f"tape {conv(tape)}")
        lines += [k if v is None else f"{k} {conv(v)}" for k, v in sc.extra]
        lines += [f"reload {f}" for f in sc.reload]
        lines += [f"joy {f} {v}" for f, v in sorted(sc.joys) if f < end]
        lines += [f"end {end}"] + [f"key {f} {l} {b} {d}" for f, l, b, d in sorted(sc.ev, key=lambda e: e[0]) if f < end]
        p = os.path.join(OUT, f"{name}.{len(res)}.sc")
        open(p, "w", encoding="utf-8", newline="\n").write("\n".join(lines) + "\n")
        res.append(subprocess.run(cmd + [conv(p)], check=True, capture_output=True).stdout.decode().splitlines())
    c, r = res
    diff = next((i for i, (a, b) in enumerate(zip(c, r)) if a != b), None)
    cards = len({l.split()[0] for l in c}); disks = len({l.split()[1] for l in c})
    screens = len({l.split(" v=")[1][:16] for l in c}); sounds = len({l.split(" a=")[1][:16] for l in c})
    if diff is None and len(c) == len(r) == end:
        print(f"같음 {name}: {end} 프레임 (다른 화면 {screens}, 소리 {sounds}, 카드 화면 {cards}, 디스크 {disks}, 마지막 {c[-1].split(' tape=')[1]})")
    else:
        bad += 1
        print(f"다름 {name}: 첫 차이 프레임 {diff}, 줄 수 {len(c)}/{len(r)}")
        if diff is not None:
            print(" C   ", c[diff]); print(" Rust", r[diff])
sys.exit(1 if bad else 0)
