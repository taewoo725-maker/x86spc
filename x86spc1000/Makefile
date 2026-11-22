# 만든이: KimTaeWoo
# 도와준이: Lee.J.H
# MSX1 에뮬레이터 - 호스트 빌드 (설계서 §11 2~6단계)
CC      ?= gcc
CFLAGS  ?= -O2 -std=c11 -Wall -Wextra
CORE    = src/z80.c src/spc.c src/spcfdd.c src/spcvdp.c src/spcwav.c src/mc6847.c src/spcbridge.c src/spcbridge15.c src/spc1500.c src/spc1500vid.c src/x1.c third_party/nuked-opm/opm.c src/x1vid.c src/x1bridge.c src/d88.c src/vdp.c src/psg.c src/spcfront.c src/spcstate.c src/vsrc.c src/media.c src/status.c host/spc_host.c kernel/font_t9.c kernel/cp949_tab.c
# 저장소에는 DPC-200 롬이 없음 — 개인 시험 롬(tests/regress/local/machines/dpc200)이 있으면 그것으로
PROFILE ?= $(if $(wildcard machines/DPC-200/200bios.rom),machines/DPC-200,$(if $(wildcard tests/regress/local/machines/dpc200/200bios.rom),tests/regress/local/machines/dpc200,machines/DPC-200))
IMGPROFILE ?= machines/SPC-1000

all: build/cputest build/zextest build/psgtest build/fattest build/growtest

build:
	mkdir -p build



build/diagtest: kernel/diag.c kernel/smbios.c kernel/diag.h kernel/smbios.h tests/diagtest.c | build
	$(CC) $(CFLAGS) -o $@ kernel/diag.c kernel/smbios.c tests/diagtest.c

build/mediatest: $(CORE) tests/mediatest.c src/*.h | build
	$(CC) $(CFLAGS) -Isrc -Ihost -o $@ $(CORE) tests/mediatest.c -lm -lstdc++   # media.c 가 spc_dev 를 씀




build/sttest: $(CORE) tests/sttest.c src/*.h | build
	$(CC) $(CFLAGS) -Ihost -o $@ $(CORE) tests/sttest.c -lm -lstdc++

build/mpooltest: tests/mpooltest.c src/mpool.h | build
	$(CC) -O2 -std=gnu11 -Wall -Wextra -o $@ tests/mpooltest.c -lpthread


# x86spc: SPC-1000 머신 호스트 실행기 (X2). 부팅 이벤트를 C++ 레퍼런스(spc_headless.exe)와 같은 형식으로 출력
build/spcrun: src/z80.c src/spc.c src/psg.c src/spcfdd.c src/mc6847.c host/spc_headless.c src/spc.h src/psg.h src/mc6847.h src/z80.h | build
	$(CC) $(CFLAGS) -Isrc -o $@ src/z80.c src/spc.c src/psg.c src/spcfdd.c src/mc6847.c host/spc_headless.c

# FDD 카드 시험: 부팅 메뉴 C -> 카드 펌웨어(sd725a.bin)로 부트 섹터를 읽어 실행 (ROM·FDD ROM 필요)
build/spcfdd: src/z80.c src/spc.c src/psg.c src/spcfdd.c host/spc_fddtest.c src/spc.h src/spcfdd.h src/psg.h src/z80.h | build
	$(CC) $(CFLAGS) -Isrc -o $@ src/z80.c src/spc.c src/psg.c src/spcfdd.c host/spc_fddtest.c

# FDD 쓰기·읽기 시험: tools/mkfddtest.py 로 만든 디스크로 여러 섹터를 쓰고 되읽어 비교, 이미지 내용도 검사 (ROM·FDD ROM 필요)
#   python3 tools/mkfddtest.py build/fddtest.dsk && ./build/spcfddw --rom machines/SPC-1000/spcall.rom --fdd machines/SPC-1000/sd725a.bin --image build/fddtest.dsk
build/spcfddw: src/z80.c src/spc.c src/psg.c src/spcfdd.c host/spc_fddwrite.c src/spc.h src/spcfdd.h src/psg.h src/z80.h | build
	$(CC) $(CFLAGS) -Isrc -o $@ src/z80.c src/spc.c src/psg.c src/spcfdd.c host/spc_fddwrite.c

# D88 → 원시 섹터 이미지 변환 시험 (ROM 불필요). 실제 파일: ./build/spcd88 in.d88 out.raw 후 tools/d88toraw.py 결과와 cmp
build/spcd88: src/d88.c src/d88.h host/spc_d88test.c | build
	$(CC) $(CFLAGS) -Isrc -o $@ src/d88.c host/spc_d88test.c

# FDC 혼합 섹터(D88 직접) 시험 (ROM 불필요): 128/256/512/1024 바이트·비연속 R·READ ID·읽기 전용
build/spcfddmixed: src/z80.c src/spcfdd.c host/spc_fddmixed.c src/spcfdd.h src/z80.h | build
	$(CC) $(CFLAGS) -Isrc -o $@ src/z80.c src/spcfdd.c host/spc_fddmixed.c

# 소리 시험: BASIC SOUND 로 AY-3-8910 톤을 내고 48 kHz 샘플의 주파수를 잰다 (ROM 필요)
build/spcsound: src/z80.c src/spc.c src/psg.c src/spcfdd.c host/spc_soundtest.c src/spc.h src/psg.h src/z80.h | build
	$(CC) $(CFLAGS) -Isrc -o $@ src/z80.c src/spc.c src/psg.c src/spcfdd.c host/spc_soundtest.c -lm

# SPC-1500 헤드리스 부팅 시험기 (docs/08): ./build/spc15run --dir machines/SPC-1500 [--frames N] (ROM 6개 필요)
build/spc15run: src/z80.c src/spc1500.c src/spcfdd.c src/spc1500vid.c src/spc1500key.c src/psg.c host/spc1500_headless.c src/spc1500.h src/spc1500vid.h src/spc1500key.h src/psg.h src/z80.h | build
	$(CC) $(CFLAGS) -Isrc -o $@ src/z80.c src/spc1500.c src/spcfdd.c src/spc1500vid.c src/spc1500key.c src/psg.c host/spc1500_headless.c

# X1 / X1 turbo 헤드리스 부팅 시험기 (docs/10): ./build/x1run --ipl ipl.rom [--disk a.d88] [--frames N] [--turbo]
build/x1rec: src/z80.c src/x1.c third_party/nuked-opm/opm.c src/x1vid.c src/psg.c host/x1_rectest.c src/x1.h | build
	$(CC) $(CFLAGS) -Isrc -o $@ src/z80.c src/x1.c third_party/nuked-opm/opm.c src/x1vid.c src/psg.c host/x1_rectest.c
build/x1reset: src/z80.c src/x1.c third_party/nuked-opm/opm.c src/x1vid.c src/psg.c host/x1_resettest.c src/x1.h | build
	$(CC) $(CFLAGS) -Isrc -o $@ src/z80.c src/x1.c third_party/nuked-opm/opm.c src/x1vid.c src/psg.c host/x1_resettest.c
build/x1fdc: src/z80.c src/x1.c third_party/nuked-opm/opm.c src/x1vid.c src/psg.c host/x1_fdctest.c src/x1.h | build
	$(CC) $(CFLAGS) -Isrc -o $@ src/z80.c src/x1.c third_party/nuked-opm/opm.c src/x1vid.c src/psg.c host/x1_fdctest.c
build/x1cmt: src/z80.c src/x1.c third_party/nuked-opm/opm.c src/x1vid.c src/psg.c host/x1_cmttest.c src/x1.h | build
	$(CC) $(CFLAGS) -Isrc -o $@ src/z80.c src/x1.c third_party/nuked-opm/opm.c src/x1vid.c src/psg.c host/x1_cmttest.c

build/x1fm: src/z80.c src/x1.c third_party/nuked-opm/opm.c src/x1vid.c src/psg.c host/x1_fmtest.c src/x1.h | build
	$(CC) $(CFLAGS) -Isrc -o $@ src/z80.c src/x1.c third_party/nuked-opm/opm.c src/x1vid.c src/psg.c host/x1_fmtest.c

build/x1cart:src/z80.c src/x1.c third_party/nuked-opm/opm.c src/x1vid.c src/psg.c host/x1_carttest.c src/x1.h | build
	$(CC) $(CFLAGS) -Isrc -o $@ src/z80.c src/x1.c third_party/nuked-opm/opm.c src/x1vid.c src/psg.c host/x1_carttest.c

build/x1psg: src/z80.c src/x1.c third_party/nuked-opm/opm.c src/x1vid.c src/psg.c host/x1_psgtest.c src/x1.h | build
	$(CC) $(CFLAGS) -Isrc -o $@ src/z80.c src/x1.c third_party/nuked-opm/opm.c src/x1vid.c src/psg.c host/x1_psgtest.c

build/x1sasi: src/z80.c src/x1.c third_party/nuked-opm/opm.c src/x1vid.c src/psg.c host/x1_sasitest.c src/x1.h | build
	$(CC) $(CFLAGS) -Isrc -o $@ src/z80.c src/x1.c third_party/nuked-opm/opm.c src/x1vid.c src/psg.c host/x1_sasitest.c

build/x1run: src/z80.c src/x1.c third_party/nuked-opm/opm.c src/x1vid.c src/psg.c host/x1_headless.c src/x1.h src/x1vid.h src/psg.h src/z80.h | build
	$(CC) $(CFLAGS) -Isrc -o $@ src/z80.c src/x1.c third_party/nuked-opm/opm.c src/x1vid.c src/psg.c host/x1_headless.c

# SPC-1500 키 매트릭스 스캔 (BASIC 프롬프트에서 모든 키를 눌러 봄, ROM 필요)
build/spc15key: src/z80.c src/spc1500.c src/spcfdd.c src/psg.c host/spc1500_keyscan.c src/spc1500.h | build
	$(CC) $(CFLAGS) -Isrc -o $@ src/z80.c src/spc1500.c src/spcfdd.c src/psg.c host/spc1500_keyscan.c

# SPC-1500 키 표 일관성 시험 (ROM 불필요)
build/spc15keytest: src/spc1500key.c host/spc1500_keytest.c src/spc1500key.h | build
	$(CC) $(CFLAGS) -Isrc -o $@ src/spc1500key.c host/spc1500_keytest.c

# SPC-1500 화면 렌더러 시험 (ROM 불필요, 합성 폰트): 글자·반전·그래픽 3면·팔레트·우선순위·PCG·한글 두 칸
build/spc15vid: src/z80.c src/spc1500.c src/spcfdd.c src/spc1500vid.c src/psg.c host/spc1500_vidtest.c src/spc1500.h src/spc1500vid.h | build
	$(CC) $(CFLAGS) -Isrc -o $@ src/z80.c src/spc1500.c src/spcfdd.c src/spc1500vid.c src/psg.c host/spc1500_vidtest.c

# 카세트 왕복 시험: BASIC 에서 SAVE 로 녹음한 .cas 를 새 기계에 꽂고 LOAD/LIST 로 확인 (ROM 필요)
build/spcvdp: src/z80.c src/spc.c src/psg.c src/spcfdd.c src/spcvdp.c src/vdp.c host/spc_vdptest.c src/spc.h src/spcvdp.h src/vdp.h src/z80.h | build
	$(CC) $(CFLAGS) -Isrc -Ihost -o $@ src/z80.c src/spc.c src/psg.c src/spcfdd.c src/spcvdp.c src/vdp.c host/spc_vdptest.c -lm

build/spctape:src/z80.c src/spc.c src/psg.c src/spcfdd.c src/mc6847.c src/spcvdp.c src/vdp.c host/spc_tapetest.c src/spc.h src/psg.h src/z80.h src/spcvdp.h | build
	$(CC) $(CFLAGS) -Isrc -Ihost -o $@ src/z80.c src/spc.c src/psg.c src/spcfdd.c src/mc6847.c src/spcvdp.c src/vdp.c host/spc_tapetest.c -lm


build/cputest: src/z80.c tests/cputest.c src/z80.h | build
	$(CC) $(CFLAGS) -o $@ src/z80.c tests/cputest.c


build/hidpadtest: kernel/hidpad.c kernel/hidpad.h tests/hidpadtest.c | build
	$(CC) $(CFLAGS) -o $@ kernel/hidpad.c tests/hidpadtest.c


tests/carts/expected.txt: tests/carts/make_carts.py
	python3 tests/carts/make_carts.py


build/psgtest: src/psg.c src/psg.h tests/psgtest.c | build
	$(CC) $(CFLAGS) -o $@ src/psg.c tests/psgtest.c

LHASRC  = $(addprefix third_party/lhasa/,pm1_decoder.c pm2_decoder.c lh1_decoder.c lz5_decoder.c lzs_decoder.c) third_party/lzma/LzmaDec.c third_party/lzma/Lzma2Dec.c   # 8.0.44 LHA·PMA 해독기 (lhasa)
LHAOBJ  = $(notdir $(LHASRC:.c=.o))
LHABOBJ = $(addprefix build/,$(LHAOBJ))
FEHOST  = kernel/fe.c kernel/diag.c kernel/smbios.c kernel/keymap.c kernel/kbdmaps.c kernel/input.c kernel/machine.c kernel/sha1.c kernel/romdb.c kernel/png.c kernel/zipx.c kernel/arcx.c $(LHASRC) kernel/basictxt.c kernel/jpegw.c \
          kernel/font_data.c kernel/icons.c kernel/icons_hd.c kernel/hidmouse.c kernel/sndlat.c kernel/hidpad.c kernel/fat.c kernel/usbgrow.c src/tinf_all.c
build/fehost: $(CORE) $(FEHOST) tests/fehost.c kernel/*.h kernel/*.inc src/*.h | build
	$(CC) $(CFLAGS) -D_DEFAULT_SOURCE -Wno-unused-function -o $@ $(CORE) $(FEHOST) tests/fehost.c -lm -lstdc++ -lpthread

build/fehost_asan: $(CORE) $(FEHOST) tests/fehost.c kernel/*.h kernel/*.inc src/*.h | build
	$(CC) $(CFLAGS) -fsanitize=address -g -D_DEFAULT_SOURCE -Wno-unused-function -o $@ $(CORE) $(FEHOST) tests/fehost.c -lm -lstdc++ -lpthread






build/sndlattest: kernel/sndlat.c kernel/sndlat.h tests/sndlattest.c | build
	$(CC) $(CFLAGS) -o $@ kernel/sndlat.c tests/sndlattest.c





build/fattest: kernel/fat.c kernel/fat.h tests/fattest.c | build
	$(CC) $(CFLAGS) -o $@ kernel/fat.c tests/fattest.c

build/growtest: kernel/usbgrow.c kernel/fat.c tests/growtest.c kernel/*.h | build
	$(CC) $(CFLAGS) -D_FILE_OFFSET_BITS=64 -D_POSIX_C_SOURCE=200809L -o $@ kernel/usbgrow.c kernel/fat.c tests/growtest.c


build/tapetest: $(CORE) tests/tapetest.c src/*.h | build
	$(CC) $(CFLAGS) -o $@ $(CORE) tests/tapetest.c -lm -lstdc++

build/r800test: src/z80.c tests/r800test.c src/z80.h | build
	$(CC) $(CFLAGS) -o $@ src/z80.c tests/r800test.c

build/yjktest: src/vdp.c tests/yjktest.c src/vdp.h | build
	$(CC) $(CFLAGS) -o $@ src/vdp.c tests/yjktest.c

build/v9968test: src/vdp.c tests/v9968test.c src/vdp.h | build
	$(CC) $(CFLAGS) -o $@ src/vdp.c tests/v9968test.c

build/romdbtest: kernel/romdb.c tests/romdbtest.c | build
	$(CC) $(CFLAGS) -o $@ kernel/romdb.c tests/romdbtest.c

build/pngtest: kernel/png.c tests/pngtest.c | build
	$(CC) $(CFLAGS) -o $@ kernel/png.c src/tinf_all.c tests/pngtest.c

build/bastest: kernel/basictxt.c kernel/basictxt.h tests/bastest.c | build
	$(CC) $(CFLAGS) -o $@ kernel/basictxt.c tests/bastest.c

ARCSRC = kernel/arcx.c $(LHASRC)
build/ziptest: kernel/zipx.c kernel/zipx.h $(ARCSRC) tests/ziptest.c | build
	$(CC) $(CFLAGS) -Wno-unused-function -o $@ kernel/zipx.c $(ARCSRC) src/tinf_all.c tests/ziptest.c

# 8.0.44 .ARJ·.PMA 읽기 시험 (tests/arctest.sh: 진짜 PMarc 파일 + 시험용 ARJ)
build/arctest: kernel/zipx.c kernel/zipx.h $(ARCSRC) tests/arctest.c | build
	$(CC) $(CFLAGS) -g -fsanitize=address,undefined -Wno-unused-function -o $@ kernel/zipx.c $(ARCSRC) src/tinf_all.c tests/arctest.c


build/iltest: src/vdp.c src/vdp.h tests/iltest.c | build
	$(CC) $(CFLAGS) -o $@ src/vdp.c tests/iltest.c


build/sndrstest: kernel/sndrs.h tests/sndrstest.c | build
	$(CC) $(CFLAGS) -I kernel -o $@ tests/sndrstest.c -lm


build/fatstress: kernel/fat.c kernel/fat.h tests/fatstress.c | build
	$(CC) $(CFLAGS) -D_DEFAULT_SOURCE -o $@ kernel/fat.c tests/fatstress.c













build/zextest: src/z80.c tests/zextest.c src/z80.h | build
	$(CC) $(CFLAGS) -o $@ src/z80.c tests/zextest.c

tests/zex/zexdoc.com tests/zex/zexall.com:
	sh tests/zex/fetch.sh

# 빠른 시험: 타이밍 단위 시험 + DPC-200 BASIC 부팅 확인
# x86spc 시험 묶음 (SPC-1000 전용). 예전 MSX 시험은 removed_stage*/ 에 옮겼거나 이 Makefile 의 개별 대상으로만 남음(대부분 더는 빌드되지 않음)
test: build/x1fm build/x1cart build/x1rec build/x1cmt build/x1reset build/x1fdc build/x1psg build/x1sasi build/sttest build/spcjoy build/spcvdp build/spcwav build/spctapesnd build/spcfdd build/spcfddw build/fehost_asan build/spc15run build/spc15vid build/spc15keytest build/spcfddmixed
	./build/spcfddmixed | tail -1                 # FDC 혼합 섹터(D88 직접 모드)
	@python3 tests/x1rules_test.py | tail -1      # X1 변환기 패치 규칙 엔진
	@bash tests/spc1500_boot_test.sh             # SPC-1500: ROM 이 있으면 헤드리스 부팅 → R 키 → BASIC 명령 실행까지
	./build/spc15vid | tail -1                    # SPC-1500 화면 렌더러 (합성 데이터)
	./build/spc15keytest | tail -1                # SPC-1500 키 표 일관성
	./build/sttest | tail -1
	./build/spcvdp | tail -1
	./build/spcjoy | tail -1
	./build/spcwav | tail -1
	./build/x1rec | tail -1
	./build/x1cmt | tail -1
	./build/x1cart | tail -1                      # X1 ROM 카드 (I/O 0E00~0E03, MAME 방식)
	./build/x1fm | tail -1                        # X1 turbo FM 보드 (YM2151 = Nuked OPM, 0700~0707): 음 높이·옥타브·키 오프·CTC·인터럽트 우선순위
	./build/x1reset | tail -1
	./build/x1fdc | tail -1
	./build/x1psg | tail -1
	./build/x1sasi | tail -1
	./build/spctapesnd | tail -1
	@python3 tools/mkfddtest.py build/fddtest.dsk >/dev/null
	./build/spcfddw --rom machines/SPC-1000/spcall.rom --fdd machines/SPC-1000/sd725a.bin --image build/fddtest.dsk | tail -1
	@bash tests/autosave_test.sh                  # 디스크 자동 저장(프런트엔드): 종료 없이도 쓴 내용이 이미지 파일에 되써지는지

fuzzcmp:                                     # make fuzzcmp OLD=<이전 판 소스> — 구조 개편 동등성 무작위 비교
	tests/fuzz/fuzzcmp.sh $(OLD)

regress:
	python3 tests/regress.py
# 판올림 전 확인: 단위 시험 + 회귀 시험
check: test regress
regress-update:
	python3 tests/regress.py --update

# Z80 명령 시험 (각 1분 내외)
zex: build/zextest tests/zex/zexdoc.com tests/zex/zexall.com
	./build/zextest tests/zex/zexdoc.com
	./build/zextest tests/zex/zexall.com

clean:
	rm -rf build

.PHONY: all test zex clean regress regress-update regress-asm check

# ---------------------------------------------------------------------
# 부팅 이미지 (UEFI 전용, 8.0.75: 레거시 BIOS/CSM 커널은 없앰)
#   make image   → build/msx1.img (64 MiB: MBR 파티션 표 + FAT32 파티션에 EFI\\BOOT\\BOOTX64.EFI·$(IMGPROFILE)의 ROM과 설정)
# ---------------------------------------------------------------------
build/msx1.img: build/BOOTX64.EFI tools/mkimage.py $(IMGPROFILE)/config.ini tests/carts/expected.txt
	python3 tools/mkimage.py $@ $(IMGPROFILE) --test-carts tests/carts --efi build/BOOTX64.EFI

image: build/msx1.img

.PHONY: image

# ---------------------------------------------------------------------
# UEFI 버전: \EFI\BOOT\BOOTX64.EFI (x86_64, clang + lld-link)
# ---------------------------------------------------------------------
UCC     = clang
UFLAGS  = -target x86_64-unknown-windows -O2 -gcodeview -g -std=c11 -Wall -Wextra -ffreestanding -fshort-wchar -DFE_UEFI -DVDPK_ASM \
          -mno-red-zone -fno-stack-protector -mno-stack-arg-probe -fno-builtin-memset \
          -nostdinc -isystem $(shell $(UCC) -print-resource-dir)/include -Ikernel/include
USRC    = src/z80.c src/spc.c src/spcfdd.c src/spcvdp.c src/spcwav.c src/mc6847.c src/spcbridge.c src/spcbridge15.c src/spc1500.c src/spc1500vid.c src/x1.c third_party/nuked-opm/opm.c src/x1vid.c src/x1bridge.c src/d88.c src/vdp.c src/psg.c src/spcfront.c src/spcstate.c src/vsrc.c src/media.c src/status.c kernel/fe.c kernel/diag.c kernel/smbios.c kernel/keymap.c kernel/kbdmaps.c kernel/input.c \
          kernel/hda.c kernel/machine.c kernel/usbgrow.c kernel/fat.c kernel/font_data.c kernel/icons.c kernel/icons_hd.c kernel/hidmouse.c kernel/sndlat.c kernel/sha1.c kernel/romdb.c kernel/png.c kernel/zipx.c kernel/arcx.c $(LHASRC) kernel/basictxt.c kernel/jpegw.c src/tinf_all.c kernel/libc.c kernel/libm.c kernel/font_t9.c kernel/cp949_tab.c uefi/main.c uefi/usbkbd.c uefi/usbpad.c uefi/i2cdiag.c uefi/amdedid.c uefi/amddisp.c uefi/intelhdmi.c uefi/ivbhdmi.c uefi/amdhdmi.c uefi/hdadiag.c uefi/vtd.c uefi/mpwake.c uefi/vfctdet.c kernel/hidpad.c kernel/amddet.c

build/BOOTX64.EFI: build/vdpk_x64_win.obj uefi/mpwake_tramp.inc $(USRC) uefi/*.h kernel/*.h kernel/*.inc src/*.h | build
	mkdir -p build/uefi && rm -f build/uefi/*.o   # 3.7.0: 지운 소스의 옛 .o가 링크되지 않게
	cd build/uefi && for f in $(USRC); do $(UCC) $(UFLAGS) -I../../kernel/include -c ../../$$f -o $$(basename $$f .c).o || exit 1; done
	lld-link /subsystem:efi_application /entry:efi_main /nodefaultlib /map:build/BOOTX64.map /debug /pdb:build/BOOTX64.pdb /out:$@ build/uefi/*.o build/vdpk_x64_win.obj

# 8.0.6: 깨운 코어가 처음 실행하는 코드 (NASM → C 배열). 생성물 uefi/mpwake_tramp.inc 도 소스에 같이 둠 (nasm 없는 곳에서도 빌드되게)
uefi/mpwake_tramp.inc: uefi/mpwake_tramp.asm
	nasm -f bin -w+all $< -o build/mpwake_tramp.bin
	python3 tools/bin2c.py build/mpwake_tramp.bin 2192 mpwake_tramp > $@

efi: build/BOOTX64.EFI

.PHONY: efi

# 7단계: 어셈블러 부품 (NASM, x86-64). 호스트는 elf64(System V), UEFI는 win64. C판이 기준이고 기본으로 쓰임 (src/vdpk.h)
build/vdpk_x64.o: src/asm/vdpk_x64.asm | build
	nasm -f elf64 $< -o $@
build/vdpk_x64_win.obj: src/asm/vdpk_x64.asm | build
	nasm -f win64 $< -o $@
build/vdpk_ms.o: src/asm/vdpk_x64.asm | build
	nasm -f elf64 -DFORCE_MSABI $< -o $@
build/vdpktest_ms: tests/vdpktest_ms.c src/vdpk.inc src/vdpk.h build/vdpk_ms.o | build
	$(CC) -O2 -std=c11 -Wall -Wextra -x c src/vdpk.inc -x none -o $@ tests/vdpktest_ms.c build/vdpk_ms.o -Wl,-z,noexecstack
build/vdpktest: tests/vdpktest.c src/vdpk.inc src/vdpk.h build/vdpk_x64.o | build
	$(CC) -O2 -std=c11 -Wall -Wextra -DVDPK_ASM -x c src/vdpk.inc -x none -o $@ tests/vdpktest.c build/vdpk_x64.o -Wl,-z,noexecstack


# Z80/R800 코어 동등성 시험 (7단계 안전망) — 현재 코어(src/z80.c) 대 동결 기준 코어(tests/ref/z80_ref.c)
COREFUZZ_REN = -Dz80_init=z80r_init -Dz80_reset=z80r_reset -Dz80_step=z80r_step
build/corefuzz: tests/corefuzz/corefuzz.c tests/corefuzz/cf_wrap.c tests/corefuzz/cf.h src/z80.c src/z80.h tests/ref/z80_ref.c tests/ref/z80_ref.h | build
	$(CC) -O2 -std=c11 -w -Isrc -DCF_PFX=cur_ -DCF_HDR='"z80.h"' -c tests/corefuzz/cf_wrap.c -o build/cf_cur.o
	$(CC) -O2 -std=c11 -w -Itests/ref $(COREFUZZ_REN) -DCF_REF -DCF_PFX=ref_ -DCF_HDR='"z80_ref.h"' -c tests/corefuzz/cf_wrap.c -o build/cf_ref.o
	$(CC) -O2 -std=c11 -w -Isrc -c src/z80.c -o build/cf_z80.o
	$(CC) -O2 -std=c11 -w -Itests/ref $(COREFUZZ_REN) -c tests/ref/z80_ref.c -o build/cf_z80r.o
	$(CC) -O2 -std=c11 -w -Itests/corefuzz -o $@ tests/corefuzz/corefuzz.c build/cf_cur.o build/cf_ref.o build/cf_z80.o build/cf_z80r.o


# 조이스틱 시험 (PSG R14 읽기의 조이스틱 비트)
build/spcjoy: src/z80.c src/spc.c src/psg.c src/spcfdd.c src/mc6847.c host/spc_joytest.c src/spc.h | build
	$(CC) $(CFLAGS) -Isrc -o $@ src/z80.c src/spc.c src/psg.c src/spcfdd.c src/mc6847.c host/spc_joytest.c

# WAV 카세트 변환 시험 (src/spcwav.c): 비트열 → WAV 합성 → 되읽어 비교
build/spcwav: src/spcwav.c host/spc_wavtest.c src/spcwav.h | build
	$(CC) $(CFLAGS) -Isrc -o $@ src/spcwav.c host/spc_wavtest.c

# 카세트 소리 시험 (재생 중 신호음, 모터·음량에 따른 무음)
build/spctapesnd: src/z80.c src/spc.c src/psg.c src/spcfdd.c host/spc_tapesnd.c src/spc.h src/psg.h | build
	$(CC) $(CFLAGS) -Isrc -o $@ src/z80.c src/spc.c src/psg.c src/spcfdd.c host/spc_tapesnd.c
