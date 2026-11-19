# MSX 전용 소스 정리 (2026-11-17 시작)

SPC-1000 에 쓰지 않는 x86MSX 소스를 단계별로 걷어낸다. **원칙**: 한 단계마다 UEFI 빌드(`make build/BOOTX64.EFI`)·`fehost`·SPC 시험(`sttest` `spcvdp` `spcfddw` `spcwav` `spctapesnd`)이 통과해야 다음으로. 걷어낸 파일은 지우지 않고 `H:\SPC-1000\자료보관\제거한소스\removed_stageN\` 에 옮겨 둠(필요하면 되돌릴 수 있게). 시작 전 백업: `H:\SPC-1000\backup_before_cleanup.tgz`(소스·시험·도구, third_party 제외).

## 1단계 — 멀티미디어(영상·MP3) 카트리지 ✅ (2026-11-17)
- 옮긴 것: `src/` 의 `mmvid mmv9 mmtext mmusb mp4info mp4play mp4skip mp4limits avi jpegdec mvsnd mvflac v9_conv h264oh oh_wp` (.c/.h/.asm/.cpp), `third_party/h264bsd` `faad2` `openh264`, 이들의 시험 14개(`tests/`)와 Makefile 시험 대상.
- 고친 곳: `src/msx.c`(I/O 포트 24h~27h·2Ch~2Fh 장치, 리셋·소리 합치기 훅), `msxstate.c`, `kernel/fe.c`·`fe_vhd.inc`·`fe_sys.inc`(특수 카트리지 "X86 Multimedia", USB 영상 폴더 연결, 진단 스위치 `Mp4*`·`V9Asm`·`LogUsbRead`), `src/spcat.c`, `uefi/main.c`(진단 줄), `Makefile`(`CORE`·`USRC`·UEFI 빌드에서 OpenH264 관련 제거).
- 결과: UEFI 이미지 5.78 MB → 4.81 MB. `sttest` 16111/16111, `spcvdp`·`spcfddw`·`spcwav`·`spctapesnd` 통과, `fehost` 저장·불러오기 정상. QEMU 부팅은 이 단계 뒤에는 확인 안 했으나 0.7.1 에서 확인함(아래 "QEMU 확인").
- 남은 흔적(무해): `MSX_CH_MMX` 채널 번호·`MAPPER_MMEDIA` 열거값은 남아 있음(믹서 표·카트 표 자리 유지).

## 2단계 — 네트워크·Wi-Fi ✅ (2026-11-17)
- 옮긴 것(`H:\SPC-1000\자료보관\제거한소스\removed_stage2\`): `third_party/lwip`, `kernel/net/*`(netstack·nethost_lwip·nicdb), `kernel/fe_net.inc`(네트워크 설정 창·NTP·부팅 대기), `src/ntpc.inc`, `uefi/netuefi.c wpa.c rtwdet.c usbnic_asix.c usbnic_r8152.c` 와 `rtw*.inc`·헤더, 시험 `nettest ntptest ntpctest`.
- 고친 곳: `kernel/fe.c`(네트워크 창 호출·메뉴 항목·ini 항목 `NtpOn NtpTz NtpServer NetBootWait`·`net_tick`·카드 호스트 교체, `nt()` 도우미는 fe_net.inc 에서 fe.c 로 옮김), `uefi/main.c`(RTW 무선 기동·로그, lwIP 호스트, `uefi_net_*`/`uefi_wifi_*` 연결부, PCI 진단 줄 하나), `tests/fehost.c`, `Makefile`(UNETSRC 제거).
- `IMGPROFILE` 기본값을 `machines/SPC-1000` 으로 바꿈(예전 `machines/C-BIOS` 로 이미지를 만들던 것).
- 남겨 둔 것: `src/netcard.c`(MSX 구조체의 `net` 필드, 상태 저장 CORE 표와 얽힘 → MSX 코어 정리 때 같이).
- 결과: UEFI 이미지 4.81 → 4.50 MB(소스 쪽 lwIP 30 MB 등은 빌드 시간 단축). `sttest` 16111/16111, `spcvdp` `spcfddw` `spcwav` `spctapesnd` 통과, `fehost` 저장·불러오기 정상. QEMU 부팅은 그때 확인 못 했으나 0.7.1 에서 확인함(아래 "QEMU 확인").

## 3단계 — MIDI·소프트웨어 음원 ✅ (2026-11-17)
- 옮긴 것(`H:\SPC-1000\자료보관\제거한소스\removed_stage3\`): `src/mididev gmsynth(+_tab) sc55_all`, `third_party/mt32emu`(MT-32, C++)·`nukedsc55`(SC-55)·`timgm6mb`(기본 SoundFont), `uefi/usbmidi`, `kernel/fe_miditab fe_midimix fe_romsets.inc`, `host/headless.c`(MSX 헤드리스 실행기 `msxrun`), 시험 `midibustest midijacktest mpmiditest midipkttest gmtest` 와 Makefile 대상(`msxrun` 계열 포함).
- 고친 곳: `src/msx.c`(MIDI 합성 일꾼 `midi_mix_job`·믹스 블록·`gmi_reset`), `kernel/fe.c`(MIDI 설정·SoundFont·MT-32·SC-55 불러오기·단자 기계 목록·ini 항목 `MidiOutMode MidiSynth SoundFont MidiDev … Sc55Set`·MIDI 탭·MIDI 믹서 창·`x86midi_check`), `fe_prn.inc`(`midi_frame`·`silence_all` 단순화), `fe_sys.inc`·`fe_sysview.inc`(MIDI 줄·모듈 그림), `fe_sel.inc`(`fx_apply` 비움), `fe_state.inc`, `uefi/main.c`(USB MIDI 입력 드라이버·콜백), `tools/mkimage.py`(MidiSound 폴더·SoundFont 복사 제거), `Makefile`(`UMT`·`UCXXFLAGS`).
- `MDP_*`·`MIDI_T_*` 상수는 msx.h 로 옮김(MSX-MIDI·SFG·Music Module **하드웨어 에뮬레이션**은 `msx.c` 에 그대로 — MSX 코어 정리 때).
- 결과: UEFI 이미지 4.50 → **3.99 MB**(처음 5.78). `sttest` 16111/16111, `spcvdp` `spcfddw`(7개) `spcwav` `spctapesnd` 통과, `fehost` 저장·불러오기 정상, 믹서 창은 PSG · CAS · I-O · MASTER 만 보임(화면 확인). QEMU 부팅 미확인.

## 4단계 — 가상 하드(폴더 하드)·Nextor ✅ (2026-11-17)
- 옮긴 것(`H:\SPC-1000\자료보관\제거한소스\removed_stage4\`): `kernel/fe_vhd.inc`(가상 하드 폴더·하이퍼콜·Nextor 롬 만들기·X86 롬 확인), `vfat vhdscan hdfat`(.c/.h), `vhd_drv.h`, `tools/mkvhddrv.py vhddrv.asm`, `third_party/nextor`, 시험 `vfattest vhdscantest hdfattest`.
- 고친 곳: `kernel/fe.c`(가상 하드 창·메뉴 글자·특수 카트리지 `SPK_VHD`·Nextor 롬 인식·하드 이미지의 Nextor 자동 꽂기·기종별 환경 `EnvV*`·ini `VhdProgress`/가상 하드 키·종료 때 동기화), `tests/fehost.c`, `tools/mkimage.py`(VMFolder·Nextor 복사), `Makefile`.
- **남긴 것**: `kernel/msxfat.c·dskimg.c`(디스크 파일 복사 도구 `fe_sys.inc dc_*` 와 폴더→디스크 변환이 씀), `src/ide.c wd33c93.c mb89352.c`와 `fe.c` 의 하드 디스크 이미지(IDE) 코드 — 다음 단계(카트리지·MSX 칩·디스크 컨트롤러)에서 같이. `fe.c` 에 `vhd_*` 이름의 선언·변수 찌꺼기와 `msx.c` 의 `vhd_on`·`MAPPER_VHD` 가 남아 있음(무해).
- 결과: UEFI 이미지 3.99 → **3.92 MB**. `sttest` 16111/16111, `spcvdp` `spcfddw`(7) `spcwav` `spctapesnd` 통과, `fehost` 저장·불러오기 정상. QEMU 부팅 미확인.

## 5단계 — 하드 디스크 이미지·디스크 복사 도구·이미지 만들기 ✅ (2026-11-17)
- 옮긴 것(`H:\SPC-1000\자료보관\제거한소스\removed_stage5\`): `kernel/msxfat dskimg`(.c/.h), 시험 `dskimgtest msxfattest`, `fe_sys.inc` 의 **디스크 파일 복사 창**(약 1,600줄)·**이미지 만들기 창**, `fe.c` 의 하드 디스크 이미지 코드(`hd_insert hd2_insert hd_eject* hd_flush hd_rd_cb …`, 약 190줄)·폴더→디스크 변환 `dir_as_disk`, 메뉴·단축키(F9 파일 관리자)·`.ini` 항목(`DcPath*`).
- `dc_pv_mem()`(미리보기 작업 자리)은 `fe_sys.inc` 에 남김.
- **칩은 이번에 안 건드림**: `src/ide.c wd33c93.c mb89352.c` 는 Sunrise·Beer IDE·GIDE·Gouda·MegaSCSI **카트리지 하드웨어**의 일부라 카트리지 단계에서 같이. MSX 플로피 컨트롤러(`fdc.c fdc765.c`)도 `msx.c` 디스크 롬 연결과 얽혀 MSX 코어 정리 때.
- 결과: UEFI 이미지 3.92 → **3.31 MB**. `sttest` 16111/16111, `spcvdp` `spcfddw`(7) `spcwav` `spctapesnd` 통과. **fehost 로 SPC 디스크 삽입·부팅 확인**(`fddtest.dsk` 를 A 에 넣으면 T1~T4 `P`, 드라이브 B 가 없어 T5·T6 은 `S`, 미디어 창에 A 표시). QEMU 부팅 미확인.
- 컴파일러 "쓰이지 않는 변수" 경고가 `usb_midi_ok x86midi_auto midi_out vhd_img … net_wired_on m_lang m_netnone vb_ask dd_key midi_last` 등으로 남음 — 지난 단계들의 찌꺼기. MSX 코어 정리 때 한꺼번에.

## 6단계 — MSX 기계 본체·카트리지·MSX 칩 ✅ (2026-11-17, 1차)
- **`src/msx.c` 를 통째로 새로 씀**(2,650 → 약 140줄): 프런트엔드가 부르는 "기계 얼굴" 함수만 남김. SPC 용은 진짜(`msx_reset/soft_reset/key/run_frame/tape_insert/mem_*`, 믹서 채널 표 `msx_ch_*`, 시계 변환), MSX 전용은 아무것도 안 하거나 실패(-1)를 돌려주는 틀. 옛 파일은 `removed_stage6/src/msx_old.c`.
- 옮긴 것(`H:\SPC-1000\자료보관\제거한소스\removed_stage6\`): `src/` 의 `scc flash fdc fdc765 ide wd33c93 mb89352 ym64 opl4 v9990 opll y8950 y8950a netcard spcat devcat persist profile`(.c), `src/mappers/*`, `memdev.inc regions.inc`, `third_party/emu2413 emu8950`, `kernel/medit.c·medit.h`, `fe_medit.inc·fe_medit_ui.inc`(MSX 머신 편집기), `fe_extdev.inc`(특수 카트리지 표), `cbios_embed.h`(내장 C-BIOS), 옛 `machine.c`(MSX 기종 적재 경로) 와 `fe.c` 의 특수 카트리지·ROM 꽂기·슬롯 지도 함수들(`removed_funcs.log`).
- 고친 곳: `kernel/machine.c`(SPC 기종만 적재: MSX 설정은 "Type=SPC 필요" 오류), `fe.c`(위 함수 제거 + **카트리지 잔재 틀** `cart_remove sp_label read_rom_file name_mapper draw_slot_map … cart_insert_file` 은 아무것도 안 하는 틀로 남김), `fe_state.inc`(SRAM·펌웨어 보관), `msxstate.c`(MoonSound RAM), `status.c vsrc.c`(V9990 표시), `uefi/main.c`(MoonSound 메모리 할당), `host/msx_host.c`(SPC 만), `tests/sttest.c fehost.c`(SPC 기종으로 바꿈).
- `Makefile`: 위 소스 제거, **`make test` 를 SPC 시험 묶음으로 교체**(`sttest spcvdp spcwav spctapesnd spcfddw`), `src/mappers`·`*.inc` 의존 제거. 나머지 MSX 시험 대상은 Makefile 에 남아 있으나 대부분 더는 빌드되지 않음.
- 결과: UEFI 이미지 3.31 → **2.89 MB**(처음 5.78 MB, 절반). `make test` 전부 통과(`sttest` 16110/16110), **`fehost` 로 SPC 디스크 삽입·부팅 화면 확인**(P P P P S S: 드라이브 B 없음). QEMU 부팅 미확인.
- **2차 (2026-11-17)**: `MSX` 구조체를 **SPC 에 쓰는 필드만**(Z80 틀·VDP·프로필·메모리 블록 표·테이프·키보드·조이스틱·PSG·믹서·시계·프레임)으로 줄임(약 5 MB → 수십 KB, `msx.h` 의 칩·카트리지 헤더 포함 제거 — `cart.h` 만 타입용으로 남김). `msx.h`·`msx.c` 의 MSX 전용 함수 선언·틀 제거. **`msxstate.c` 를 SPC 용으로 다시 씀**(COR2 필드 표 6개 + 장치 덩이 CPU·VDP·PROF·PSG0 + SPCM·SPCF·SPCV, 상태 파일이 1.3 MB → 0.8 MB). `status.c media.c vsrc.c` 를 SPC 기준으로. `fe.c` 와 `fe_*.inc` 의 카트·FDC·RTC·펌웨어·마우스(MSX 쪽) 필드 사용은 상수·빈 문장으로 바꿔 컴파일되게 함(죽은 가지는 아직 남음). `fe_v9990.inc fe_v9968.inc`(Gfx9000·V9968 화면) 제거. 시험: **`tests/sttest.c` 를 SPC 용으로 새로 씀**(저장→바꿔 놓고→불러오기 동일성, 모르는·빠진·판이 다른 덩이, 깨진 파일: 22개 통과), MSX 시험 27개는 `removed_stage6/tests/` 로 옮기고 Makefile 대상 제거(남은 시험 대상은 모두 빌드됨). 결과: UEFI 이미지 **2.84 MB**, `make test` 통과, `fehost` 디스크 부팅·빠른 저장 정상.
- **3차 (2026-11-17)**: `fe.c`·`fe_*.inc` 의 **쓰이지 않는 static 함수·변수 약 40개**를 도우미 `tools/unused_loop.py`(gcc `defined but not used` 경고를 모아 지우고 fehost 가 빌드되는지 확인, 실패하면 되돌림)로 지움. **메뉴를 SPC 전용으로**(`bar_rebuild` 가 `m_*_spc` 만 씀, MSX 메뉴 정의 `m_file m_run m_options m_tools m_help m_cart1~5 m_hd m_vhd m_prn m_lang m_net …` 삭제, 미디어 막대 메뉴 표 `md_menu` 의 카트·하드 칸은 비움), 카트리지 틀 함수(`cart_remove sp_label read_rom_file name_mapper draw_slot_map … special_apply`)와 호출부·카트 배열(`cart_name cart_path cart_mapper cart_special cart_size`)·`Cart1~5` ini 읽기·상태 저장의 카트 비교/복원·`A_CART*_EJECT`·전체 해제 루프 삭제. 쓰이지 않게 된 `fe_extdev fe_medit* fe_midimix fe_miditab fe_romsets fe_v9990 fe_v9968.inc` 는 `removed_stage6/kernel/` 로 옮김(`ps2aux.inc` 는 `uefi/main.c` 가 씀 → 남김). 화면으로 파일 메뉴(미디어 ▶ 디스크 A/B · 카세트 · 전체해제 …)가 SPC 구성으로만 나오는 것 확인. **주의**: 이 과정에서 `MENU(...)` 정의를 도우미가 잘못 지운 적이 있어 백업에서 되살림 — 도우미는 MENU 삭제를 다시 쓰기 전에 사람이 결과를 확인할 것.
- **4차 (2026-11-17)**: **ROM 고르기 창 흔적 제거**(F4/F5 ROMtype 키·LCtrl+←/→ 매퍼 바꾸기·ROMtype 풀다운 `rt_dd_open`·목록의 ROM 종류 칸 계산), **슬롯 확장** 전부(`slot_expand`·`set_expand`·옵션 창의 확장 단추·선택표 8번·ini `SlotExpand`·상태 저장 필드), **`A_CART*` 처리부**(꽂기·꺼내기·상태·단축키 표·미디어 막대 표·도구 목록), **SRAM 보관 틀**(`sram_* fw_sram_*`)과 플래시 자동 인식 설정(`FlashAuto`·옵션 173/174). `FeDirEntry.type/guess` 는 `MapperType` 대신 `int`(디스크·테이프 종류 표시용으로만 남음). **`cart.c`/`cart.h`/`flash.h`/`scc.h`/`devcat.h`·`kernel/medit.c·medit.h`·쓰이지 않던 `src/*.h` 14개**(`device fdc fdc765 fw ide irqline mb89352 opl4(_tab) sched spcat wd33c93 ym64(_tab)`)·`mp4play_*.inc`·`mvflac.c` 를 `removed_stage6/` 로 옮김, `msx.h` 의 `cart.h` 포함 제거. `tests/fehost.c` 의 가짜 네트워크 호스트 제거. 결과: UEFI 이미지 **2.82 MB**, `make test`·fehost(디스크 부팅 · 빠른 저장·불러오기 + "상태를 불러왔습니다" 알림) 정상.
- **그래도 남은 일(5차)**: `Env`/`StHeader` 의 카트 필드(상태·기종 환경 파일 형식이라 건드리면 옛 파일 호환이 깨짐 — 지금은 0 으로 저장됨), `A_CART*`·`A_INFO_CART*` 열거값(단축키 번호 안정성 때문에 둠), `MSX_CART_SLOTS` 등 `msx.h`/`media.h` 상수, `MD_SLOT*` 미디어 칸, `profile.h`(기종 프로필 타입 `MachineProfile` 은 아직 쓰임), 안 쓰는 언어 문자열(`S_CART*` 등).

- **5차 일부 (2026-11-19)**: `fe.c`·`fe_sys.inc` 의 쓰이지 않는 마우스 변수·`mouse_is_ps2`·`dg_has`·도구 막대 메뉴 정의(`m_save m_load m_power`)·`line8/line32` 를 손으로 지움(gcc `fe.c` 쓰이지 않는 정의 경고 0개). `tools/unused_loop.py` 는 메뉴 매크로(`m_file_spc` 등)를 지워 빌드가 깨져 되돌렸으니 쓰지 말 것. **그대로 둔 것**: `Env`/`StHeader` 카트 필드·`A_CART*` 열거값·`MD_SLOT*` (상태·환경 파일 호환·단축키 번호 안정성).

## 남은 후보와 얽힘 정도 (줄 수 = 해당 낱말이 나오는 곳)
| 덩어리 | 소스 | 얽힘 | 비고 |
|---|---|---|---|
| 카트리지 전부 | `src/cart.c flash.c scc.c spcat.c mappers/*`, `kernel/fe_extdev.inc` | `msx.c` 89, `fe.c` 242, `fe_state.inc` 36 | SPC-1000 은 롬팩 없음. 가장 중심 |
| MSX 칩 | `src/opl4.c opll y8950 ym64 v9990.c`, `fe_v9990.inc fe_v9968.inc` | `msx.c` 125, `msxstate.c` 17 | `vdp.c` 는 VDP-UNIT 이 씀 → 남김 |
| MSX 디스크 컨트롤러 | `src/fdc.c fdc765.c` | `msx.c` 45 | SPC 디스크는 `spcfdd.c` 라 불필요 |

**판단**: 나머지는 한 줄씩 잘라내는 방식으로는 `msx.c`(2,700줄)·`fe.c`(9,900줄)의 수백 곳을 건드려야 한다. 단계마다 빌드로 확인하며 진행하되, 장기적으로는 설계 `03` 의 "기계 인터페이스" 로 프런트엔드를 정리해 `MSX` 구조체 자체를 없애는 편이 깨끗하다.

## QEMU 확인 (2026-11-17, 0.7.1 — 집 PC)
- 2~6단계 정리 뒤 처음으로 QEMU(OVMF, q35, xHCI USB)로 확인: `build/msx1.img` 로 부팅 → `SELECT BASIC (B) OR CP/M (C) ?` → 메뉴(F10) → 미디어 ▶ 디스크 A 삽입 → `fddtest.dsk` 로 C 부팅 → 화면 `P P P P S S`(T1~T4 통과, T5·T6 은 드라이브 B 가 없어 `S` — 정상, T7 은 시험기 신호를 기다려 QEMU 에서는 끝나지 않음). 이어 쓴 내용이 2초 뒤 USB 의 `.dsk` 에 저장됨(쓴 22섹터만 변경). 상태 표시줄에 MIDI 아이콘 없음, 버전 표시 0.7.1.
- 남은 잔재: 이미지에 빈 `Storage Device\ROMS`·`HARDDISK`·`Machines\Shared Roms` 폴더, 디스크 파일 선택기의 `DirFolder`·`TEMP` 폴더, 선택기 안내 문구 `(dsk, di1, di2, 360, 720)` 에 `d88` 이 빠져 있음.
