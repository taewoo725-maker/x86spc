# SPC-1000 에뮬레이터 문서

| 문서 | 내용 |
|---|---|
| [01_기획안.md](01_기획안.md) | 목표, 범위, 요구사항, 일정, 위험, 자산 현황 |
| [03_x86spc1000_이식계획.md](03_x86spc1000_이식계획.md) | **제품 방향**: x86spc1000 = x86MSX 환경(USB 직접 부팅, UEFI 전용) 그대로, 메뉴는 따르되 마우스 제외. 기존 C++ 코어는 검증용 레퍼런스 |
| [04_FDD분석.md](04_FDD분석.md) | 디스크(FDD) 확장 카드 하드웨어·통신 규약·시험 결과 |
| [05_VDP-UNIT.md](05_VDP-UNIT.md) | VDP-UNIT(TMS9928A 확장 카드) |
| [00_작업현황.md](00_작업현황.md) | 작업 현황·빌드/시험 방법·남은 일 |
| [02_설계서.md](02_설계서.md) | 아키텍처, 모듈 설계, 검증된 하드웨어 사양(§5.4, §12), ROM 분석(§14), 보강 설계(§15) |

## 상태 (2026-11-16)
- 하드웨어 사양: MAME 소스 + 실제 ROM 디스어셈블로 **분석 완료**(설계서 §14, §16 카세트 프로토콜, §17 부팅, §18 VDG)
- 잔여(구현 중 트레이스로 확인): FSYNC 정확 시점, FDD 확장 포트(sd725a), `.cas` 헤더 필드
- 구현: **M1~M2 달성** — Z80 코어 + 버스/메모리/IPL + 헤드리스 부팅. `spcall.rom`으로 HUBASIC 배너와 `OK` 프롬프트까지 도달(IM 0→IM 1 전환, FSYNC IRQ 포함, 설계서 §17 예측과 일치). 단위 테스트 43개 통과.
- 빌드: `cmake -S . -B build -G "Visual Studio 17 2022" -A x64` → `cmake --build build --config Release` → `build\Release\spc_tests.exe`, `spc_headless.exe --rom <spcall.rom> --key-b`
- **M3 화면·M4 키보드 달성**: SDL2 프런트엔드(`spcemu.exe`)가 실제 창에서 HUBASIC을 부팅(자동 BASIC 선택 옵션, F9 일시정지/F10 스크린샷/F11 터보/F12 리셋). 키 매트릭스는 에뮬 키스캔으로 확정(설계서 §19).
- SDL2 2.30.9 개발 패키지(VC)는 `third_party/SDL2`(git 제외). 다시 받으려면 libsdl-org/SDL 릴리스 `SDL2-devel-2.30.9-VC.zip`을 풀어 `third_party/SDL2`에 둔다.
- 실행: `build\Release\spcemu.exe --rom <spcall.rom> --font <MC6847.ROM> --auto-basic`
- **제품 방향 변경(docs/03)**: 본 제품은 `x86spc1000/`(x86MSX 소스 포크, UEFI 직접 부팅). X0~X3a 완료 — QEMU UEFI에서 SPC-1000 BASIC 부팅·키 입력 확인. 재사용한 Z80 코어는 ZEXDOC·ZEXALL 오류 0.
- 이후 완료(2026-11-16, 상세는 `03`·`04`·`05`·`00`): 소리(PSG)·카세트·상태 저장·메뉴 정리·FDD(SD-725)·VDP-UNIT. QEMU UEFI에서 디스크 메뉴 삽입→C 부팅→상태 저장/불러오기 확인(`04` §6.6).
- **SPC-1500 지원(2026-11-17)**: 본체·한글 화면·키보드·소리·카세트·디스크(SD-1500A)·키 편집기·상태 저장까지 구현 — 상세 `08_SPC1500분석.md`(§6.5~6.12). 조이스틱은 연결만(미검증), 순정 SD-1500A 디스크로는 미확인. CP/M(meesokim 포팅) 부팅 시험은 `04` §6.9.
- 다음: SPC-1500 마무리(모니터 효과·16행 모드 확인), MSX 소스 정리 5차, 맨 마지막에 순정 CP/M 디스크 시험(디스크를 구한 뒤). 실기 부팅은 확인됨(UEFI), 레거시 BIOS 부팅은 하지 않음. 현황·순서는 `00_작업현황.md`.
