#!/usr/bin/env python3
"""판 폴더 만들기 (WSL, git·mkfs.fat·mcopy 필요). 커밋·태그·빌드를 끝낸 뒤에 돌린다.

    python3 tools/make_release.py 1.0.0

X86MSX 의 `newmsx vX.Y.Z` 폴더와 같은 구성 (전체파일 = USB 에 복사할 것 전부, USB추가파일 = 거기서 루트 라이선스 글만 뺀 것): X86SPC_R<첫판>/v<판>/{사용자용, 개발자용, 개인판}
"""
import datetime, glob, hashlib, io, os, shutil, struct, subprocess, sys, tempfile, zipfile

V = sys.argv[1]

# 읽어주세요.txt 의 "이번 판에서 달라진 것" — 새 판마다 맨 위에 더한다
CHANGES = """1.3.0 (2026-12-28)
  - 상태를 목록에서 불러올 때 리셋되던 것, X1 새 테이프의 SAVE 가 사라지던 것, 끌 때 설정이 저장되지 않던 것을 고침.
  - 동적 VHD 는 받지 않음(파일이 망가지던 것). X1 에서 쓰기 보호 디스크를 지킴.
  - USB 저장에 실패하면 내용을 남기고 다시 씀. 꺼내기·끄기는 한 번 막고 알림.
  - 같은 디스크를 두 드라이브에 넣으면 뒤의 것은 쓰기 보호.
  - 키 편집에서 Shift·Ctrl·Alt 를 걸 수 있음. 도움말 갱신.
  - 헤드폰 꽂기·뽑기와 멈춤 때 무음 처리를 이음.
  - 터치패드·마우스 코드를 뺌.
1.2.0 (2026-12-28)
  - X1 turbo 하드 디스크 (파일 메뉴, Storage Device\\HARDDISK), 본체 스위치 (하드 자동 부팅 DIP 등), X1 앞면 단추.
  - 테이프 SAVE 를 파일로 남김. WAV 테이프, 7z·lzh 읽기.
  - 속도 1/2/4/최대, 테이프·디스크 빠르게 읽기 (처음 값은 끔).
  - 화면 저장 (PrtSc), 소리 저장 (왼쪽 Shift+F7), 모니터 색, 스캔라인, 화면 비율.
  - 상태 저장 여러 칸, 도움말 창, 모든 기종의 키 편집.
  - 디스크·하드 디스크 접근 소리와 믹서 띠. 마우스·터치패드 설정은 뺌 (조이스틱 창만).
  - X1 turbo 패드→키의 처음 값이 "끔" (방향키를 쓰려면 본체 스위치에서 고름).
1.1.0 (2026-12-28)
  - SPC-1500, Sharp X1, X1 turbo 를 더함 (메뉴 > 옵션 > 기종).
  - X86MSX 식 카세트 창·디스크 창, zip 안의 테이프·디스크 읽기.
  - 시스템 보기 (CPU·메모리·디스크), 열 막기 (Intel: 뜨거우면 CPU 속도를 낮춤).
  - 파일 메뉴에 SPC 리부팅·PC 리부팅.
  - 조이스틱 창 (메뉴 > 옵션 > 조이스틱): 포트마다 키보드·게임패드 고르기, 키 바꾸기, 눌러 보는 시험 칸.
  - 믹서 창 (메뉴 > 옵션 > 믹서): PSG·FM·테이프 소리·디스크 접근 소리·마스터 음량, 좌우, 노트북 스피커 보정.
  - 테이프를 읽는 소리가 끝까지 남 (끄려면 믹서의 "테이프 소리").
1.0.0 (2026-12-27)
  - Rust 판 첫 정식 판. 0.0.1 시험판과 기능은 같고 판 번호와 배포 구성을 정리함.
"""
R = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TOP = os.path.dirname(R)
TAG = "x86spc-r-v" + V
DAY = datetime.date.today().strftime("%Y%m%d")
OUT = os.path.join(TOP, "X86SPC_R" + V.split(".")[0] + ".0.0", "v" + V)
EFI = os.path.join(R, "target", "x86_64-unknown-uefi", "release", "x86spc.efi")
GIT = ["git", "-c", "safe.directory=*", "-c", "core.autocrlf=true", "-C", TOP]

if os.path.exists(OUT):
    sys.exit("이미 있음: " + OUT)
efi = open(EFI, "rb").read()
# [DIAG] 개발자용 EFI (docs/18): cargo build ... --features diag --target-dir target/diag
DIAG_EFI = os.path.join(R, "target", "diag", "x86_64-unknown-uefi", "release", "x86spc.efi")
if not os.path.exists(DIAG_EFI) or os.path.getmtime(DIAG_EFI) < os.path.getmtime(EFI) - 3600:
    sys.exit("개발자용 EFI 가 없거나 오래됨: " + DIAG_EFI)
diag_efi = open(DIAG_EFI, "rb").read()
diag_sha = hashlib.sha256(diag_efi).hexdigest().upper()
sha = hashlib.sha256(efi).hexdigest().upper()
commit = subprocess.check_output(GIT + ["rev-parse", "--short", TAG + "^{commit}"]).decode().strip()

def text(s):
    return s.replace("\n", "\r\n").encode("utf-8-sig")

GUIDE = f"""X86SPC R{V} (Rust 판) - {DAY[:4]}-{DAY[4:6]}-{DAY[6:]}
=====================================================

삼성 SPC-1000·SPC-1500, Sharp X1·X1 turbo 를 x86-64 UEFI PC 에서 운영체제 없이 바로 실행합니다.
실기는 Lenovo V14 에서 부팅까지 확인했습니다. 세부 기능은 아직 다 확인하지 않았습니다.

구성 (전체파일 zip 을 푼 것 = USB 루트에 복사할 것 전부)
  EFI\\BOOT\\BOOTX64.EFI     본체 ({len(efi):,} B, SHA-256 {sha})
  Machines\\<기종>\\          ROM 을 넣는 폴더 (ROM 은 들어 있지 않습니다)
  DRV\\<종류>\\<칩>\\          장치 드라이버 블록 (BOARD, SOUND)
  fonts\\                    메뉴 글꼴과 라이선스
  Storage Device\\CAS, DISK   테이프와 디스크를 넣는 폴더 (HARDDISK = 하드 이미지, ROMS = ROM 카트리지)
  Screenshots, Audio, States 화면 저장·소리 저장·상태 저장이 쓰는 폴더
  x86spc.ini.예시             설정 예시 (X86SPC.INI 는 메뉴에서 바꾸면 만들어집니다)

설치
  1. img zip 을 풀어 나온 .img 를 USB 에 쓰거나, 전체파일 zip 을 FAT32 USB 맨 위에 풉니다.
     X86MSX 가 든 스틱과 섞지 마세요 (같은 폴더 이름을 써서 덮어써집니다).
  2. 쓰던 USB 는 USB추가파일 zip 을 덮어씁니다 (설정은 남습니다).
  3. ROM 을 넣습니다.
       Machines\\SPC-1000\\spcall.rom   32 KB, 꼭 필요
       Machines\\SPC-1000\\MC6847.ROM   글자 모양 (선택)
       Machines\\SPC-1000\\sd725a.bin   디스크를 쓸 때
     다른 기종은 아래 파일이 다 있어야 메뉴에서 고를 수 있습니다.
       Machines\\SPC-1500\\   ipl.rom, basic.rom, ss150fnt.bin ~ ss153fnt.bin
       Machines\\X1\\         ipl.rom, ank8.rom, ank16.rom
       Machines\\X1turbo\\    ipl.rom, ank8.rom, ank16.rom (한자는 kanji1.rom ~ kanji4.rom)
  4. PC 펌웨어에서 Secure Boot 를 끄고 USB 로 부팅합니다.
     BitLocker 를 쓰는 PC 는 복구 키를 먼저 챙기세요.

키
  SPC-1000 첫 화면 B = BASIC      F10 메뉴      F8 / F9 상태 저장 / 불러오기
  F11 SPC 리부팅                  F12 전원 끄기
  PrtSc 화면 저장 (Screenshots)    왼쪽 Shift+F7 소리 저장 (Audio)
  SPC-1500 첫 화면 F 디스크, R BASIC, C 카세트      X1 은 F 뒤에 드라이브 번호 0

테이프(.cas .tap .wav)와 디스크(.dsk .d88 .2d), 그것이 든 .zip .7z .lzh 를 메뉴 > 파일에서 고릅니다.
문제가 나면 USB 의 X86SPC.LOG 를 전해 주세요.

이번 판에서 달라진 것
{CHANGES}
라이선스: GPL-3.0-or-later (LICENSE.txt, THIRD-PARTY-NOTICES.txt)
소스: https://github.com/taewoo725-maker/x86spc
"""

INI = "Volume=100\nVdpUnit=1\nTapeDir=Storage Device\\CAS\nDiskDir=Storage Device\\DISK\n"

LICENSES = {
    "LICENSE.txt": open(os.path.join(R, "LICENSE"), "rb").read(),
    "THIRD-PARTY-NOTICES.txt": open(os.path.join(R, "THIRD-PARTY-NOTICES.txt"), "rb").read(),
    "LICENSE-Galmuri-font.txt": open(os.path.join(R, "crates/title/data/LICENSE-Galmuri-OFL.txt"), "rb").read(),
}

# USB 에 들어가는 것 (ROM·게임 없음)
usb = {"EFI/BOOT/BOOTX64.EFI": efi}
for d in ("DRV", "fonts"):
    for f in sorted(glob.glob(os.path.join(R, "usb", d, "**", "*"), recursive=True)):
        if os.path.isfile(f) and os.sep + "TOUCH" + os.sep not in f:  # 터치패드는 뺌 (2026-12-28)
            usb[os.path.relpath(f, os.path.join(R, "usb")).replace(os.sep, "/")] = open(f, "rb").read()
# usb/DRV·fonts 는 저장소에 없다 (docs/17 §2.3) — 빠진 채로 묶지 않게
for need in ("DRV/", "fonts/"):
    if not any(k.startswith(need) for k in usb):
        sys.exit(f"usb/{need} 가 비어 있음 — docs/17 §2.3 대로 먼저 채우세요")
usb["읽어주세요.txt"] = text(GUIDE)
usb["x86spc.ini.예시"] = INI.replace("\n", "\r\n").encode()
MACHINES = ["SPC-1000", "SPC-1500", "X1", "X1turbo"]
DIRS = [*("Machines/" + m for m in MACHINES), "Storage Device/CAS", "Storage Device/DISK", "Storage Device/HARDDISK", "Storage Device/ROMS", "States", "Screenshots", "Audio"]
full = {**usb, **LICENSES}

def zip_tree(path, files):
    with zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED) as z:
        for d in DIRS:
            z.writestr(d + "/", b"")
        for name, data in sorted(files.items()):
            z.writestr(name, data)

def image_zip(path, name, content):
    """64 MiB MBR + FAT32 (C 판 mkimage.py 와 같은 모양)"""
    lba, total = 2048, 64 * 2048
    with tempfile.TemporaryDirectory() as tmp:
        part = os.path.join(tmp, "part.img")
        with open(part, "wb") as f:
            f.truncate((total - lba) * 512)
        subprocess.run(["mkfs.fat", "-F", "32", "-s", "1", "-h", str(lba), "-n", "X86SPC", part], check=True, stdout=subprocess.DEVNULL)
        env = dict(os.environ, MTOOLS_SKIP_CHECK="1", LANG="C.UTF-8", LC_ALL="C.UTF-8")
        def mt(*a):
            subprocess.run(a, check=True, env=env, stdout=subprocess.DEVNULL)
        made = set()
        def mkdir(d):
            parts = d.split("/")
            for i in range(1, len(parts) + 1):
                p = "/".join(parts[:i])
                if p not in made:
                    mt("mmd", "-i", part, "::/" + p)
                    made.add(p)
        for d in DIRS:
            mkdir(d)
        for n, (dst, data) in enumerate(sorted(content.items())):
            if "/" in dst:
                mkdir(dst.rsplit("/", 1)[0])
            src = os.path.join(tmp, f"f{n}")
            open(src, "wb").write(data)
            mt("mcopy", "-i", part, src, "::/" + dst)
        head = bytearray(lba * 512)
        chs = b"\xfe\xff\xff"
        head[0x1BE:0x1CE] = b"\x80" + chs + b"\x0c" + chs + struct.pack("<II", lba, total - lba)
        head[510:512] = b"\x55\xaa"
        img = os.path.join(tmp, name)
        with open(img, "wb") as f:
            f.write(head)
            f.write(open(part, "rb").read())
        with zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED) as z:
            z.write(img, name)

user, dev, mine = (os.path.join(OUT, n) for n in ("사용자용", "개발자용", "개인판"))
for d, data in ((user, efi), (dev, diag_efi)):
    os.makedirs(d)
    open(os.path.join(d, "BOOTX64.EFI"), "wb").write(data)

# 사용자용
open(os.path.join(user, "EFI_정보.txt"), "wb").write(text(f"제품판 BOOTX64.EFI {len(efi)} 바이트\nSHA-256 {sha}\nX86SPC R{V} (소스 커밋 {commit}).\n"))
for n, data in LICENSES.items():
    open(os.path.join(user, n), "wb").write(data)
open(os.path.join(user, "읽어주세요.txt"), "wb").write(usb["읽어주세요.txt"])
zip_tree(os.path.join(user, f"X86SPC_v{V}_전체파일_{DAY}.zip"), full)
zip_tree(os.path.join(user, f"X86SPC_v{V}_USB추가파일_{DAY}.zip"), usb)
image_zip(os.path.join(user, f"X86SPC_v{V}.img_{DAY}.zip"), f"X86SPC_v{V}.img", full)

# 개발자용
open(os.path.join(dev, "EFI_정보.txt"), "wb").write(text(
    f"시험판(개발자용) BOOTX64.EFI {len(diag_efi)} 바이트\nSHA-256 {diag_sha}\nX86SPC R{V} (소스 커밋 {commit}).\n"
    "오류 기록을 더 남기는 판 (feature diag). 문제가 나면 USB 의 X86SPC.LOG 를 본다. 설명: docs/18_진단기록.md\n"))
dev_full = {**full, "EFI/BOOT/BOOTX64.EFI": diag_efi}
for kind, files in (("전체파일", dev_full), ("USB추가파일", {**usb, "EFI/BOOT/BOOTX64.EFI": diag_efi})):
    zip_tree(os.path.join(dev, f"X86SPC_v{V}_시험판_{kind}_{DAY}.zip"), files)
image_zip(os.path.join(dev, f"X86SPC_v{V}_시험판.img_{DAY}.zip"), f"X86SPC_v{V}_시험판.img", dev_full)
subprocess.run(GIT + ["archive", "--format=zip", "-o", os.path.join(dev, f"X86SPC_src_v{V}_{DAY}.zip"), TAG], check=True)
# 제품소스 = 제품을 빌드하는 데 필요한 것만 (시험·도구·문서·QEMU 시험 블록을 뺌)
raw = subprocess.check_output(GIT + ["archive", "--format=zip", TAG + ":x86spc-r"])
with zipfile.ZipFile(io.BytesIO(raw)) as src, zipfile.ZipFile(os.path.join(dev, f"X86SPC_제품소스_v{V}_{DAY}.zip"), "w", zipfile.ZIP_DEFLATED) as out:
    for i in src.infolist():
        parts = i.filename.split("/")
        if parts[0] == "tools" or "tests" in parts or "fixtures" in parts or parts[:2] == ["drivers", "qemutest_sound_v1"]:
            continue
        out.writestr(i, src.read(i))
for name, doc in (("설계서", "docs/16_X86SPC_R_설계서.md"), ("인계", "docs/17_X86SPC_R_인계.md")):
    open(os.path.join(dev, f"X86SPC_{name}_v{V}_{DAY}.md"), "wb").write(subprocess.check_output(GIT + ["show", f"{TAG}:{doc}"]))

# 개인판: 풀어 놓은 USB 내용 + 가지고 있는 기종 ROM (남에게 주거나 올리지 않음)
for d in DIRS:
    os.makedirs(os.path.join(mine, d), exist_ok=True)
mine_files = dict(full)
if not os.path.exists(os.path.join(R, "usb", "Machines", "SPC-1000", "spcall.rom")):
    print("주의: ROM 이 없어 개인판에 ROM 이 들어가지 않음")
for m in MACHINES:
    for f in glob.glob(os.path.join(R, "usb", "Machines", m, "*")):
        if not f.lower().endswith(".ini"):
            mine_files[f"Machines/{m}/" + os.path.basename(f)] = open(f, "rb").read()
mine_files["나의개인판_읽어주세요.txt"] = text(
    f"나의 개인판 — X86SPC R{V} ({DAY})\n남에게 주거나 GitHub·릴리스에 올리지 말 것 (ROM 이 들어 있음).\n\n"
    f"바탕: 사용자용 {V} 전체파일 (EFI SHA-256 앞 {sha[:16]}).\n더한 것: Machines\\<기종>\\ 의 ROM·디스크 카드 펌웨어.\n"
    "넣지 않은 것: 시험판, 게임 테이프·디스크.\n\n쓰는 법: 이 폴더 안의 것을 USB 루트에 복사.\n")
for name, data in mine_files.items():
    p = os.path.join(mine, name)
    os.makedirs(os.path.dirname(p), exist_ok=True)
    open(p, "wb").write(data)
print("made", OUT)
