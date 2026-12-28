#!/usr/bin/env python3
"""X86MSX 에서 만든 드라이버를 X86SPC 에서 함께 쓰기.

  python tools/drv_sync.py            약속(drvabi·drvmgr)이 같은지 보고, 블록(.DRV)을 usb/DRV 로 복사
  python tools/drv_sync.py --check    복사하지 않고 비교만

X86MSX 저장소는 읽기만 한다. 네트워크 종류(WIFI·LAN)와 터치패드(TOUCH)는 가져오지 않는다.
.DRV 는 소스가 아니라 파일 그대로 쓰므로, drvabi(블록과 앱 사이 약속)가 같아야 한다."""
import os, shutil, sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
MSX = os.environ.get("X86MSX_DIR", r"H:\msx\NEWmsx")
CLASSES = ("SOUND", "BOARD")
# 가져오지 않는 파일: 네트워크·터치패드
SKIP = {"wifi.rs", "usbwifi.rs", "lan.rs", "realdrv.rs", "touch.rs"}

def text(p):
    with open(p, "rb") as f:
        return f.read().replace(b"\r\n", b"\n")

def compare(crate):
    """X86MSX 쪽과 다른 파일 (네트워크·터치패드 전용과 drvmgr lib.rs 는 뺌)"""
    theirs, ours = os.path.join(MSX, "rust", "crates", crate, "src"), os.path.join(ROOT, "crates", crate, "src")
    out = []
    for n in sorted(os.listdir(theirs)):
        if not n.endswith(".rs") or n in SKIP or (crate == "drvmgr" and n == "lib.rs"):
            continue
        a, b = os.path.join(theirs, n), os.path.join(ours, n)
        if not os.path.exists(b):
            out.append(f"{crate}/src/{n} (X86MSX 에만 있음)")
        elif text(a).replace(b"pub mod touch;\n", b"") != text(b):
            out.append(f"{crate}/src/{n} (다름)")
    return out

def main():
    check = "--check" in sys.argv
    diff = compare("drvabi") + compare("drvmgr")
    if diff:
        print("약속이 어긋남 — 블록을 쓰기 전에 아래를 맞출 것:")
        for d in diff:
            print("  ", d)
    else:
        print("drvabi·drvmgr: X86MSX 와 같음")
    src = os.path.join(MSX, "X86MSX_USB", "DRV")
    if not os.path.isdir(src):
        print("블록 폴더 없음:", src)
        return 1
    n = 0
    for c in CLASSES:
        cdir = os.path.join(src, c)
        if not os.path.isdir(cdir):
            continue
        for blk in sorted(os.listdir(cdir)):
            bdir = os.path.join(cdir, blk)
            if not os.path.isdir(bdir):
                continue
            names = []
            for base, _, files in os.walk(bdir):
                for f in files:
                    if f.upper() == "PCMEM.INI":  # PC 마다의 기억은 옮기지 않음
                        continue
                    rel = os.path.relpath(os.path.join(base, f), bdir)
                    names.append(rel)
                    if not check:
                        to = os.path.join(ROOT, "usb", "DRV", c, blk, rel)
                        os.makedirs(os.path.dirname(to), exist_ok=True)
                        shutil.copy2(os.path.join(base, f), to)
            print(f"  {c}/{blk}: {', '.join(sorted(names))}")
            n += 1
    print(("비교만: " if check else "usb/DRV 로 복사: ") + f"블록 {n} 개")
    return 1 if diff else 0

sys.exit(main())
