msx2spc — MSX1 카트리지 롬을 SPC-1000 + VDP-UNIT 용 테이프(.tap)로 이식하는 도구 (0.13.7)

  build_goonies.py  <롬> <출력.tap>   첫 번째 이식 (The Goonies, Konami 32 KB 롬). 아직 이식 규칙이 게임마다 손으로 적혀 있음.
  shim.asm                           MSX BIOS 대용 코드 (pasmo --bin shim.asm shim.bin, 1280 바이트 = 0x0500)

이식이 하는 일
  1. 롬을 4000~BFFF 에 그대로 올린다 (SPC-1000 은 전부 RAM 이라 롬 모양 자리가 따로 없다).
  2. 대체 BIOS(shim)를 0000 에 둔다. MSX BIOS 진입점은 3 바이트 간격이라 진입점에는 JP 만, 본문은 0160 이후.
       WRTVDP(0047) RDVRM(004A) WRTVRM(004D) SETRD(0050) SETWRT(0053) FILVRM(0056) LDIRMV(0059) LDIRVM(005C)
       WRTPSG(0093) RDPSG(0096) GTSTCK(00D5) GTTRIG(00D8) RSLREG(0138) RDVDP(013E) SNSMAT(0141), ENASLT(0024)=RET
     VDP 는 VDP-UNIT 포트 C800(데이터)/C801(레지스터·상태), PSG 는 AY 4000(주소)/4001(데이터).
     SPC 의 AY 클럭(2.0 MHz)이 MSX(1.79 MHz)보다 높아 톤·노이즈·엔벨로프 주기를 1.125 배로 보정, R14·R15(입출력) 쓰기는 버림.
     조이스틱: PSG R14 (SPC: bit0 버튼1 1 오른 2 왼 3 위 4 아래 5 버튼2 → MSX 배치로 바꿔서 돌려줌).
     인터럽트: SPC-1000 FSYNC(60 Hz) → 0038 → MSX H.KEYI(FD9A)·H.TIMI(FD9F) 훅 호출 (VDP-UNIT 은 본체 IRQ 에 연결되지 않음).
  3. 롬 안에서 SPC 에서는 다르게 동작하는 명령을 고친다 (이 부분이 게임마다 다른 곳, 변환기로 만들 때 자동으로 찾아야 하는 것):
       a) VDP 포트에 쓰는 OUT (C),A — SPC 에서는 주소 상위 바이트가 B 라서 카드에 안 닿음.
          반복문 통째(OUT (C),A 가 B 번 도는 루프)를 shim 의 빠른 루틴 vdp_blk/vdp_fill 호출로 바꾼다 (Goonies: 46B4, 46C0).
          한 명령씩 CALL 로 바꾸면 프레임당 1240 바이트 × 70T 가 되어 느려진다.
       b) 롬에 쓰는 명령 — MSX 카트리지는 ROM 이라 쓰기가 무시되지만 SPC 는 RAM 이라 실제로 바뀜.
          Goonies: 40BA RES 6,(HL) (화면이 영영 꺼짐), 4022 LD (411Ch),HL, 4050 LD (4129h),HL (JP 주소를 0 으로 → 게임이 재시작) → 전부 NOP.
          찾는 법: 정적으로 22/32/ED 43·53·63·73/DD·FD 22 nn nn 의 nn 이 4000~BFFF 인 것(데이터 우연 일치가 섞이니 코드 근처만) + 실행하며 쓰기 감시
          (spctape 의 WATCHW=4000-BFFF WATCHFROM=프레임, 분석용 하니스에서는 msxtrace 와 같은 방법).
  4. 테이프: BASIC 의 LOAD 로 읽는다. 첫 파일은 기계어 3 바이트(JP 13D6)이고, 헤더 블록 안(0x4A, 번지 13E0)에 부트 코드를 넣는다.
     부트 코드가 ROM 의 테이프 루틴 0027(헤더 블록)·002A(데이터 블록)를 불러 롬 앞 16 KB → 4000, 뒤 16 KB → 8000, shim → C000 을 읽고,
     DI 상태에서 shim 을 0000 으로 LDIR 한 뒤 START(0430)로 간다. 모든 헤더 블록에 같은 부트 코드를 넣어야 한다
     (뒤 헤더가 같은 버퍼 1396 을 덮어써서 코드가 지워지기 때문). TwinBee·Gunfright 이식판과 같은 방식.
  5. 블록 구조는 docs/02 §16.3: 리더·싱크·본문(시작비트+8비트)·체크섬(데이터 비트의 1 개수)·끝 1·갭 256·사본.

시험 도구 (저장소 안)
  host/spc_tapetest.c (build/spctape): VDPCARD=1 (VDP-UNIT 꽂음), PCHIST, STEPTRACE/STEPSKIP/STEPN/STEPFROM, STEPRING=PC (그 PC 직전 48 명령),
     WATCHW=번지[-끝번지] WATCHFROM=프레임 (그 번지에 쓰는 PC), MEMWATCH=번지 MEMSTEP=프레임 (메모리 추이), DUMP=번지.
  tests/fehost.c: FEDISP=2 (카드 화면 강제), 종료 때 VDPACC(카드 포트 접근 수)·REG(VDP 레지스터).

한계 (0.13.7)
  - 키보드(SNSMAT)는 키 없음으로 고정, 조이스틱(SPC 조이스틱 = 방향키+버튼)만 움직임. 에뮬레이터에서만 확인, 실기 확인 없음.
  - 롬 한 개(Goonies)만 해 봄. 다음 두세 개를 더 해 보고 고치는 곳이 같으면 변환 프로그램으로 합칠 것.
