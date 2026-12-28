# X86SPC R(Rust 판) 설계서 — R1.2.0

기획·결정의 경과는 [14_X86SPC_R_기획안.md](14_X86SPC_R_기획안.md), 실기 확인 순서는 [15_X86SPC_R_실기확인.md](15_X86SPC_R_실기확인.md). 이 문서는 **지금 코드의 구조**를 적는다.

## 1. 범위
- 삼성 SPC-1000·SPC-1500, Sharp X1·X1 turbo 를 x86-64 UEFI PC 에서 운영체제 없이 실행 (1.1.0 부터 네 기종).
- 플랫폼 층(USB·파일·멀티태스킹·드라이버 블록)은 X86MSX(Rust)에서 복사해 독립적으로 유지. 네트워크·MIDI·마우스·터치패드는 쓰지 않는다. 개발자용은 feature `diag` 의 오류 기록([18](18_진단기록.md))을 더한다.

## 2. 크레이트 (`x86spc-r/`)

| 크레이트 | 하는 일 |
|---|---|
| `crates/app` | UEFI 앱: 켜는 순서, 프레임 고리, 입력, 메뉴·파일·상태·설정, 타이틀 화면 쪽 |
| `crates/spc-core` | SPC-1000 기계 (메모리·I/O·카세트·SD-725·VDP-UNIT·상태 저장) |
| `crates/spc1500-core` | SPC-1500 기계 |
| `crates/x1-core` | X1·X1 turbo 기계 (FDC·SASI·YM2151 포함) |
| `crates/chips` | Z80, MC6847, AY-3-8910 등 (버스·메모리는 호출자가 줌) |
| `crates/ui` | 메뉴·파일 고르기·정보 창, 카세트 창(`tape.rs`)·디스크 창(`disk.rs`) (no_std, 힙 없음) |
| `crates/unzip` | zip 안의 테이프·디스크 꺼내기 (X86MSX 에서 옮김) |
| `crates/title` | 부팅 타이틀 그림 계산 |
| `crates/hal` | UEFI·하드웨어를 만지는 층 |
| `crates/rt-sched` | 일꾼 코어 멀티태스킹 |
| `crates/io-boot`, `io-svc` | USB 넘겨받기, 예약 코어 파일 서비스 |
| `crates/io-usb`, `usb-host` | 자체 xHCI, USB 저장·입력·소리 |
| `crates/fs` | FAT12/16/32·exFAT |
| `crates/drvabi`, `drvmgr` | 드라이버 블록(`DRV\<종류>\<블록>\`) 약속과 관리 |
| `drivers/*` | 소리(ALC298, USB 오디오), 기종 보드(LG gram, Lenovo) 블록. `qemutest_sound_v1` 은 시험 전용 |

## 3. 켜는 순서 (`app/src/main.rs`)
1. UEFI 초기화, 타이틀 시작, TSC 재기, 8 MB 스택으로 옮김
2. 드라이버 블록 올리기, ROM·기본 테이프 읽기 (USB 를 넘겨받기 전, 펌웨어 파일 길)
3. USB 넘겨받기. 안 되면 펌웨어 길. USB 키보드가 없으면 PS/2·펌웨어 키보드도 켬
4. 일꾼 코어 시작(파일 서비스용 코어 1개 예약), HDA 열기
5. ROM 이 있으면 `spc::run`, 없으면 까닭을 화면에 적고 F12 로 끔

## 4. 프레임 고리 (`app/src/spc.rs`)
입력 → 기계 → 화면 → 소리 → 시간 맞춤.
- **기종:** `app/src/machine.rs` 가 네 기계를 같은 모양으로 감쌈. 바꾸면 매체를 저장하고 빼며, 만든 기계는 두었다가 다시 씀.
- **화면:** 320×240(SPC-1000) 또는 640×400 그림을 화면 가운데에 정수배로. VDP-UNIT 표시가 켜져 있으면 카드 화면(256×192), 아니면 MC6847.
- **소리:** 8192 링. USB 오디오가 있으면 USB, 없거나 뽑히면 HDA. 뽑았다 꽂으면 저절로 이어짐.
- **입력:** USB HID 보고는 줄 세워 3 프레임씩 유지(짧게 친 키도 ROM 이 읽게). PS/2 도 같은 방식. 게임패드 2개를 합쳐 조이스틱 하나로, Start = 메뉴, Select = 일시정지.

## 5. 파일 (USB)

| 경로 | 내용 |
|---|---|
| `EFI\BOOT\BOOTX64.EFI` | 프로그램 |
| `Machines\SPC-1000\` | `spcall.rom`(32 KB, 필수), `MC6847.ROM`, `sd725a.bin` (배포물에 없음) |
| `Machines\SPC-1500\`, `X1\`, `X1turbo\` | 다른 기종의 ROM (있으면 메뉴에서 고를 수 있음) |
| `fonts\` | 메뉴 글꼴 `*.uif` |
| `DRV\` | 드라이버 블록 |
| `Storage Device\` | 테이프(`.cas`·`.tap`)·디스크(`.dsk`·`.d88`) 를 두는 곳 (아무 폴더나 가능) |
| `States\SPC1000.STA`·`SPC1500.STA`·`X1.STA`·`X1TURBO.STA` | 상태 저장 (`F8`/`F9` 는 기종마다 한 칸, 메뉴에서는 여러 칸 `SNNNN_kk.STA`) |
| `X86SPC.INI` | 음량·VDP-UNIT·마지막 폴더·바꾼 키 |
| `X86SPC.LOG` | 부팅 기록 |

`.d88` 은 읽기만 한다. 디스크에 쓴 내용은 잠시 조용해지면 USB 에 저장한다. 내장 디스크에는 쓰지 않는다.

## 6. 시험
- PC 시험: `cargo test`
- QEMU(OVMF, WSL): `python3 tools/qemu_matrix.py [이름…]` — 장치 구성·해상도·깨진 파일·뽑고 꽂기·무작위 키·장시간
- 실기는 Lenovo V14 부팅 확인, 세부 기능은 확인 중.

## 7. 아직 없는 것
영상 녹화, USB 전체 용량 쓰기, 화면 필터, PMArc·LArc·ARJ, AC97·virtio 소리.
