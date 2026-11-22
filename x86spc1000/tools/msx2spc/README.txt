msx2spc — MSX1 게임(롬·카세트)을 SPC-1000 + VDP-UNIT 용 컬러 테이프로 이식하는 도구 (0.13.9)

두 가지 방식
  A) 롬(카트리지) 게임: build_goonies.py <롬> <출력.tap>  (The Goonies, Konami 32 KB 롬). 이식 규칙이 게임마다 손으로 적혀 있음.
  B) 카세트(BLOAD) 게임: 상태 스냅샷 방식 — 갤러그·랠리엑스·프로거. 아래 "B 방식".

공통 — shim.asm (MSX BIOS 대용 코드, pasmo --bin shim.asm shim.bin, 1792 바이트 = 0x0700)
  MSX BIOS 진입점은 3 바이트 간격이라 진입점에는 JP 만, 본문은 0160 이후.
    WRTVDP(0047) RDVRM(004A) WRTVRM(004D) SETRD(0050) SETWRT(0053) FILVRM(0056) LDIRMV(0059) LDIRVM(005C)
    WRTPSG(0093) RDPSG(0096) GTSTCK(00D5) GTTRIG(00D8) RSLREG(0138) RDVDP(013E) SNSMAT(0141), ENASLT(0024)=RET
  VDP 는 VDP-UNIT 포트 C800(데이터)/C801(레지스터·상태), PSG 는 AY 4000(주소)/4001(데이터).
  SPC 의 AY 클럭(2.0 MHz)이 MSX(1.79 MHz)보다 높아 톤·노이즈·엔벨로프 주기를 1.125 배로 보정, R14·R15(입출력) 쓰기는 버림.
  조이스틱: PSG R14 (SPC: bit0 버튼1 1 오른 2 왼 3 위 4 아래 5 버튼2 → MSX 배치로 바꿔서 돌려줌). SNSMAT 는 MSX 키 행렬 9 행을 SPC 키보드(0x8000+라인)로 바꿔 돌려줌(KMAP 표, 프레임마다 ISR 이 다시 읽음, 숫자·글자·방향키·스페이스·엔터·ESC·F1~F5 등), 8 행은 SPC 조이스틱도 합침.
  인터럽트: SPC-1000 FSYNC(60 Hz) → 0038 → MSX H.KEYI(FD9A)·H.TIMI(FD9F) 훅 호출 (VDP-UNIT 은 본체 IRQ 에 연결되지 않음).
    **VDP R1 그림자(R1SH, 04FE)**: WRTVDP 가 R1 을 쓸 때 기억해 두고, bit5(VDP 인터럽트 허용)가 0 이면 ISR 이 훅을 부르지 않는다.
    (MSX 는 R1 로 인터럽트가 막혀 있는데 SPC 는 60 Hz 가 계속 와서, 스택을 스프라이트 버퍼로 쓰는 갤러그의 스프라이트 표가 깨졌음.)
  포트 직접 접근 변환 (RST 08/10/18/20, 본문 0500~): BIOS 없이 포트를 직접 쓰는 게임용. 2 바이트 명령을 RST + 1 바이트로 바꿈.
    OUT (98),A → CF 00   IN A,(98) → D7 00   OUT (99),A → DF 00
    그 밖은 E7 선택자: 0 IN A,(99)  1 OUT (A0),A  2 OUT (A1),A  3 OUTI  4 OUT (C),A  5 OUT (C),B  6 OUT (AA),A  7 IN A,(A2)  8 IN A,(A9)
    (A0 PSG 주소 / A1 PSG 데이터 → PSGW 로 톤 보정, A2 읽기 = 조이스틱, AA·A9 = 키보드 행 선택·읽기 → SNSMAT)
    RST 20 은 스택에 AF·BC·DE·HL 을 저장하고 IN 의 결과(A) 말고는 플래그·레지스터를 그대로 돌려준다.

A 방식 (롬) — 이식이 하는 일
  1. 롬을 4000~BFFF 에 그대로 올린다 (SPC-1000 은 전부 RAM 이라 롬 모양 자리가 따로 없다).
  2. 롬 안에서 SPC 에서는 다르게 동작하는 명령을 고친다 (게임마다 다른 곳):
       a) VDP 포트에 쓰는 OUT (C),A — SPC 에서는 주소 상위 바이트가 B 라서 카드에 안 닿음.
          반복문 통째를 shim 의 빠른 루틴 vdp_blk/vdp_fill 호출로 바꾼다 (Goonies: 46B4, 46C0).
       b) 롬에 쓰는 명령 — MSX 카트리지는 ROM 이라 쓰기가 무시되지만 SPC 는 RAM 이라 실제로 바뀜 → NOP (Goonies: 40BA, 4022, 4050).
          찾는 법: 정적으로 22/32/ED 43·53·63·73/DD·FD 22 nn nn 의 nn 이 4000~BFFF 인 것 + 실행하며 쓰기 감시 (spctape WATCHW=4000-BFFF).
  3. 테이프: BASIC 의 LOAD 로 읽는다. 첫 파일은 기계어 3 바이트(JP 13D6)이고, 헤더 블록 안(0x4A, 번지 13E0)에 부트 코드를 넣는다.
     부트 코드가 ROM 의 테이프 루틴 0027(헤더 블록)·002A(데이터 블록)를 불러 롬 앞 16 KB → 4000, 뒤 16 KB → 8000, shim → C000 을 읽고,
     DI 상태에서 shim 을 0000 으로 LDIR 한 뒤 START(0430)로 간다. 모든 헤더 블록에 같은 부트 코드를 넣어야 한다
     (뒤 헤더가 같은 버퍼 1396 을 덮어써서 코드가 지워지기 때문). TwinBee·Gunfright 이식판과 같은 방식.

B 방식 (카세트 BLOAD 게임, 상태 스냅샷) — 갤러그·랠리엑스·프로거
  1. msxsnap.c (gcc -O2 -I../../src msxsnap.c ../../src/z80.c -o msxsnap)
       msxsnap <.cas> <프레임수> <out.snap> [B]   B = 테이프에 BLOAD 파일이 둘(로더 + 본체, 프로거)일 때 둘째를 실행
       평평한 64 KB + VRAM 16 KB 에서 게임을 돌린다(BIOS 는 흉내, 로더가 부르는 카세트 BIOS 에는 .cas 의 나머지를 공급).
       게임이 안정되면(가장 흔한 PC = 대기 반복문) 상태(RAM·VRAM·VDP·PSG·CPU)를 .snap 으로 저장하고, 표준출력에 BIOS 호출 목록과
       **게임이 실행한 포트 입출력 명령(PC·포트·방향)** 을 낸다.
       환경변수: PRESS=프레임 (그때부터 30 프레임 스페이스), PRESSJ (조이스틱 버튼도), RANDKEY=프레임 (그 뒤 무작위 키 — 안 지나간 길의 명령까지 모으려고),
                 WATCH=번지(16진) (그 번지가 바뀔 때 PC 출력).
       프로거처럼 포트를 직접 쓰는 게임은 12000 프레임 RANDKEY 로 목록을 모으고, 스냅샷은 이른 시점(1500)으로 따로 찍는다.
  2. build_snap.py <in.snap> <이름> <out.cas|out.tap> [msxsnap_출력.txt]
       테이프: shim(0x600)→D000, VRAM 4 조각(4 KB)→D800(조각마다 shim 의 UPLOAD(D100)가 VDP 로 옮김), 쓴 RAM(4000~)을 4 KB 이하 조각으로 제자리에,
       마지막에 DI → shim 을 0000 으로 LDIR → START2 (VDP·PSG·CPU 레지스터·스택 복원, 인터럽트는 MSX 에서 켜져 있었으면 EI).
       인수 4(msxsnap 출력)를 주면 포트 직접 접근 명령을 RST 로 바꾼다: 기록된 명령 + 그 근처 0x300 바이트 안의 안 지나간 같은 모양 명령(정적).
       .tap 은 비트당 1 바이트라 커서(에뮬레이터 테이프 한도 1 MiB) .cas(8 분의 1)로 쓴다.
  3. 게임 RAM 이 D000~D5FF(shim 스테이징)과 겹치면 오류. 4000~FFFF 중 쓴 곳만 올린다(FD9A~FFC9 훅 영역은 항상).

msx2spc.exe (Windows 변환기, 0.13.9) — B 방식을 한 번에
  msx2spc.exe 는 Windows 창 프로그램: 창 위로 .cas/.zip 을 끌어다 놓거나(여러 개 가능) [파일 선택...] 으로 고르면 원본 옆에 이름_spc.cas 가 생김, 진행은 창의 로그에 표시.
  창의 '상태 프레임'·'스페이스 프레임'·'포트 명령 자동 변환'이 아래 -f -p -k 에 해당.
  명령줄: msx2spc 입력(.cas|.zip)... [-o 출력] [-f 프레임(1500)] [-p 스페이스 프레임] [-n 이름] [-k] [-q]
  msxsnap(상태 찍기) + 포트 명령 수집(필요할 때만 12000 프레임 무작위 키) + build_snap 을 한 exe 로 묶음. BLOAD 파일이 둘이면 둘째를 실행.
  만들기: bash build_exe.sh (mingw). shim.asm 을 고치면 python mk_shimh.py 로 shim_data.h 를 다시 만든 뒤 빌드.
  -f 로 게임이 안정되는 프레임을 조절, -p 는 시작 키를 눌러야 화면이 잡히는 게임용, -k 는 포트 명령 자동 변환을 끔.

시험 도구 (저장소 안)
  host/spc_tapetest.c (build/spctape): VDPCARD=1 (VDP-UNIT 꽂음), JOY=값 (로드 뒤 30 프레임 조이스틱), VRAMOUT/RAMOUT=파일 (카드 VRAM·RAM 덤프),
     PCHIST, PCTOP[+PCTOPN] (가장 많이 실행된 번지), STEPTRACE/STEPSKIP/STEPN/STEPFROM, STEPRING=PC (그 PC 직전 48 명령),
     WATCHW=번지[-끝번지] WATCHFROM=프레임, MEMWATCH=번지 MEMSTEP=프레임, DUMP=번지.
  tests/fehost.c: FEDISP=2 (카드 화면 강제), CARDVRAM=파일, 종료 때 VDPACC(카드 포트 접근 수)·REG(VDP 레지스터).

한계 (0.13.9)
  - 키보드는 SPC 에 있는 키만(MSX 의 TAB·CAPS·CODE·SELECT·HOME·INS·DEL··_ 는 대응 키 없음). 에뮬레이터에서만 확인, 실기 확인 없음.
  - 갤러그·랠리엑스는 BIOS 만, 프로거는 포트 직접 접근 + 변환으로 동작. OUT (C),r / IN r,(C) 로 VDP 를 직접 쓰는 게임(롬 방식의 Goonies 와 같은 모양)은 아직 자동 변환 안 됨.
  - 이식한 게임: 구니스(롬), 갤러그·랠리엑스·프로거(카세트). 동키콩은 요청으로 제외.
