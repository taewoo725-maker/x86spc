#!/usr/bin/env python3
"""QEMU 넓은 점검 (WSL): 가상 하드웨어 구성·파일 상태·USB 뽑기.

    python3 tools/qemu_matrix.py [이름 일부 ...]        # 고른 것만
판정은 `F8` 로 저장한 상태 파일 속 글자 화면(VRAM)으로 하므로 해상도·장치와 무관하다.
"""
import array, io, zipfile, os, random, re, shutil, socket, subprocess, sys, time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
EFI = os.path.join(ROOT, "target", "x86_64-unknown-uefi", "release", "x86spc.efi")
USB = os.path.join(ROOT, "usb")
OUT = os.environ.get("MATRIX_OUT", "/tmp/x86spc_matrix_out")
W = os.environ.get("MATRIX_W", "/tmp/x86spc_matrix")
os.makedirs(OUT, exist_ok=True)
shutil.rmtree(W, ignore_errors=True)
os.makedirs(W)
os.chdir(W)
C_SRC = os.path.join(ROOT, "..", "x86spc1000")
if not os.path.isdir(C_SRC):  # 집 PC: C 판 소스를 옮겨 둔 곳 (docs/17)
    C_SRC = os.path.join(ROOT, "..", "X86SPC 0.0.0", "x86spc1000")
sys.path.insert(0, os.path.join(C_SRC, "tools"))
import mkfddtest  # noqa: E402

def sh(*a, check=True):
    return subprocess.run(a, check=check, stdout=subprocess.PIPE, stderr=subprocess.PIPE)

FDDTEST = mkfddtest.build(open(os.path.join(C_SRC, "tests", "fdd", "fddtest.bin"), "rb").read())

def build_base():
    sh("truncate", "-s", "128M", "base.img")
    sh("mkfs.vfat", "-F", "32", "base.img")
    for n in sorted(os.listdir(USB)):
        if n not in ("X86SPC.INI", "X86SPC.LOG", "States", "Storage Device"):
            sh("mcopy", "-s", "-i", "base.img", os.path.join(USB, n), "::/")
    sh("mcopy", "-o", "-i", "base.img", EFI, "::/EFI/BOOT/BOOTX64.EFI")

def put(path, data):
    parts = path.split("/")
    for i in range(1, len(parts)):
        sh("mmd", "-D", "s", "-i", "u.img", "::/" + "/".join(parts[:i]), check=False)
    open("put.tmp", "wb").write(data)
    sh("mcopy", "-o", "-i", "u.img", "put.tmp", "::/" + path)

def get(path):
    if os.path.exists("got.tmp"):
        os.remove("got.tmp")
    r = sh("mcopy", "-n", "-i", "u.img", "::/" + path, "got.tmp", check=False)
    return open("got.tmp", "rb").read() if r.returncode == 0 else None

def delete(path):
    sh("mdeltree" if not os.path.splitext(path)[1] else "mdel", "-i", "u.img", "::/" + path, check=False)

NAMES = {" ": "spc", "\n": "ret", '"': "shift-2", ".": "dot", ",": "comma", "+": "shift-semicolon", "-": "minus"}

class Vm:
    def __init__(self, hw):
        self.hw = hw
        self.n = 0

    def args(self):
        hw = self.hw
        a = ["qemu-system-x86_64", "-machine", hw.get("machine", "q35") + ",accel=kvm", "-cpu", "host",
             "-m", str(hw.get("mem", 1024)), "-smp", str(hw.get("cpus", 4)),
             "-drive", "if=pflash,format=raw,readonly=on,file=/usr/share/OVMF/OVMF_CODE_4M.fd",
             "-drive", "if=pflash,format=raw,file=vars.fd",
             "-monitor", "unix:mon,server,nowait", "-serial", "file:serial.txt", "-display", "none", "-net", "none",
             "-audiodev", "wav,id=snd0,path=sound.wav"]
        boot = hw.get("boot", "xhci")
        if boot == "xhci":
            # 뽑았다 다시 꽂을 수 있게 blockdev (-drive 는 장치와 함께 사라짐)
            a += ["-device", "qemu-xhci,id=xhci", "-blockdev", "driver=file,filename=u.img,node-name=f0",
                  "-blockdev", "driver=raw,file=f0,node-name=usbdisk"]
            if hw.get("hub_disk"):
                a += ["-device", "usb-hub,bus=xhci.0,port=1", "-device", "usb-storage,bus=xhci.0,port=1.1,drive=usbdisk,bootindex=0,id=stick"]
            else:
                a += ["-device", "usb-storage,bus=xhci.0,drive=usbdisk,bootindex=0,id=stick"]
        elif boot == "ehci":
            a += ["-device", "usb-ehci,id=ehci", "-drive", "if=none,id=usbdisk,file=u.img,format=raw",
                  "-device", "usb-storage,bus=ehci.0,drive=usbdisk,bootindex=0,id=stick"]
        elif boot == "sata":
            a += ["-drive", "if=none,id=hd,file=u.img,format=raw", "-device", "ide-hd,drive=hd,bootindex=0"]
        kbd = hw.get("kbd", "usb")
        if kbd == "usb":
            a += ["-device", "usb-kbd,bus=xhci.0,id=kbd"]
        elif kbd == "hub":
            if not hw.get("hub_disk"):
                a += ["-device", "usb-hub,bus=xhci.0,port=3", "-device", "usb-kbd,bus=xhci.0,port=3.1,id=kbd"]
            else:
                a += ["-device", "usb-kbd,bus=xhci.0,port=1.2,id=kbd"]
        elif kbd == "ehci":
            a += ["-device", "usb-kbd,bus=ehci.0,id=kbd"]
        # "ps2": q35 의 i8042 그대로
        snd = hw.get("sound", "hda")
        if snd == "hda":
            a += ["-device", "intel-hda,id=hda0", "-device", "hda-duplex,bus=hda0.0,audiodev=snd0"]
        elif snd == "ich9":
            a += ["-device", "ich9-intel-hda,id=hda0", "-device", "hda-output,bus=hda0.0,audiodev=snd0"]
        elif snd == "usb":
            a += ["-device", "usb-audio,bus=xhci.0,audiodev=snd0,id=ua"]
        elif snd == "usb_hub":
            a += ["-device", "usb-hub,bus=xhci.0,port=4", "-device", "usb-audio,bus=xhci.0,port=4.1,audiodev=snd0,id=ua"]
        elif snd in ("both", "late"):  # HDA 는 hda.wav, USB 는 sound.wav
            a += ["-audiodev", "wav,id=snd1,path=hda.wav", "-device", "intel-hda,id=hda0", "-device", "hda-duplex,bus=hda0.0,audiodev=snd1"]
            if snd == "both":
                a += ["-device", "usb-audio,bus=xhci.0,audiodev=snd0,id=ua"]
        elif snd == "ac97":
            a += ["-device", "AC97,audiodev=snd0"]
        res = hw.get("res")
        if res:
            a += ["-vga", "none", "-device", f"VGA,edid=on,xres={res[0]},yres={res[1]}"]
        else:
            a += ["-vga", "std"]
        return a + hw.get("extra", [])

    def start(self):
        for f in ("mon", "serial.txt", "sound.wav", "hda.wav"):
            if os.path.exists(f):
                os.remove(f)
        shutil.copy("/usr/share/OVMF/OVMF_VARS_4M.fd", "vars.fd")
        self.q = subprocess.Popen(self.args(), stderr=open("qemu.err", "w"))
        self.mons = None

    def log(self):
        try:
            return open("serial.txt", "rb").read().decode("utf-8", "replace")
        except OSError:
            return ""

    def wait(self, text, secs):
        end = time.time() + secs
        while time.time() < end and self.q.poll() is None:
            if text in self.log():
                return True
            time.sleep(0.3)
        return text in self.log()

    def mon(self, cmd, pause=0.3):
        try:
            if self.mons is None:
                m = socket.socket(socket.AF_UNIX)
                m.connect("mon")
                self.mons = m
            self.mons.sendall((cmd + "\n").encode())
        except OSError:
            return
        time.sleep(pause)
        self.mons.setblocking(False)
        try:
            while self.mons.recv(65536):
                pass
        except OSError:
            pass
        self.mons.setblocking(True)

    def key(self, k, pause=0.6):
        self.mon("sendkey " + k, pause)

    def keys(self, *ks, pause=0.6):
        for k in ks:
            self.key(k, pause)

    def type(self, s, gap=0.25):
        for c in s:
            self.mon("sendkey " + NAMES.get(c, c), gap)

    def shot(self, name):
        if os.path.exists("shot.ppm"):
            os.remove("shot.ppm")
        self.mon("screendump shot.ppm", 1.0)
        try:
            from PIL import Image
            im = Image.open("shot.ppm")
            im.save(os.path.join(OUT, name + ".png"))
            return im.size
        except (OSError, ImportError):
            return None

    def off(self, secs=30):
        """F12 로 꺼지는가"""
        self.key("f12", 1)
        try:
            self.q.wait(secs)
            return True
        except subprocess.TimeoutExpired:
            return False

    def stop(self):
        if self.q.poll() is None:
            self.q.kill()
            self.q.wait()

    def loud(self, name="sound.wav"):
        try:
            d = open(name, "rb").read()[44:]
        except OSError:
            return 0
        a = array.array("h")
        a.frombytes(d[: len(d) // 2 * 2])
        return sum(1 for v in a if abs(v) > 200)

STA = "States/SPC1000.STA"
results = []

def check(name, what, ok, note=""):
    results.append((name, what, ok, note))
    print(("  통과 " if ok else "  실패 ") + what + (f"  ({note})" if note else ""), flush=True)

def basic(vm, name, sound=True):
    """B 로 BASIC → 계산 → 소리 → F8 저장 → 상태 속 화면에서 답을 찾음"""
    vm.key("b 2000", 4)
    vm.type("print 4321+8765\n")
    if sound:
        vm.type("sound 7,62\nsound 0,200\nsound 8,15\n")
        time.sleep(2)
        vm.type("sound 8,0\n")
    vm.key("f8", 3)
    vm.shot(name + "_saved")
    vm.key("ret", 1)
    vm.shot(name + "_screen")
    s = get(STA)
    check(name, "글자 입력·계산·상태 저장", s is not None and b"13086" in s, "" if s else "상태 파일 없음")

def scenario(name, hw, files=None, sound=None, expect="SPC-1000 running", body=None):
    """기본 흐름: 부팅 → BASIC 점검 → F12"""
    if only and not any(o in name for o in only):
        return
    print(f"== {name}", flush=True)
    shutil.copy("base.img", "u.img")
    put("DISK.DSK", FDDTEST)
    for path, data in (files or {}).items():
        delete(path) if data is None else put(path, data)
    vm = Vm(hw)
    vm.start()
    try:
        up = vm.wait(expect, 90)
        check(name, f"부팅 ({expect})", up, "" if up else (vm.log()[-300:] or open("qemu.err").read()[-300:]))
        if up:
            time.sleep(1.5)
            if body:
                body(vm, name)
            else:
                expect_sound = hw.get("sound", "hda") in ("hda", "ich9", "usb", "usb_hub") if sound is None else sound
                basic(vm, name, True)
                if hw.get("sound", "").startswith("usb"):
                    check(name, "USB 오디오로 냄", "sound: USB audio" in vm.log())
                check(name, "F12 로 꺼짐", vm.off())
                if expect_sound:
                    check(name, "소리가 남", vm.loud() > 4000, str(vm.loud()))
        text = vm.log()
        check(name, "PANIC 없음", "PANIC" not in text, next((l for l in text.splitlines() if "PANIC" in l), ""))
        open(os.path.join(OUT, name + ".log"), "w", encoding="utf-8").write(text)
    finally:
        vm.stop()

only = sys.argv[1:]
build_base()

# ---------------------------------------------------------------- 하드웨어 구성
scenario("hw_base", {})
scenario("hw_hub_kbd", {"kbd": "hub"})
# OVMF 는 허브 뒤의 USB 를 스스로 부팅하지 못해 셸의 startup.nsh 로 띄움
scenario("hw_hub_all", {"kbd": "hub", "hub_disk": True}, {"startup.nsh": b"fs0:\\EFI\\BOOT\\BOOTX64.EFI\r\n"})
scenario("hw_ps2", {"kbd": "ps2"})
scenario("hw_ehci", {"boot": "ehci", "kbd": "ehci"})
scenario("hw_sata_ps2", {"boot": "sata", "kbd": "ps2"})
scenario("hw_nosound", {"sound": "none"})
scenario("hw_ich9", {"sound": "ich9"})
scenario("hw_usbaudio", {"sound": "usb"})
scenario("hw_ac97", {"sound": "ac97"})
scenario("hw_800x600", {"res": (800, 600)})
scenario("hw_1920x1080", {"res": (1920, 1080)})
scenario("hw_2560x1440", {"res": (2560, 1440)})
scenario("hw_1core", {"cpus": 1})
scenario("hw_2core", {"cpus": 2})
scenario("hw_16core", {"cpus": 16})
scenario("hw_256mb", {"mem": 256})
scenario("hw_8gb", {"mem": 8192})
scenario("hw_tablet_mouse", {"extra": ["-device", "usb-tablet,bus=xhci.0", "-device", "usb-mouse,bus=xhci.0"]}, sound=True)

# ---------------------------------------------------------------- 파일이 없거나 망가짐
def no_rom(vm, name):
    time.sleep(2)
    vm.shot(name)
    check(name, "ROM 이 없으면 알리고 F12 로 꺼짐", vm.off())

scenario("file_no_rom", {}, {"Machines/SPC-1000/spcall.rom": None}, expect="ROM not found", body=no_rom)
scenario("file_short_rom", {}, {"Machines/SPC-1000/spcall.rom": b"\0" * 100}, expect="ROM size must be", body=no_rom)

def no_font(vm, name):
    """메뉴 글꼴이 없어도: F8 뒤에 기계가 계속 도는가"""
    vm.key("b 2000", 4)
    vm.key("f8", 3)
    vm.type("print 4321+8765\n")
    vm.key("f10", 1)
    vm.key("f8", 3)
    s = get(STA)
    check(name, "글꼴 없이 F8 뒤에도 글자가 들어감", s is not None and b"13086" in s)
    check(name, "F12 로 꺼짐", vm.off())

scenario("file_no_fonts", {}, {"fonts": None}, body=no_font)
scenario("file_bad_fonts", {}, {f"fonts/{n}": os.urandom(3000) for n in ("ui400.uif", "ui600.uif", "ui700.uif", "mono500.uif")}, body=no_font)
scenario("file_no_mc6847", {}, {"Machines/SPC-1000/MC6847.ROM": None})
scenario("file_no_fddrom", {}, {"Machines/SPC-1000/sd725a.bin": None})
scenario("file_no_drv", {}, {"DRV": None})
scenario("file_bad_drv", {}, {"DRV/SOUND/ALC298/ALC298_v1.DRV": os.urandom(5000), "DRV/BOARD/LG_GRAM/BLOCK.INI": os.urandom(400)})
scenario("file_no_media", {}, {"TAPE.TAP": None, "DISK.DSK": None})
scenario("file_bad_ini", {}, {"X86SPC.INI": os.urandom(3000)})
scenario("file_odd_ini", {}, {"X86SPC.INI": b"Volume=999\r\nVdpUnit=x\r\nTapeDir=" + b"A" * 600 + b"\r\nKey.99.99=10\r\nKey.1.5=zz,100,,\r\nKey.=\r\n=\r\n" + b"x" * 20000})
scenario("file_bad_disk", {}, {"DISK.DSK": b"\xff" * 100})
scenario("file_big_disk", {}, {"DISK.DSK": b"\0" * (3 << 20)})
scenario("file_bad_d88", {}, {"DISK.DSK": None, "DISK.D88": os.urandom(400000)})
scenario("file_big_tape", {}, {"TAPE.TAP": b"0" * (5 << 20)})

def bad_state(vm, name):
    vm.key("b 2000", 4)
    vm.key("f9", 3)
    vm.shot(name)
    vm.key("ret", 1)
    vm.type("print 4321+8765\n")
    vm.key("f8", 3)
    vm.key("ret", 1)
    s = get(STA)
    check(name, "망가진 상태 파일을 거절하고 계속 돎", "state load ok" not in vm.log() and s is not None and b"13086" in s)
    check(name, "F12 로 꺼짐", vm.off())

scenario("state_random", {}, {STA: os.urandom(200000)}, body=bad_state)
scenario("state_header_only", {}, {STA: b"X86SPCST\x01\0\0\0\x03\0\0\0"}, body=bad_state)
scenario("state_huge", {}, {STA: b"X86SPCST" + b"\0" * (700 << 10)}, body=bad_state)
scenario("state_none", {}, body=bad_state)

def full_disk(vm, name):
    vm.key("b 2000", 4)
    vm.key("f8", 5)
    vm.shot(name)
    vm.key("ret", 1)
    check(name, "USB 가 가득 차면 저장 실패를 알림", "state save FAILED" in vm.log())
    vm.type("print 1\n")
    check(name, "F12 로 꺼짐", vm.off())

def fill():
    r = sh("minfo", "-i", "u.img", "::", check=False)
    free = 0
    for line in sh("mdir", "-i", "u.img", "::/").stdout.decode("utf-8", "replace").splitlines():
        if "bytes free" in line:
            free = int("".join(c for c in line.split("bytes")[0] if c.isdigit()))
    with open("fill.bin", "wb") as f:
        f.truncate(max(free - 8192, 0))
    sh("mcopy", "-i", "u.img", "fill.bin", "::/FILL.BIN", check=False)

if not only or any(o in "full_disk" for o in only):
    print("== full_disk", flush=True)
    shutil.copy("base.img", "u.img")
    put("DISK.DSK", FDDTEST)
    fill()
    vm = Vm({})
    vm.start()
    try:
        if vm.wait("SPC-1000 running", 90):
            time.sleep(1.5)
            full_disk(vm, "full_disk")
        else:
            check("full_disk", "부팅", False)
        check("full_disk", "PANIC 없음", "PANIC" not in vm.log())
    finally:
        vm.stop()

# ---------------------------------------------------------------- 파일 고르기: 많은 파일, 긴 이름, 한글, 깊은 폴더
def picker_stress(vm, name):
    # F10 → 파일 ▶ 카세트... → 카세트 창의 Enter → 고르기 창
    vm.keys("f10", "right", "ret", "ret", pause=1)
    time.sleep(3)
    vm.shot(name + "_root")
    vm.keys("m", "ret", pause=1)  # MANY
    time.sleep(4)
    vm.shot(name + "_many")
    vm.keys("end", pause=1)
    vm.shot(name + "_end")
    for k in ("pgup", "pgup", "home", "pgdn", "down", "up"):
        vm.key(k, 0.5)
    vm.keys("ret", pause=1)
    vm.shot(name + "_chosen")
    time.sleep(3)  # 넣는 움직임이 끝나면 창이 닫힘
    vm.keys("f10", "ret", "ret", pause=1)
    for k in ("home", "z", "ret"):  # zdeep
        vm.key(k, 1)
    for _ in range(12):
        vm.keys("down", "ret", pause=0.7)
    vm.shot(name + "_deep")
    for _ in range(14):
        vm.key("backspace", 0.5)
    vm.keys("esc", "esc", "esc", "esc", pause=1)
    basic(vm, name, False)
    check(name, "F12 로 꺼짐", vm.off())

many = {f"MANY/game number {i:04d} with a rather long file name for testing.tap": b"0" * 10 for i in range(0, 40)}
many["MANY/한글 이름 테이프.tap"] = b"0" * 10
many["MANY/" + "x" * 200 + ".tap"] = b"0" * 10
deep = "zdeep/" + "/".join(f"level{i:02d}-folder-with-long-name" for i in range(10)) + "/end.tap"
many[deep] = b"0" * 10

def picker_600(vm, name):
    vm.keys("f10", "right", "ret", "ret", pause=1)
    vm.keys("m", "down", "ret", pause=1)
    time.sleep(8)
    vm.shot(name)
    vm.keys("end", "ret", pause=4)
    vm.shot(name + "_chosen")
    basic(vm, name, False)
    check(name, "F12 로 꺼짐", vm.off())

scenario("picker_names", {}, many, body=picker_stress)
if not only or any(o in "picker_600" for o in only):
    open("t.tap", "wb").write(b"0" * 10)
    os.makedirs("MANY", exist_ok=True)
    for i in range(600):
        shutil.copy("t.tap", f"MANY/T{i:04d}.TAP")
    print("== picker_600", flush=True)
    shutil.copy("base.img", "u.img")
    sh("mcopy", "-s", "-i", "u.img", "MANY", "::/")
    vm = Vm({})
    vm.start()
    try:
        if vm.wait("SPC-1000 running", 90):
            time.sleep(1.5)
            picker_600(vm, "picker_600")
        else:
            check("picker_600", "부팅", False)
        check("picker_600", "PANIC 없음", "PANIC" not in vm.log())
    finally:
        vm.stop()

# ---------------------------------------------------------------- 뽑기
def replug_kbd(vm, name):
    vm.key("b 2000", 4)
    for i in range(3):
        vm.mon(f"device_del {'kbd' if i == 0 else f'kbd{i}'}", 3)
        vm.mon(f"device_add usb-kbd,bus=xhci.0,id=kbd{i + 1}", 4)
    vm.type("print 4321+8765\n")
    vm.key("f8", 3)
    vm.key("ret", 1)
    s = get(STA)
    check(name, "키보드를 3번 뽑았다 꽂아도 입력됨", s is not None and b"13086" in s)
    check(name, "F12 로 꺼짐", vm.off())

def pull_stick(vm, name):
    vm.key("b 2000", 4)
    vm.mon("device_del stick", 3)
    vm.type("print 1+1\n")
    vm.key("f8", 8)
    vm.shot(name + "_f8")
    vm.key("ret", 1)
    vm.key("f9", 8)
    vm.key("ret", 1)
    vm.keys("f10", "right", "ret", "ret", pause=2)
    vm.shot(name + "_picker")
    vm.keys("esc", "esc", "esc", "esc", pause=1)
    check(name, "USB 를 뽑으면 저장 실패를 알림", "state save FAILED" in vm.log())
    check(name, "뽑은 뒤에도 F12 로 꺼짐", vm.off(60))

scenario("unplug_kbd", {}, body=replug_kbd)
scenario("unplug_stick", {}, body=pull_stick)

# ---------------------------------------------------------------- 메뉴 기능
def menu_funcs(vm, name):
    # 디스크 B 넣기: F10 → 파일 ▶ 디스크... → → (드라이브 B) → Enter → 목록 끝(DISK.DSK)
    vm.keys("f10", "ret", "down", "ret", "right", "ret", pause=1)
    time.sleep(2)
    vm.keys("end", "ret", pause=1.5)
    check(name, "디스크 B 에 넣기", "disk B: DISK.DSK" in vm.log())
    vm.shot(name + "_window")
    vm.keys("esc", "esc", "esc", "esc", pause=0.8)
    vm.key("f11", 1)
    basic(vm, name, False)
    check(name, "F12 로 꺼짐", vm.off())

scenario("func_disk_b", {}, body=menu_funcs)

def zipped(files):
    b = io.BytesIO()
    with zipfile.ZipFile(b, "w", zipfile.ZIP_DEFLATED) as z:
        for n, d in files:
            z.writestr(n, d)
    return b.getvalue()

def media_zip(vm, name):
    # 테이프: 기본 폴더 Storage Device\CAS 의 zip
    vm.keys("f10", "ret", "ret", pause=1)
    vm.shot(name + "_tape_window")
    vm.keys("ret", pause=1.5)
    vm.shot(name + "_tape_picker")
    vm.keys("home", "down", "ret", pause=0.5)
    vm.shot(name + "_tape_loading")
    time.sleep(3)
    check(name, "zip 속 테이프를 넣음", "tape: inner.tap (400 bytes)" in vm.log())
    # 디스크: 기본 폴더 Storage Device\DISK 의 zip (두 장)
    vm.keys("f10", "down", "ret", "ret", pause=1)  # 메뉴는 직전 줄(카세트)을 기억
    time.sleep(1)
    vm.keys("home", "down", "ret", pause=3)
    check(name, "zip 속 디스크를 넣음", "disk A: a.dsk" in vm.log())
    vm.shot(name + "_disk")
    vm.keys("f3", pause=4)
    check(name, "F3 로 zip 속 다음 디스크", "disk A: b.dsk" in vm.log())
    vm.shot(name + "_disk_next")
    vm.keys("f1", pause=1)
    vm.shot(name + "_disk_recent")
    vm.keys("esc", "f4", pause=3)
    vm.shot(name + "_disk_ejected")
    vm.keys("esc", "esc", "esc", pause=1)
    basic(vm, name, False)
    check(name, "F12 로 꺼짐", vm.off())
    ini = get("X86SPC.INI") or b""
    check(name, "최근 파일이 설정에 남음", b"TapeRecent=Storage Device\\CAS\\t.zip" in ini and b"DiskRecent=Storage Device\\DISK\\d.zip" in ini, ini.decode("utf-8", "replace")[:200])

scenario("media_zip", {}, {"Storage Device/CAS/t.zip": zipped([("inner.tap", "0101" * 100)]),
                           "Storage Device/DISK/d.zip": zipped([("a.dsk", FDDTEST), ("b.dsk", FDDTEST)])}, body=media_zip)

# ---------------------------------------------------------------- 마구 누르기
MONKEY = ["f10"] * 8 + ["up", "down", "left", "right"] * 4 + ["ret"] * 8 + ["esc"] * 3 + ["backspace", "home", "end", "pgup", "pgdn",
          "delete", "f8", "f9", "f11", "spc", "shift", "ctrl", "a", "b", "c", "d", "k", "m", "t", "1", "2", "9"]

def monkey(seed, count):
    def body(vm, name):
        r = random.Random(seed)
        boots, hist = 1, []
        for i in range(count):
            if vm.q.poll() is not None:  # 메뉴의 '전원 끄기' 를 골랐음: 다시 켬
                if "stopping" not in vm.log():
                    break
                boots += 1
                vm.stop()
                vm.start()
                if not vm.wait("SPC-1000 running", 90):
                    break
                time.sleep(1.5)
            k = r.choice(MONKEY)
            hist.append(k)
            hold = r.choice([20, 40, 80, 150])
            # 누르는 시간보다 빨리 보내면 QEMU 가 줄을 세워, 뒤의 확인용 키가 밀린다
            vm.mon(f"sendkey {k} {hold}", hold / 1000 + r.choice([0.02, 0.05, 0.1, 0.3]))
        time.sleep(8)
        vm.shot(name)
        for _ in range(8):
            vm.key("esc", 0.6)
        # 마지막 무작위 키가 '전원 끄기' 를 골랐으면 다시 켜고 확인 (정상 종료 기록이 있을 때만)
        if vm.q.poll() is not None and "stopping" in vm.log():
            print("  (마지막에 꺼져 있어 다시 켬)", flush=True)
            boots += 1
            vm.stop()
            vm.start()
            vm.wait("SPC-1000 running", 90)
            time.sleep(1.5)
        vm.shot(name + "_after_esc")
        before = vm.log().count("frames 300")
        vm.key("f11", 1)
        time.sleep(12)
        vm.shot(name + "_after_reset")
        print("  끝 기록:", [l[:60] for l in vm.log().splitlines()[-4:]], "q", vm.q.poll(), flush=True)
        alive = vm.q.poll() is None and vm.log().count("frames 300") > before
        check(name, f"키 {count}번 뒤에도 기계가 돎", alive, "" if alive else " ".join(hist[-30:]))
        check(name, "F12 로 꺼짐", vm.off(60), f"켠 횟수 {boots}")
    return body

for seed in (1, 2, 3, 4):
    scenario(f"monkey_{seed}", {}, many if seed > 2 else None, body=monkey(seed, 900))
scenario("monkey_ps2", {"kbd": "ps2"}, body=monkey(5, 900))

# ---------------------------------------------------------------- 오래 돌리기
def soak(vm, name):
    vm.key("b 2000", 4)
    end, n = time.time() + 20 * 60, 0
    while time.time() < end and vm.q.poll() is None:
        vm.type("print 1\n")
        vm.key("f8", 3)
        vm.key("ret", 1)
        time.sleep(20)
        vm.key("f9", 3)
        time.sleep(20)
        n += 1
    vm.type("print 4321+8765\n")
    vm.key("f8", 3)
    vm.key("ret", 1)
    sta = get(STA)
    text = vm.log()
    late = [int(x) for x in re.findall(r"late (\d+)\)", text)]
    ms = [int(x) for x in re.findall(r"\((\d+) ms per 300", text)]
    check(name, f"20분 (저장·불러오기 {n}회) 뒤 글자 입력", sta is not None and b"13086" in sta)
    check(name, "저장·불러오기 실패 없음", "FAILED" not in text and "refused" not in text)
    check(name, "늦은 프레임 없음", bool(late) and late[-1] <= 2, f"late {late[-1] if late else None}, 구간 {len(ms)}개 {min(ms or [0])}~{max(ms or [0])} ms")
    check(name, "F12 로 꺼짐", vm.off())

scenario("soak", {}, body=soak)

# ---------------------------------------------------------------- USB 소리·꽂고 빼기
scenario("usb_audio_hub", {"sound": "usb_hub"})

def tone(vm):
    vm.key("b 2000", 4)
    vm.type("sound 7,62\nsound 0,200\nsound 8,15\n")

def audio_hotplug(vm, name):
    tone(vm)
    time.sleep(4)
    first = vm.loud()
    vm.mon("device_del ua", 6)
    check(name, "뽑으면 HDA 로 돌아감", "back to HDA" in vm.log())
    time.sleep(3)
    check(name, "그동안 HDA 에서 소리", vm.loud("hda.wav") > 4000, str(vm.loud("hda.wav")))
    before = vm.loud()
    vm.mon("device_add usb-audio,bus=xhci.0,audiodev=snd0,id=ua2", 8)
    check(name, "다시 꽂으면 USB 로", vm.log().rfind("sound: USB audio 46") > vm.log().rfind("USB audio gone") >= 0)
    time.sleep(3)
    check(name, "뽑기 전·다시 꽂은 뒤 USB 에서 소리", first > 4000 and vm.loud() > before + 4000, f"{first} {before} {vm.loud()}")
    check(name, "F12 로 꺼짐", vm.off())

scenario("usb_audio_hotplug", {"sound": "both"}, body=audio_hotplug)

def audio_late(vm, name):
    tone(vm)
    time.sleep(3)
    check(name, "처음에는 HDA", vm.loud("hda.wav") > 4000)
    vm.mon("device_add usb-audio,bus=xhci.0,audiodev=snd0,id=ua", 8)
    time.sleep(3)
    check(name, "나중에 꽂은 USB 오디오로 넘어감", "sound: USB audio" in vm.log() and vm.loud() > 4000, str(vm.loud()))
    check(name, "F12 로 꺼짐", vm.off())

scenario("usb_audio_late", {"sound": "late"}, body=audio_late)

def stick_replug(vm, name):
    vm.key("b 2000", 4)
    vm.mon("device_del stick", 4)
    vm.mon("device_add usb-storage,bus=xhci.0,drive=usbdisk,id=stick2", 8)
    vm.type("print 4321+8765\n")
    vm.key("f8", 8)
    vm.key("ret", 1)
    s = get(STA)
    check(name, "스틱을 다시 꽂으면 저장됨", "state save ok" in vm.log() and s is not None and b"13086" in s)
    vm.key("f9", 4)
    check(name, "다시 꽂은 뒤 불러오기", "state load ok" in vm.log())
    check(name, "F12 로 꺼짐", vm.off())

scenario("usb_stick_replug", {}, body=stick_replug)

def kbd_late(vm, name):
    vm.mon("device_add usb-kbd,bus=xhci.0,id=late", 6)
    basic(vm, name, False)
    check(name, "F12 로 꺼짐", vm.off())

scenario("usb_kbd_late", {"kbd": "ps2"}, body=kbd_late)

# ---------------------------------------------------------------- 부팅 타이틀
def title_shots(name, hw):
    """켜는 동안 화면을 0.25초마다 찍어 타이틀이 뜨고 넘어가는지 본다"""
    if only and not any(o in name for o in only):
        return
    print(f"== {name}", flush=True)
    shutil.copy("base.img", "u.img")
    vm = Vm(hw)
    vm.start()
    try:
        n, end = 0, time.time() + 60
        while time.time() < end and "SPC-1000 running" not in vm.log():
            if os.path.exists("mon"):
                vm.mon("screendump shot.ppm", 0.25)
                try:
                    shutil.copy("shot.ppm", os.path.join(OUT, f"{name}_{n:02d}.ppm"))
                    n += 1
                except OSError:
                    pass
            else:
                time.sleep(0.1)
        text = vm.log()
        check(name, "타이틀이 켜짐", "title: on" in text)
        check(name, "타이틀이 끝나고 SPC-1000 으로", "title: the boot was ready" in text and "SPC-1000 running" in text,
              next((l for l in text.splitlines() if "the boot was ready" in l), ""))
        print("  " + next((l for l in text.splitlines() if "held up" in l), ""), flush=True)
        time.sleep(1.5)
        basic(vm, name, False)
        check(name, "F12 로 꺼짐", vm.off())
        check(name, "PANIC 없음", "PANIC" not in vm.log())
        open(os.path.join(OUT, name + ".log"), "w", encoding="utf-8").write(vm.log())
        try:
            from PIL import Image
            for i in range(n):
                f = os.path.join(OUT, f"{name}_{i:02d}.ppm")
                Image.open(f).save(f[:-4] + ".png")
                os.remove(f)
        except (OSError, ImportError):
            pass
    finally:
        vm.stop()

def to_d88(raw):
    out, p = bytearray(0x2B0), 0x2B0
    for t in range(len(raw) // 4096):
        out[0x20 + 4 * t:0x24 + 4 * t] = p.to_bytes(4, "little")
        for k in range(16):
            out += bytes([t >> 1, t & 1, k + 1, 1, 16, 0]) + bytes(8) + (256).to_bytes(2, "little") + raw[t * 4096 + k * 256:t * 4096 + (k + 1) * 256]
            p += 272
    out[0x1C:0x20] = len(out).to_bytes(4, "little")
    return bytes(out)

def disk_new_d88(vm, name):
    # 파일 메뉴: 카세트 → 디스크... → 새 디스크 A → 새 디스크 B (SPC-1000 에서 새 테이프는 건너뜀)
    vm.keys("f10", "ret", "down", "down", "ret", pause=1)
    time.sleep(3)
    blank = bytes([0xE5]) * 327680
    check(name, "새 디스크 A: 320KB E5 파일", get("Storage Device/DISK/DISK_001.dsk") == blank)
    check(name, "새 디스크를 A 에 넣음", "disk A: DISK_001.dsk" in vm.log())
    vm.keys("f10", "down", "ret", pause=1)
    time.sleep(3)
    check(name, "새 디스크 B", get("Storage Device/DISK/DISK_002.dsk") == blank and "disk B: DISK_002.dsk" in vm.log())
    vm.shot(name + "_new")
    # D88 을 A 에 넣고 (목록 마지막), 부트 프로그램이 디스크에 쓰게 함
    vm.keys("f10", "up", "up", "ret", pause=1)
    vm.keys("ret", pause=1.5)
    vm.shot(name + "_picker")
    vm.keys("end", "ret", pause=2)
    vm.keys("esc", "esc", "esc", pause=1)
    check(name, "D88 을 A 에 넣음", "disk A: w.d88" in vm.log())
    vm.key("c", 1)
    time.sleep(20)
    vm.shot(name + "_fddtest")
    got = get("Storage Device/DISK/w.d88")
    check(name, "D88 에 쓴 것이 파일에 남음", got is not None and len(got) == len(to_d88(FDDTEST)) and got != to_d88(FDDTEST),
          "바뀐 바이트 %d" % sum(a != b for a, b in zip(got or b"", to_d88(FDDTEST))))
    check(name, "D88 저장 성공 기록", "disk A save ok: w.d88" in vm.log())

scenario("disk_new_d88", {}, {"Storage Device/DISK/w.d88": to_d88(FDDTEST)}, body=disk_new_d88)

def kbd_both(vm, name):
    # USB 키보드가 잡혀도 PS/2(노트북 내장)가 살아 있어야 함. USB 를 뽑으면 sendkey 는 PS/2 로 간다
    vm.mon("device_del kbd", 3)
    basic(vm, name, False)
    check(name, "F12 로 꺼짐 (PS/2)", vm.off())

scenario("kbd_both", {}, body=kbd_both)

def big_screen(vm, name):
    vm.key("b 2000", 4)
    vm.type("print 123\n")
    time.sleep(1)
    vm.shot(name)

for a in (3, 4):
    scenario("big_screen_%d" % a, {"res": (1920, 1080)}, {"X86SPC.INI": b"Aspect=%d\r\n" % a}, body=big_screen)

def two_kbd(drop):
    # USB 키보드가 2개(무선 마우스 수신기가 키보드로 보이는 경우 포함)면 어느 쪽으로 쳐도 들어가야 함: 한 쪽을 뽑고 남은 쪽으로 침
    def body(vm, name):
        vm.mon("device_del " + drop, 3)
        basic(vm, name, False)
        check(name, "F12 로 꺼짐", vm.off())
    return body

for drop in ("kbd", "kbd2"):
    scenario("two_kbd_drop_" + drop, {"extra": ["-device", "usb-kbd,bus=xhci.0,id=kbd2"]}, body=two_kbd(drop))

title_shots("title_usb", {})
title_shots("title_sata", {"boot": "sata", "kbd": "ps2"})
title_shots("title_1024", {"res": (1024, 768)})

print()
bad = [r for r in results if not r[2]]
print(f"점검 {len(results)}개 중 실패 {len(bad)}개")
for r in bad:
    print("  실패:", r[0], "-", r[1], r[3][:200])
sys.exit(1 if bad else 0)
