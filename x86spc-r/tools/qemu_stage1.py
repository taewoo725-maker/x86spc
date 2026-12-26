#!/usr/bin/env python3
"""QEMU 1단계 점검 (WSL 에서: python3 tools/qemu_stage1.py [작업폴더]).
USB 이미지(앱 + 시험 소리 블록)를 만들어 OVMF 로 부팅하고, 키 B·Esc 를 보내 직렬 기록을 확인한다."""
import hashlib, os, shutil, socket, subprocess, sys, time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
REL = os.path.join(ROOT, "target", "x86_64-unknown-uefi", "release")
W = sys.argv[1] if len(sys.argv) > 1 else "/tmp/x86spc_qemu"
shutil.rmtree(W, ignore_errors=True)
os.makedirs(W)
os.chdir(W)

def run(*a):
    subprocess.run(a, check=True, stdout=subprocess.DEVNULL)

run("truncate", "-s", "256M", "u.img")
run("mkfs.vfat", "-F", "32", "u.img")
for d in ("::/EFI", "::/EFI/BOOT", "::/DRV", "::/DRV/SOUND", "::/DRV/SOUND/QEMUTESTSND"):
    run("mmd", "-i", "u.img", d)
run("mcopy", "-i", "u.img", os.path.join(REL, "x86spc.efi"), "::/EFI/BOOT/BOOTX64.EFI")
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

def mon(cmd):
    s = socket.socket(socket.AF_UNIX)
    s.connect("mon")
    time.sleep(0.2)
    s.sendall((cmd + "\n").encode())
    time.sleep(0.5)
    s.close()

ready = wait("ready. keys", 90)
if ready:
    time.sleep(3)
    mon("screendump screen.ppm")
    mon("sendkey b")
    time.sleep(2)
    mon("sendkey esc")
try:
    q.wait(30)
    ended = True
except subprocess.TimeoutExpired:
    ended = False
    q.kill()
text = log()
print("\n".join(l for l in text.splitlines() if l.strip() and "BdsDxe" not in l))
checks = [
    ("앱이 준비까지 감", ready),
    ("소리 블록을 올림", "DRVM.load file=QEMUTESTSND_v1.DRV res=ok" in text),
    ("블록이 코덱을 켬", "DRVM.sound start res=good" in text),
    ("HDA 켜짐", "sound: HDA on" in text),
    ("USB 를 넘겨받음", "usb: taken over" in text),
    ("USB 키가 들어옴", "usb key:" in text and "05" in text),
    ("Esc 로 전원 끔", ended and "stopping" in text),
]
for name, ok in checks:
    print(("통과 " if ok else "실패 ") + name)
sys.exit(0 if all(ok for _, ok in checks) else 1)
