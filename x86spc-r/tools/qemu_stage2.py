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
# X86MSX 에서 가져온 실제 블록 (tools/drv_sync.py 가 usb/DRV 에 둔 것)
REAL = []
udrv = os.path.join(ROOT, "usb", "DRV")
for c in ("SOUND", "TOUCH", "BOARD"):
    cdir = os.path.join(udrv, c)
    if not os.path.isdir(cdir):
        continue
    subprocess.run(["mmd", "-D", "s", "-i", "u.img", "::/DRV/" + c], stderr=subprocess.DEVNULL, stdout=subprocess.DEVNULL)
    for blk in sorted(os.listdir(cdir)):
        run("mcopy", "-s", "-i", "u.img", os.path.join(cdir, blk), f"::/DRV/{c}/")
        REAL.append(blk)
# 디스크: 저장소의 읽기·쓰기 시험 디스크 (부팅 'C')
sys.path.insert(0, os.path.join(ROOT, "..", "x86spc1000", "tools"))
import mkfddtest
open("DISK.DSK", "wb").write(mkfddtest.build(open(os.path.join(ROOT, "..", "x86spc1000", "tests", "fdd", "fddtest.bin"), "rb").read()))
run("mcopy", "-i", "u.img", "DISK.DSK", "::/DISK.DSK")
run("mcopy", "-i", "u.img", os.path.join(ROMS, "sd725a.bin"), "::/Machines/SPC-1000/sd725a.bin")
# 메뉴 글꼴과 고를 테이프
run("mmd", "-i", "u.img", "::/fonts")
for f in ("ui400.uif", "ui600.uif", "ui700.uif", "mono500.uif"):
    run("mcopy", "-i", "u.img", os.path.join(ROOT, "usb", "fonts", f), "::/fonts/" + f)
run("mmd", "-i", "u.img", "::/GAMES")
open("TEST.TAP", "wb").write(b"0" * 5000)
run("mcopy", "-i", "u.img", "TEST.TAP", "::/GAMES/TEST.TAP")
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

def ppm(name):
    d = open(name, "rb").read().split(b"\n", 3)
    w, h = map(int, d[1].split())
    return w, h, d[3]

def pixel(name, x, y):
    w, h, px = ppm(name)
    return tuple(px[(y * w + x) * 3:][:3])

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
    # VDP-UNIT: 표시 켜고(R1=40h) 바탕색 7 → 카드 화면(하늘색)으로 바뀌어야 함
    typ("out 51201,64\nout 51201,129\nout 51201,7\nout 51201,135\n")
    time.sleep(2)
    mon("screendump vdp.ppm", 1)
    # 리셋 → 'C' 로 디스크 부팅
    mon("sendkey f11", 1)
    mon("sendkey c 2000", 8)
    mon("screendump disk.ppm", 1)
    wait("disk A save", 30)
    time.sleep(1)
    # 메뉴: F10 → 파일 → 카세트 → 테이프 넣기 → GAMES → TEST.TAP
    for k in ("f10", "right", "right"):
        mon("sendkey " + k, 1)
    mon("screendump menu.ppm", 1)
    mon("sendkey ret", 3)
    mon("screendump picker.ppm", 1)
    # 목록: 폴더가 먼저 (DRV, EFI, fonts, GAMES, Machines) → 'g' 로 GAMES
    mon("sendkey g", 1)
    mon("sendkey ret", 3)
    mon("sendkey t", 1)
    mon("sendkey ret", 3)
    mon("screendump after.ppm", 1)
    # 상태 저장 → 글자 입력 → 불러오기 → 저장 때 화면으로 (리셋 → BASIC 부터)
    mon("sendkey f11", 1)
    mon("sendkey b 2000", 4)
    typ("print 111\n")
    time.sleep(1)
    mon("sendkey f8", 3)
    mon("sendkey ret", 2)
    mon("screendump st_a.ppm", 1)
    typ("print 222\nprint 333\n")
    time.sleep(1)
    mon("screendump st_b.ppm", 1)
    mon("sendkey f9", 3)
    mon("screendump st_c.ppm", 1)
    # 음량 50%: F10 → 옵션 → 음량 → 50%
    for k in ("f10", "left", "left", "left", "down", "down", "right", "down", "right", "down", "down", "ret", "f10"):
        mon("sendkey " + k, 0.8)
    # 키 편집: 옵션 → 키 편집 → 'A' 에 Q 키를 → 닫기
    for k in ("f10", "left", "down", "ret"):
        mon("sendkey " + k, 0.8)
    mon("screendump keys.ppm", 1)
    for k in ("down", "ret", "q", "esc"):
        mon("sendkey " + k, 0.8)
    time.sleep(3)
    mon("sendkey f12", 1)
try:
    q.wait(30)
    ended = True
except subprocess.TimeoutExpired:
    ended = False
    q.kill()
text = log()

def differs(a, b):
    """두 화면에서 다른 화소 수"""
    x, y = ppm(a)[2], ppm(b)[2]
    return sum(x[i:i + 3] != y[i:i + 3] for i in range(0, len(x), 3))

# 다시 부팅: 저장한 설정과 상태가 남아 있는지
text2 = ""
if ended:
    first = text
    mons.close()
    shutil.copy("sound.wav", "sound_first.wav")
    for f in ("mon", "serial.txt"):
        if os.path.exists(f):
            os.remove(f)
    q = subprocess.Popen(q.args)
    if wait("SPC-1000 running", 90):
        mons = socket.socket(socket.AF_UNIX)
        mons.connect("mon")
        time.sleep(2)
        mon("sendkey f9", 3)
        mon("sendkey f12", 1)
    try:
        q.wait(30)
    except subprocess.TimeoutExpired:
        q.kill()
    text2 = log()
    text = first
print("재부팅:", " | ".join(l for l in dict.fromkeys(text2.splitlines()) if "settings" in l or "state" in l))
print("\n".join(l for l in text.splitlines() if l.strip() and "BdsDxe" not in l and ("DRVM" not in l or "DRVM.load" in l or "DRVM.ini" in l or "DRVM.find" in l) and "stage:" not in l))
loud = 0
try:
    a = array.array("h")
    d = open("sound_first.wav" if os.path.exists("sound_first.wav") else "sound.wav", "rb").read()[44:]
    a.frombytes(d[: len(d) // 2 * 2])
    loud = sum(1 for v in a if abs(v) > 200)
except OSError:
    pass
stats = [(int(m.group(1)), int(m.group(2))) for m in re.finditer(r"\((\d+) ms per 300, late (\d+)\)", text)]
print("소리 표본(큰 것)", loud, " 프레임 통계", stats)
saved = False
try:
    run("mcopy", "-n", "-i", "u.img", "::/DISK.DSK", "OUT.DSK")
    a, b = open("DISK.DSK", "rb").read(), open("OUT.DSK", "rb").read()
    diff = sum(x != y for x, y in zip(a, b))
    print("디스크에서 바뀐 바이트", diff)
    saved = len(a) == len(b) and diff > 0
except (OSError, subprocess.CalledProcessError):
    pass
try:
    run("mcopy", "-n", "-i", "u.img", "::/X86SPC.INI", "OUT.INI")
    ini = open("OUT.INI").read().split()
except (OSError, subprocess.CalledProcessError):
    ini = []
print("INI:", ini)
try:
    run("mcopy", "-n", "-i", "u.img", "::/X86SPC.LOG", "OUT.LOG")
    saved_log = open("OUT.LOG", encoding="utf-8", errors="replace").read()
except (OSError, subprocess.CalledProcessError):
    saved_log = ""
print("LOG:", len(saved_log), "bytes")
st = [differs("st_a.ppm", "st_b.ppm"), differs("st_a.ppm", "st_c.ppm")] if os.path.exists("st_c.ppm") else [0, 10 ** 9]
print("상태 화면 차이 (입력 뒤, 불러온 뒤)", st)
checks = [
    ("부팅 기록이 X86SPC.LOG 에 남음", "usb: taken over" in saved_log and "SPC-1000 running" in saved_log),
    ("상태 저장 뒤 입력한 것이 불러오기로 되돌아감", "state save ok" in text and "state load ok" in text and st[0] > 2000 and st[1] <= 900),
    ("설정(음량·키)이 X86SPC.INI 에 저장됨", "Volume=50" in ini and "Key.1.5=10" in ini),
    ("재부팅 뒤 설정을 읽고 상태를 불러옴", "settings loaded: volume 50" in text2 and "state load ok" in text2),
    ("디스크에 쓴 것이 USB 에 저장됨", saved and "disk A save ok" in text),
    ("메뉴에서 테이프를 골라 넣음", "tape: TEST.TAP" in text),
    (f"X86MSX 블록 {len(REAL)}개를 거절 없이 읽음", all(f"{b}_v1.DRV res=fail" not in text for b in REAL) and (not REAL or "DRVM.load file=ALC298_v1.DRV res=ok" in text)),
    ("디스크 카드 펌웨어를 읽음", "disk card true" in text),
    ("소리 블록이 올라가 코덱을 켬", "DRVM.sound start res=good" in text),
    ("USB 를 넘겨받음", "usb: taken over" in text),
    ("SPC-1000 이 돌기 시작", ready),
    ("소리가 남 (SOUND)", loud > 4000),
    ("속도: 300 프레임 4.9~5.2초", len(stats) >= 2 and all(4900 <= ms <= 5200 for ms, _ in stats[1:])),
    ("VDP-UNIT 화면이 나옴", os.path.exists("vdp.ppm") and pixel("vdp.ppm", 640, 400) == (0x62, 0xE4, 0xEB)),
    ("F12 로 전원 끔", ended and "stopping" in text),
]
for name, ok in checks:
    print(("통과 " if ok else "실패 ") + name)
sys.exit(0 if all(ok for _, ok in checks) else 1)
