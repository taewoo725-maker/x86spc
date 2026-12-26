#!/usr/bin/env python3
"""QEMU 2단계 점검 (WSL: python3 tools/qemu_stage2.py [작업폴더]). SPC-1000 ROM 은 ../x86spc1000/machines 에서 이미지에 복사."""
import hashlib, os, re, shutil, socket, subprocess, sys, time, array

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
REL = os.path.join(ROOT, "target", "x86_64-unknown-uefi", "release")
ROMS = os.path.join(ROOT, "..", "x86spc1000", "machines", "SPC-1000")
W = sys.argv[1] if len(sys.argv) > 1 else "/tmp/x86spc_qemu2"
shutil.rmtree(W, ignore_errors=True)
os.makedirs(W)
os.chdir(W)

def run(*a):
    subprocess.run(a, check=True, stdout=subprocess.DEVNULL)

run("truncate", "-s", "256M", "u.img")
run("mkfs.vfat", "-F", "32", "u.img")
for d in ("::/EFI", "::/EFI/BOOT", "::/Machines", "::/Machines/SPC-1000"):
    run("mmd", "-i", "u.img", d)
run("mcopy", "-i", "u.img", os.path.join(REL, "x86spc.efi"), "::/EFI/BOOT/BOOTX64.EFI")
for f in ("spcall.rom", "MC6847.ROM"):
    run("mcopy", "-i", "u.img", os.path.join(ROMS, f), "::/Machines/SPC-1000/" + f)
# 시험 소리 블록 (드라이버 관리자 길 확인)
for d in ("::/DRV", "::/DRV/SOUND", "::/DRV/SOUND/QEMUTESTSND"):
    run("mmd", "-i", "u.img", d)
drv = open(os.path.join(REL, "QEMUTESTSND_v1.efi"), "rb").read()
open("QEMUTESTSND_v1.DRV", "wb").write(drv)
ini = ("[Block]\r\nName=QEMUTESTSND\r\nClass=SOUND\r\nIds=1AF4:0012,1AF4:0022,1AF4:0032,1AF4:0042\r\nData=\r\n\r\n"
       f"[QEMUTESTSND_v1.DRV]\r\nVersion=1\r\nAbi=1\r\nSha256={hashlib.sha256(drv).hexdigest()}\r\nProtected=1\r\n")
open("BLOCK.INI", "w", newline="").write(ini)
for f in ("BLOCK.INI", "QEMUTESTSND_v1.DRV"):
    run("mcopy", "-i", "u.img", f, "::/DRV/SOUND/QEMUTESTSND/" + f)
shutil.copy("/usr/share/OVMF/OVMF_VARS_4M.fd", "vars.fd")

q = subprocess.Popen([
    "qemu-system-x86_64", "-machine", "q35,accel=kvm", "-cpu", "host", "-m", "1024", "-smp", "4",
    "-drive", "if=pflash,format=raw,readonly=on,file=/usr/share/OVMF/OVMF_CODE_4M.fd",
    "-drive", "if=pflash,format=raw,file=vars.fd",
    "-device", "qemu-xhci,id=xhci",
    "-drive", "if=none,id=usbdisk,file=u.img,format=raw",
    "-device", "usb-storage,bus=xhci.0,drive=usbdisk,bootindex=0",
    "-device", "usb-kbd,bus=xhci.0",
    "-audiodev", "wav,id=snd0,path=sound.wav", "-device", "intel-hda,id=hda0", "-device", "hda-duplex,bus=hda0.0,audiodev=snd0",
    "-vga", "std", "-display", "none", "-serial", "file:serial.txt", "-monitor", "unix:mon,server,nowait", "-net", "none",
])

def log():
    try:
        return open("serial.txt", "rb").read().decode("utf-8", "replace")
    except OSError:
        return ""

def wait(text, secs):
    end = time.time() + secs
    while time.time() < end and q.poll() is None:
        if text in log():
            return True
        time.sleep(0.5)
    return text in log()

mons = socket.socket(socket.AF_UNIX)

def mon(cmd, pause=0.25):
    mons.sendall((cmd + "\n").encode())
    time.sleep(pause)

NAMES = {" ": "spc", "\n": "ret", '"': "shift-2", ".": "dot", ",": "comma"}

def typ(s):
    for c in s:
        mon("sendkey " + NAMES.get(c, c), 0.3)

ready = wait("SPC-1000 running", 90)
if ready:
    mons.connect("mon")
    time.sleep(2)
    mon("sendkey b 2000", 4)
    mon("screendump boot.ppm", 1)
    typ("print 12345\n")
    typ('sound 0,200\nsound 7,62\nsound 8,15\n')
    time.sleep(4)
    mon("screendump screen.ppm", 1)
    wait("frames 900 ", 30)
    mon("sendkey f12", 1)
try:
    q.wait(30)
    ended = True
except subprocess.TimeoutExpired:
    ended = False
    q.kill()
text = log()
print("\n".join(l for l in text.splitlines() if l.strip() and "BdsDxe" not in l and "DRVM" not in l and "stage:" not in l))
loud = 0
try:
    a = array.array("h")
    d = open("sound.wav", "rb").read()[44:]
    a.frombytes(d[: len(d) // 2 * 2])
    loud = sum(1 for v in a if abs(v) > 200)
except OSError:
    pass
stats = [(int(m.group(1)), int(m.group(2))) for m in re.finditer(r"\((\d+) ms per 300, late (\d+)\)", text)]
print("소리 표본(큰 것)", loud, " 프레임 통계", stats)
checks = [
    ("소리 블록이 올라가 코덱을 켬", "DRVM.sound start res=good" in text),
    ("USB 를 넘겨받음", "usb: taken over" in text),
    ("SPC-1000 이 돌기 시작", ready),
    ("소리가 남 (SOUND)", loud > 4000),
    ("속도: 300 프레임 4.9~5.2초", len(stats) >= 2 and all(4900 <= ms <= 5200 for ms, _ in stats[1:])),
    ("F12 로 전원 끔", ended and "stopping" in text),
]
for name, ok in checks:
    print(("통과 " if ok else "실패 ") + name)
sys.exit(0 if all(ok for _, ok in checks) else 1)
