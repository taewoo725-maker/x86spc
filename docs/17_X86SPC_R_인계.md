# X86SPC R 인계 문서

처음 오는 컴퓨터라면 **§2** 부터.

**집에서든 회사에서든 이 문서를 보고 시작합니다.** Claude 에게: "docs\17_X86SPC_R_인계.md 읽고 이어서 해"

## 1. 지금 상태

| 항목 | 값 |
|---|---|
| 판 | **R1.3.0** (2026-12-28, 네 기종. 태그 `x86spc-r-v1.3.0`) |
| 시험 | PC 시험 두 묶음 통과. 1.1.0·1.2.0 은 QEMU 전체 시험을 **하지 않음**(사용자 요청). 메뉴·믹서·조이스틱 창은 QEMU 화면으로 확인. 실기: Lenovo V14 에서 개발자용 부팅 확인(2026-12-28), 세부 기능은 확인 중 |
| GitHub | <https://github.com/taewoo725-maker/x86spc> (public). GitHub 릴리스 최신은 `x86spc-r-v1.3.0` |
| 판 폴더 | `X86SPC_R1.0.0\v1.0.0\`, `v1.1.0\`, `v1.2.0\`, `v1.3.0\` (사용자용·개발자용·개인판). **저장소에 없음** — 만든 PC 에만 있음 |
| C 판 | 0.13.11. 별도 (`docs\12_인계.md`) |

## 2. 다른 컴퓨터에서 시작할 때 (집·회사·새 PC 어디서나)

**SPC-1000 만이면 가져갈 것은 ROM 3개** (`spcall.rom`, `MC6847.ROM`, `sd725a.bin`). 다른 기종을 쓰거나 개인판까지 만들려면 `usb\Machines\<기종>\` 의 ROM 을 모두 가져간다. 나머지는 모두 인터넷에서 받는다.

### 2.1 도구 설치 (없는 것만, PowerShell)
```powershell
winget install --id Git.Git -e
```
```powershell
winget install --id Rustlang.Rustup -e
```
```powershell
winget install --id GitHub.cli -e
```
설치한 뒤에는 PowerShell 창을 새로 연다. Rust 빌드에 링커 오류가 나면 "Visual Studio Build Tools (C++)" 를 설치한다. 외부 크레이트는 없다.

QEMU 시험과 판 폴더 만들기에만 WSL 이 필요하다 (설치 뒤 다시 시작):
```powershell
wsl --install -d Ubuntu
```
```powershell
wsl sudo apt-get update
```
```powershell
wsl sudo apt-get install -y dosfstools mtools qemu-system-x86 ovmf python3 git
```

### 2.2 받기
**2026-12-27 전에 받아 둔 옛 폴더에서는 pull·push 하지 말 것.** 이력을 다시 써서, 옛 폴더에서 push 하면 지운 개인 정보가 되살아난다. 옛 폴더는 이름을 바꿔 둔다.

```powershell
git clone https://github.com/taewoo725-maker/x86spc.git SPC-1000
```
```powershell
cd SPC-1000
```

### 2.3 준비 (한 번에)
`D:\ROM` 은 ROM 3개를 둔 폴더로 바꾼다.
```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File x86spc-r\tools\setup.ps1 -RomDir D:\ROM
```
커밋 이메일 설정, 저장소에 없는 `usb\DRV`·`usb\fonts` 채우기(GitHub 릴리스에서, 해시 확인), ROM 복사, 도구 확인을 한다.

push 하려면 한 번 로그인한다:
```powershell
gh auth login
```

### 2.4 저장소에 없는 것
| 없는 것 | 설명 |
|---|---|
| ROM | 직접 가져간다. 저장소·릴리스에 올리지 않는다 |
| 판 폴더, `spc자료\`, `자료보관\` | 처음 만든 집 PC 에만 있음. 판 폴더는 `make_release.py` 로 다시 만들 수 있음 |
| X86MSX 저장소 | 드라이버를 새로 가져올 때만 (`tools\drv_sync.py`, 비공개 저장소) |
| Claude 의 기억 | PC 마다 따로. 필요한 것은 이 문서와 `CLAUDE.md` 에 적는다 |

### 2.5 Claude 로 이어서
저장소 폴더에서 Claude 를 열고: **"docs\17_X86SPC_R_인계.md 읽고 이어서 해"**

### 2.6 일을 마칠 때 (다른 PC 에서 이어 하려면 꼭)
"하루 기록"을 적고 → 커밋 → **push**. push 하지 않은 것은 다른 PC 에서 보이지 않는다.

## 3. 빌드·시험
```powershell
cd x86spc-r
```
```powershell
cargo build --release -p app --target x86_64-unknown-uefi
```
```powershell
cargo test
```
```powershell
cargo test -p ui -p unzip
```
```powershell
Copy-Item target\x86_64-unknown-uefi\release\x86spc.efi usb\EFI\BOOT\BOOTX64.EFI
```
QEMU 두루 시험 (WSL, `x86spc-r` 에서. 수십 분 걸린다. 이름 일부를 뒤에 붙이면 그것만):
```
python3 tools/qemu_matrix.py
```

## 4. 판 내는 순서 (X86MSX 방식)
1. `x86spc-r\Cargo.toml` 판 올림, `tools\make_release.py` 의 `CHANGES` 맨 위에 달라진 것, 이 문서의 상태 표·하루 기록, `X86SPC_진행상황.md` 한 줄
2. 빌드·PC 시험·QEMU 시험
3. 커밋 → `git tag -a x86spc-r-vX.Y.Z -m X86SPC_RX.Y.Z`
4. 판 폴더 만들기 (WSL, `x86spc-r` 에서): `python3 tools/make_release.py X.Y.Z`
   - `X86SPC_R1.0.0\vX.Y.Z\` 아래 사용자용·개발자용·개인판. 이미 있으면 덮어쓰지 않는다
   - **개발자용은 오류 기록판**([18](18_진단기록.md)): `cargo build --release -p app --features diag --target x86_64-unknown-uefi --target-dir target/diag` 를 판 폴더 만들기 전에 돌린다
5. 확인: 제품소스 zip 을 풀어 빌드되는지, 사용자용·개발자용에 ROM·게임이 0개인지
6. **D: 에도 저장** (집 PC): `powershell -NoProfile -ExecutionPolicy Bypass -File x86spc-r\tools\sync_d.ps1` — `D:\에뮬만들기\SPC-1000` 에 커밋·태그, `x86spc-r\usb`, 판 폴더를 똑같이 저장. 판을 내지 않아도 커밋한 날은 돌린다
7. push·GitHub 릴리스는 **시키실 때만**. GitHub 에는 사용자용 zip 3개를 `X86SPC-R_vX.Y.Z_usb.zip`(전체파일)·`_usb_update.zip`(USB추가파일)·`_img.zip` 이름으로 올린다. 올린 뒤 받은 파일의 해시를 폴더 것과 대조

### 판마다 두는 곳 (사용자 지시, 2026-12-28)
| 판 | GitHub 릴리스 | H: | D: | USB 스틱 |
|---|---|---|---|---|
| 사용자용 | 올린다 (이것만) | O | O | - |
| 개발자용 | 올리지 않는다 | O | O | O (USB추가파일 zip 을 덮어씀) |
| 개인판 | 올리지 않는다 | O | O | - |

## 5. 지킬 것
- 커밋 이메일은 GitHub noreply 주소. 문서·스크립트에 개인 경로를 적지 않는다.
- ROM·게임은 저장소와 사용자용·개발자용에 넣지 않는다. **개인판은 남에게 주거나 올리지 않는다.**
- 드라이버 블록은 X86MSX 와 같이 쓴다 (`docs\14` §12). X86MSX 저장소는 읽기만.
- USB 오디오 되꽂기 버그(`io-usb/src/xhci/audio.rs`)는 여기서만 고침 — X86MSX 쪽에도 있음 (`docs\14` §16).

### 집 PC 의 폴더 배치 (2026-12-27 저녁부터)
C 판 소스 `x86spc1000\`, `x86spc\`, 옛 판 폴더들은 H: 와 D: 모두 **`X86SPC 0.0.0\` 안으로 옮겨져 있다.** 그래서 git 에는 `x86spc1000/` 이 삭제된 것으로 보인다.
- **`git add -A` 나 `git commit -a` 를 하지 말 것** (C 판 소스가 저장소에서 지워진다). 파일을 골라서 add 한다.
- 저장소(GitHub)에는 `x86spc1000/` 이 그대로 있다. 새로 clone 하면 정상.
- `tools/qemu_matrix.py` 는 옮긴 자리(`X86SPC 0.0.0\x86spc1000`)를 찾아 돈다. `tools/qemu_stage2.py` 와 `tools/golden` 은 옛 자리만 보므로 이 PC 에서는 안 돈다.

## 6. 문서
설계 [16](16_X86SPC_R_설계서.md) · 기획·경과 [14](14_X86SPC_R_기획안.md) · 실기 확인 순서 [15](15_X86SPC_R_실기확인.md) · 버전 규칙 [07](07_버전관리.md)

## 7. 다음에 할 일
1. **실기에서 세부 기능 확인** (`docs\15`): 테이프 SAVE, 상태 여러 칸, 화면·소리 저장, 하드 디스크 부팅, ROM 카트리지
2. X1 디스크로 부팅 확인, X1 패드 조정
3. 범위 밖 코드(유선랜·무선·MIDI·카메라) 지울지 결정 ([19](19_검토_20261228.md))

알려진 것: GitHub 에는 다시 쓰기 전 커밋이 번호를 알면 아직 열린다 (2026-12-27, 그대로 두기로 함).

## 8. 하루 기록 (새 날이 위)

### 2026-12-30 (집) — SPC-1000 미비점 목록

- meesokim/spc1000 과 대조해 CP/M·FDD 중심 미비점을 [20](20_SPC1000_미비점.md) 에 정리 (코드 대조)
- Rust 판에서 meesokim CP/M 2.2 부팅·`DIR`·`STAT` 확인, `ERA`·웜부트는 BIOS 차이로 멈춤 ([20](20_SPC1000_미비점.md) §5). 시험기 `spc-core/examples/cpmboot.rs`
- 원본 BIOS 결함 5개를 고치는 `tools/patch_cpm_bios.py`, `tools/mkcpmdisk.py` 추가. 고친 디스크에서 지우기·복사·웜부트·B 드라이브 확인 (Rust 코어, 앱·실기는 아직)
- **빈 디스크 만들기**(파일 ▶ 새 디스크 A/B)와 **SPC D88 저장**. PC 시험 통과, QEMU 는 새 시나리오 `disk_new_d88` 과 키보드 4구성(PS/2·EHCI·SATA+PS/2·허브) 통과
- QEMU 가 사용자 계정에서 KVM 권한이 없어 `wsl -u root` 로 돌림. 약 10회 중 2회 ROM 이 있는데 `ROM not found`(원인 모름, 다시 돌리면 통과), 1회 펌웨어가 USB 를 못 읽음
- **노트북 내장 키보드가 안 되던 것 고침** (IdeaPad 80TV): USB 키보드가 잡히면(로지텍 무선 수신기 포함) PS/2 를 켜지 않았음 → 늘 켬. QEMU `kbd_both` 로 재현(고치기 전 실패) 후 통과. **실기 확인함 (2026-12-30, 80TV: 내장 키보드 됨)**
- 같은 로그에서 시작 4초 뒤 USB 스틱 전송 오류(`disk command failed`) — 키보드 수신기와 스틱이 같은 허브. 원인 미확인
- **USB 키보드 2개 고침**: 키보드를 하나만 잡아, 키보드로도 보이는 장치(무선 수신기 등)가 먼저면 진짜 키보드가 버려짐(`HID device kind`) → 2개까지. QEMU `two_kbd_drop_*` 로 재현 후 통과, 실기 확인 전
- **화면 "테두리 없이 크게"** (처음 값): 테두리를 빼고 글자 자리만 정수배(1920x1080 에서 1280x960). INI 에 `Aspect=3` 이 있으면 메뉴 옵션 ▶ 화면 비율에서 고름
- VDP-UNIT(TMS9918A) 점검: 시험 6개 추가, 모두 통과. 표시를 끄면 본체 화면으로 바뀌어 게임에 따라 깜빡일 수 있음(C 판 결정 그대로)
- QEMU 간헐 실패(펌웨어가 USB 를 못 읽음·`ROM not found`, 이때 `usb: not taken over`) 가 여러 번 — 원인 미확인

### 2026-12-28 (집) — 입력 장치 창·믹서, 1.1.0

- **조이스틱 창** (옵션 ▶ `조이스틱...`): X86MSX 입력 장치 창의 **조이스틱 탭만**(`crates/ui/src/input.rs`, 모델 `joyin.rs`). 색만 X86SPC 것
- **마우스·터치패드는 넣지 않음** (사용자: "조이스틱만 되면 된다"). GitHub 의 1.1.0 릴리스 파일에는 마우스 탭이 아직 들어 있음
- **믹서** (옵션 ▶ `믹서...`): `mixwin.rs` 를 옮김(PSG·FM·테이프 소리·마스터, 좌우, 스피커 보정 `spkfx.rs`). 마우스 조작·세부 믹서는 안 옮김
- **디스크 소리**: 드라이브 모터가 도는 동안 0.1초마다 "톡"(`Sound::disk_tick`), 믹서 "디스크 소리" 띠. 새로 만든 소리(녹음 아님). 하드 디스크는 이 에뮬레이터에 없어 소리도 없음. 1.1.0 릴리스 뒤에 넣음
- **X1 turbo 하드 디스크**: 파일 → 하드 디스크 넣기/빼기 (`Storage Device\HARDDISK`, .hdd .hdf .img .vhd .dat, 64MB 까지, 드라이브 0 하나). 이미지는 메모리에 읽고 쓴 부분만 파일에 되씀. 고른 파일은 INI `HardDisk`. 믹서 "하드 소리" 띠. **진짜 하드 이미지가 없어 부팅·화면은 확인 못 함** (SASI 쓰기 시험만)
- **전체 검토** (2026-12-28): 오류·모순·필요 없는 코드 목록은 [19](19_검토_20261228.md).
- 판 1.3.0 냄 (아래 검토 오류 고침까지. 개발자용은 이번부터 진단판)
- **검토 오류 고침·코드 정리** (2026-12-28): 19 의 1·2장 오류를 고치고, 안 쓰는 코드(A)와 터치패드·마우스를 지움(약 11,700줄). USB 저장이 실패하면 꺼내기·끄기를 한 번 막고 알림(새 동작). PC 시험 전체, QEMU 는 부팅·USB/PS2 키보드만. 실기 미확인: PS/2 키보드, 헤드폰 전환
- **개발자용 오류 기록** (2026-12-28, 1.2.0 뒤): feature `diag`, [18](18_진단기록.md). 표시 `[DIAG]` 로 지울 수 있게. 스틱에 개발자용을 넣음. QEMU 로 부팅·패닉 화면 확인, 다음 부팅에 패닉 글이 옮겨지는 것과 실기는 미확인
- **빠진 기능 채우기** (2026-12-28, 1.1.0 릴리스 뒤, push 함·릴리스는 안 냄): 테이프 SAVE 를 파일로(SPC `SAVE_nnn.cas`, X1 "새 테이프") · 본체 스위치(하드 자동 부팅 DIP, SPC-1500 DIP, FM 보드, ROM 카드, 패드→키, X1 앞면 단추, X1 테이프 소리) · 속도 1/2/4/최대와 테이프·디스크 빠르게 읽기(둘 다 처음 값 끔) · WAV/7z/lzh · 화면 저장(PNG)·소리 저장(WAV)·모니터 색·스캔라인·화면 비율 · 상태 여러 칸·X1 FM 상태·키 편집 전 기종·도움말 창. **실기·QEMU 로는 메뉴 화면만 봄, 기능은 PC 시험·빌드까지**
- 안 한 것: 영상 녹화, USB 전체 용량 쓰기, 화면 필터(밝기·Hq2x 등), PMArc·LArc·ARJ
- 키보드 틱은 넣었다가 사용자 요청으로 뺌
- **테이프 소리**: 2초 제한을 없앰(사용자 요청). 끄는 곳은 믹서의 "테이프 소리". `Psg::tone_vol`·`click_vol`
- 사용자 원칙: **"가져와라"고 하면 원본 그대로 가져온다.** 마음대로 빼거나 더하지 않는다
- 판 1.1.0 냄 (GitHub 릴리스 게시)
- 판 1.2.0 냄 (위 "빠진 기능 채우기"까지. GitHub 릴리스 게시, PC 시험만)

### 2026-12-27 (집) — Rust 판 마무리, 공개, 1.0.0

**① Rust 판 QEMU 두루 시험과 고침** (`docs\14` §16)
- 고친 것: PS/2 키 입력이 대부분 빠짐 · 깨진 상태 파일로 멈춤(확인값 추가, 상태 판 2) · 글꼴 없을 때 `F8` 이 안 보이는 창을 엶 · ROM 크기가 틀리면 바로 꺼짐
- **USB 오디오와 USB 게임패드는 드라이버만 있고 앱에 연결이 안 되어 있었음** → 연결. USB 오디오를 다시 꽂으면 안 붙던 버그도 고침(X86MSX 에도 있는 버그, 그쪽은 안 고침)
- 결과: 255 항목 통과(1.0.0 에서는 270 항목), 20분 연속 가동 이상 없음

**② 부팅 타이틀** (`docs\14` §17): X86MSX 타이틀을 옮기고 책상 위 컴퓨터만 SPC-1000 으로. "이대로 좋아" 확인받음. QEMU 39/39. X86MSX 쪽이 당시 커밋 전이었으므로 그쪽이 바뀌면 `titleboot.rs` 를 다시 맞출 것

**③ README·공개·시험 릴리스**
- 저장소 첫 화면 `README.md` 새로 씀, MSX 설명이 남아 있던 `x86spc1000/README*.md` 고침, Rust 판 제3자 고지 추가
- 저장소를 **public** 으로 바꿈
- GitHub 사전 릴리스 `x86spc-r-v0.0.1` (ROM·게임 없는 USB zip)

**④ C 판 시험 스틱(`x86spc1000`) 정리**
- MSX 용 `Databases`, `SRAM`, `Machines\Shared Roms`, `Icons\BADGE_*.png` 를 빼서 `자료보관\USB_I_정리_2026-12-27\` 로 옮김(집 PC)
- `Audio`·`Video`·`Screenshots`·`Printer` 는 저장 기능이 쓰는 폴더라 다시 만듦
- 정리한 스틱으로 부팅해 보지는 않음. **C 판 `tools/mkimage.py` 는 아직 위 MSX 폴더를 이미지에 넣음** (고칠지 물었고 답 없음)

**⑤ 개인 정보 삭제 (이력 다시 씀)**
- 회사 PC 사용자 이름(→ `user`), 개인 이메일·PC 이름(→ noreply), turbo R 본체 사진을 전체 이력에서 지우고 강제 push. 새로 받아 확인함
- 백업: `자료보관\git_백업_2026-12-27.bundle` (집 PC)
- 옛 커밋은 번호를 알면 GitHub 에서 아직 열림 → 저장소를 지우고 새로 만드는 대신 **그대로 두기로** 함

**⑥ 판 R1.0.0**
- 판 번호 1.0.0, PC 시험 456 통과, QEMU 전체 시험 270 통과(실패 0)
- 판 폴더는 X86MSX `newmsx vX.Y.Z` 와 같은 구성(사용자용·개발자용·개인판). "MSX 에뮬레이터 Rust" 방에 만드는 법을 물어 반영: 전체파일/USB추가파일 차이, 제품소스는 빌드에 필요한 것만, 문서는 그 시점 사본, 개인판은 ROM 포함·게임 제외
- **H: 뿐 아니라 D: (`D:\에뮬만들기\SPC-1000`) 에도 저장** (`tools/sync_d.ps1`). D: 사본은 이력을 다시 쓰기 전 상태였어서 새 이력으로 맞춤
- 확인: 제품소스 zip 빌드, 새 clone 에서 `setup.ps1`·빌드·PC 시험 456 통과. 저녁에 C 판 폴더들이 `X86SPC 0.0.0\` 로 옮겨짐(§5 아래)
- **GitHub 릴리스 게시**: `x86spc-r-v1.0.0` (Latest). 올린 것은 사용자용 zip 3개를 영어 이름으로 — `X86SPC-R_v1.0.0_usb.zip`, `_usb_update.zip`, `_img.zip`. 해시 대조 같음
- **시험 스틱 I: (x86spc1000) 에 R1.0.0 개인판을 넣음** — 실기 부팅은 아직. C 판 부팅 파일은 `EFI\BOOT\BOOTX64_C.EFI`, 설정은 `x86spc_C.ini` 로 남김(Rust 판이 `x86spc.ini` 를 다시 씀). 넣기 전 전체 백업 `자료보관\USB_I_1.0.0_넣기전_2026-12-27\` (집 PC)
- 새 문서: 설계서 `docs\16`, 이 인계 문서. 도구: `x86spc-r/tools/make_release.py`

**⑦ 카세트 창·디스크 창, zip (1.0.0 뒤, 판 번호는 아직 안 올림)**
- X86MSX `shell` 의 `tapewin.rs`·`diskwin.rs` 를 `x86spc-r/crates/ui/src/tape.rs`·`disk.rs` 로 옮김(움직임·모양 그대로, 글꼴·창 틀만 바꿈). 메뉴 파일 ▶ `카세트...`·`디스크...`. 테이프가 도는 동안 작은 녹음기 표시
- 새 크레이트 `crates/unzip` (X86MSX `zipx.rs`·`gunzip.rs` 복사). zip 안의 `.tap/.cas`, `.dsk/.d88` 을 넣음. 여러 장이면 `F3` 다음 디스크. **zip 속 디스크는 쓰기 보호**(되쓰지 않음)
- 기본 폴더: 테이프 `Storage Device\CAS`, 디스크 `Storage Device\DISK` (마지막에 고른 폴더가 있으면 그곳)
- 최근 파일 8개씩 `X86SPC.INI` (`TapeRecent=`·`DiskRecent=`)
- 없는 것: 마우스, 녹음·빨리감기 단추(그림만), 7z, zip 속 wav
- 테이프 읽는 소리는 넣거나 되감은 뒤 처음 2초만 (모터가 다시 켜져도 안 남)
- **시스템 보기**(옵션 ▶ `시스템 보기 (CPU)...`): X86MSX `sysview.rs` 의 성능 탭을 `crates/ui/src/sys.rs`·`app/src/perf.rs` 로. CPU 코어별·메모리·디스크, 떠 있는 동안 기계는 계속 돎. 배치(책상 그림) 탭은 안 옮김

**⑧ SPC-1500·X1·X1 turbo**
- 코어 `crates/spc1500-core`, `crates/x1-core` (별도 세션 두 개로 C 판에서 옮김, 화면·CPU·소리 해시가 C 와 같음. X1 은 디스크 358개 포함). YM2151 은 Nuked OPM(LGPL) 옮김 — 고지 추가
- 앱: `app/src/machine.rs` 가 네 기종을 같은 모양으로 다룸. 메뉴 옵션 ▶ `기종`, `X86SPC.INI` 의 `Machine=`. ROM 이 없는 기종은 흐리게
- ROM 자리: `Machines\SPC-1500\` (`ipl.rom`, `basic.rom`, `ss150fnt.bin`~`ss153fnt.bin`), `Machines\X1\` (`ipl.rom`, `ank8.rom`, `ank16.rom`), `Machines\X1turbo\` (앞의 셋 + `kanji1.rom`~`kanji4.rom`)
- 상태 저장은 기종마다 따로(`States\SPC1500.STA` 등). VDP-UNIT·키 편집은 SPC-1000 만. X1 은 D88 만 읽어서 원시 `.dsk/.2d` 는 바꿔 넣고 쓰기 보호
- QEMU 확인: 네 기종 켜기·전환·상태 저장, SPC-1500 디스크(CP/M `dir`)·BASIC·테이프 `load`(Lode Runner), X1 테이프 읽기
- **확인 안 됨:** X1 디스크 부팅(앱에서), X1 turbo 의 게임, 실기

**⑩ 열 막기**
- X86MSX 와 같은 `hal::uefi::heat_guard` 를 1초마다 부름(`app/src/perf.rs`). 코드는 복사해 와 있었는데 SPC 앱이 안 부르고 있었음. 65℃ 이상 -4, 55℃ 이상 -2, 48℃ 아래 +1 (클럭 배수). Intel 실기에서만 (AMD·가상 머신은 안 함). 부팅 기록에 `heat: temp … cap …`
- **실기 확인 안 됨** (QEMU 는 온도를 못 읽음)

**⑨ 파일 메뉴의 리부팅**
- `SPC 리부팅`(화면 속 기계만 처음부터, `F11` 과 같음) / 줄 / `PC 리부팅`(디스크를 저장하고 PC 를 다시 시작) / `전원 끄기`. QEMU 에서 PC 리부팅 확인
- `cargo test` 만 하면 `ui`·`unzip` 시험은 안 돈다. `cargo test -p ui -p unzip` 도 돌릴 것 (⑧ 커밋에는 메뉴 시험 2개가 깨진 채 올라갔고 ⑨ 에서 고침)

### 2026-12-26 (집) — Rust 판 시작
- 0단계: X86MSX 1.0.2 의 플랫폼 층·드라이버를 복사(네트워크·MIDI 뺌), 기획안 `docs\14`
- 1단계 UEFI 뼈대·드라이버 켜는 순서 → 2단계 SPC-1000(C 판과 프레임 단위로 같음, ZEXALL 0) → 3단계 SD-725·VDP-UNIT → 4단계 X86MSX 식 메뉴·상태 저장·설정·키 편집기
- 부팅 기록 `X86SPC.LOG`, 실기 확인 순서 `docs\15`

### 그 전 (C 판, 2026-11)
날짜별 내용은 `X86SPC_진행상황.md`, 인계는 `docs\12_인계.md`.
