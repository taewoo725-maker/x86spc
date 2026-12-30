# X86SPC

**운영체제 없이 PC에서 바로 부팅하는 삼성 SPC-1000 에뮬레이터** — SPC-1500, 샤프 X1 · X1 turbo 도 함께

USB 메모리에 넣고 부팅하면 윈도우도 리눅스도 거치지 않고 그 시절 컴퓨터 화면이 뜹니다. x86-64 UEFI PC 에서 돕니다.

만드는데만 급급해서 오류나, 메뉴,디자인을 생각을 하지못했습니다.
하나하나 손질을 열심히 하고 있습니다.


![부팅 타이틀의 방 그림](x86spc-r/tools/title_room/room_preview.jpg)

## 두 가지 판

| | C 판 (`x86spc1000/`) | Rust 판 (`x86spc-r/`) |
|---|---|---|
| 판 번호 | 0.13.11 | R1.3.0 |
| 기종 | SPC-1000, SPC-1500, X1, X1 turbo | SPC-1000, SPC-1500, X1, X1 turbo |
| 상태 | 기능이 가장 많음 | 새로 쓰는 중. 실기 부팅 확인, 세부 기능은 확인 중 |

## Rust 판

X86MSX(Rust)의 USB·소리·드라이버 구조를 옮기고 SPC 계열 기계를 새로 얹었습니다.

- SPC-1000 본체, VDP-UNIT(TMS9918 카드), 디스크(SD-725, `.dsk`·`.d88`), 카세트(`.tap`·`.cas`)
- SPC-1500, X1, X1 turbo (메뉴 > 옵션 > 기종)
- X86MSX 식 메뉴·카세트 창·디스크 창, `.zip` 안의 파일, 상태 저장, 설정 저장, 여러 칸의 상태 저장, 키 편집기(모든 기종), 조이스틱 창, 믹서, 시스템 보기, 열 막기
- X1 turbo 하드 디스크·본체 스위치, 테이프 SAVE, WAV·7z·lzh, 속도 고르기, 화면·소리 저장, 모니터 색·스캔라인·화면 비율, 도움말 창
- USB 키보드·PS/2 키보드, USB 게임패드·키보드 조이스틱, 내장 HD Audio 또는 USB 오디오
- 부팅 타이틀

### 쓰는 법

1. [Releases](https://github.com/taewoo725-maker/x86spc/releases) 에서 `X86SPC-R_…_usb.zip` 을 받아 **FAT32 USB 메모리 맨 위에** 풉니다.
2. ROM 을 `Machines\기종이름\` 폴더에 넣습니다. ROM 은 배포물에 없으니 가지고 있는 것을 쓰세요.

   | 기종 (폴더) | 꼭 필요한 파일 | 있으면 쓰는 파일 |
   |---|---|---|
   | `SPC-1000` | `spcall.rom` (32 KB) | `MC6847.ROM` (글자 모양)<br>`sd725a.bin` (디스크) |
   | `SPC-1500` | `ipl.rom`<br>`basic.rom`<br>`ss150fnt.bin` `ss151fnt.bin`<br>`ss152fnt.bin` `ss153fnt.bin` | |
   | `X1` | `ipl.rom`<br>`ank8.rom` `ank16.rom` | |
   | `X1turbo` | `ipl.rom`<br>`ank8.rom` `ank16.rom` | `kanji1.rom` ~ `kanji4.rom` (한자) |

   **`SPC-1000\spcall.rom` 은 다른 기종만 쓰더라도 있어야 켜집니다.** 나머지는 쓰려는 기종의 것만 넣으면 되고, 파일이 갖춰진 기종만 메뉴에서 고를 수 있습니다.

3. PC 펌웨어에서 **Secure Boot 를 끄고** USB 로 부팅합니다. BitLocker 를 쓰는 PC 는 복구 키를 먼저 챙기세요.

| 키 | 하는 일 |
|---|---|
| 첫 화면에서 `B` | BASIC (디스크 카드가 있으면 `C` = CP/M) |
| `F10` | 메뉴 |
| `F8` / `F9` | 상태 저장 / 불러오기 |
| `F11` / `F12` | SPC 리부팅 / 전원 끄기 |
| `PrtSc` / 왼쪽 `Shift`+`F7` | 화면 저장 / 소리 저장 |

테이프(`.tap`·`.cas`·`.wav`)와 디스크는 메뉴 > 파일에서 고릅니다. USB 에는 기록(`X86SPC.LOG`), 설정, 상태, 디스크·하드 디스크에 쓴 내용, `SAVE` 한 테이프, 화면·소리 저장만 씁니다. 내장 디스크에는 쓰지 않습니다.

### 사용 드라이버

**본체에 들어 있는 것** — 파일을 따로 넣지 않아도 됩니다.

| 종류 | 드라이버 |
|---|---|
| USB | xHCI 컨트롤러, 허브, USB 저장 장치 |
| 입력 | USB 키보드, USB 게임패드, PS/2 키보드 |
| 소리 | 내장 HD Audio, USB 오디오 (UAC 1·2) |
| 화면 | UEFI 그래픽 출력(GOP) |

**`DRV\` 폴더에서 읽는 블록** — PC 에 맞는 것만 켜집니다. X86MSX 에서 만든 드라이버를 함께 씁니다. 배포 파일에 들어 있습니다.

| 폴더 | 대상 PC · 장치 | 하는 일 |
|---|---|---|
| `DRV\BOARD\LENOVO_V14` | Lenovo V14-ARE (82DQ) | 전원 끄기 |
| `DRV\BOARD\LENOVO_IDEAPAD` | Lenovo IdeaPad 310-15IKB (80TV) | 전원 끄기 |
| `DRV\BOARD\LG_GRAM` | LG gram | 전원 끄기, 열 막기 |
| `DRV\SOUND\ALC298` | Realtek ALC298 (10EC:0298) | 노트북 스피커 앰프 켜기 |
| `DRV\SOUND\USBAUDIO` | USB 오디오 장치 | 재생 준비 |

X86SPC 를 실기에서 부팅까지 확인한 PC 는 Lenovo V14 하나입니다. AC97·virtio 소리 장치는 지원하지 않습니다.

### 사용 폴더

USB 의 맨 위(루트) 모습입니다.

```
USB
├─ EFI/BOOT/BOOTX64.EFI     본체 — 업데이트할 때 바꾸는 파일
├─ DRV/                     장치 드라이버 블록
│  ├─ BOARD/                PC 보드별
│  └─ SOUND/                소리 장치
├─ Machines/                기종별 ROM
│  ├─ SPC-1000/
│  ├─ SPC-1500/
│  ├─ X1/
│  └─ X1turbo/
├─ Storage Device/          넣어서 쓰는 저장 매체
│  ├─ CAS/                  카세트 테이프
│  ├─ DISK/                 디스크 이미지
│  ├─ HARDDISK/             하드 디스크 이미지 (X1 turbo)
│  └─ ROMS/                 ROM 카드
├─ States/                  상태 저장
├─ Screenshots/             화면 저장
├─ Audio/                   소리 저장
├─ fonts/                   메뉴 글꼴
├─ X86SPC.INI               설정 (자동으로 생김)
└─ X86SPC.LOG               실행 기록 (자동으로 생김)
```

| 폴더 · 파일 | 넣는 것 · 생기는 것 |
|---|---|
| `EFI\BOOT` | 부팅 파일. PC 가 여기서 X86SPC 를 시작합니다. |
| `DRV` | PC 장치에 맞춰 읽는 드라이버. 지우지 마세요. 블록 안의 `PCMEM.INI` 는 이 PC 에서 된 결과를 적어 둔 것입니다. |
| `Machines\기종이름` | 그 기종의 ROM 을 넣습니다 (배포물에 없습니다). |
| `Storage Device\CAS` | `.tap` `.cas` `.wav` 테이프. `SAVE` 하면 새 테이프 파일(`SAVE_001.cas` 등)이 여기에 생깁니다. |
| `Storage Device\DISK` | `.dsk` `.d88` 등 디스크. 하위 폴더로 나눠 담을 수 있습니다. |
| `Storage Device\HARDDISK` | X1 turbo 하드 이미지 |
| `Storage Device\ROMS` | X1 ROM 카드 파일 |
| `States` | `F8` 빠른 저장과 여러 칸의 상태 저장 |
| `Screenshots` | `PrtSc` 로 저장한 그림 (`.png`) |
| `Audio` | 소리 저장 (`.wav`) |
| `fonts` | 메뉴 화면 글꼴과 라이선스. 지우지 마세요. |
| `X86SPC.INI` | 고른 기종·음량·화면 설정, 테이프·디스크 폴더 |
| `X86SPC.LOG` | 문제를 알릴 때 보내 주면 원인을 찾는 데 도움이 됩니다. |

테이프·디스크는 `.zip` `.7z` `.lzh` 로 묶은 채 고를 수 있습니다.

### 빌드와 시험

```
cd x86spc-r
cargo build --release -p app --target x86_64-unknown-uefi
cargo test
cargo test -p ui -p unzip -p spc-core -p spc1500-core -p x1-core -p chips
```

만든 `x86spc.efi` 를 USB 의 `EFI\BOOT\BOOTX64.EFI` 로 복사합니다. `tools/qemu_matrix.py` 는 QEMU(OVMF) 시험 모음입니다.

### 확인한 것과 못 한 것

- QEMU 에서 부팅·키 입력·상태 저장·USB 뽑고 꽂기·20분 연속 가동을 시험했습니다.
- **실기는 Lenovo V14 에서 부팅까지 확인했습니다.** 세부 기능은 확인 중이며, 게임패드는 버튼 대응만 PC 시험으로 확인했습니다.
- AC97·virtio 소리 장치는 지원하지 않습니다 (HD Audio·USB 오디오만).

## C 판

`x86spc1000/` — X86MSX 의 C 플랫폼에서 갈라져 나온 판입니다. SPC-1000 / SPC-1500 / X1 / X1 turbo, 카세트·디스크·ROM 카드·하드디스크(X1 turbo), FM 음원 보드(X1 turbo), `.zip`·`.7z`·`.lzh` 안의 파일, 상태 저장, 키 편집기를 지원합니다. 빌드는 `make`, 시험은 `make test` 입니다.

ROM 은 USB 의 `Machines\<기종>\` 에 둡니다 (`SPC-1000`, `SPC-1500`, `X1`, `X1turbo`).

## 문서

`docs/` — 기획·설계, FDD·VDP-UNIT 분석, SPC-1500·X1 작업 기록, Rust 판 기획안([14](docs/14_X86SPC_R_기획안.md))·설계서([16](docs/16_X86SPC_R_설계서.md))과 실기 확인 순서([15](docs/15_X86SPC_R_실기확인.md)).

## 라이선스

GPL-3.0-or-later. 함께 들어 있는 남의 코드·글꼴의 조건은 각 폴더의 LICENSE 와 `THIRD-PARTY-NOTICES.txt` 를 보세요.

**상용 ROM 과 게임은 이 저장소와 배포물에 없습니다.** SPC-1000, SPC-1500, X1 등의 이름은 각 권리자의 것입니다.

만든이: KimTaeWoo — AI(Claude)와 함께 만들었습니다.
