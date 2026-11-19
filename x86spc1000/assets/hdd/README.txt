X1 turbo 시험용 하드디스크 이미지 (X86SPC)
=========================================
LDHDD_fat16_10MB.hdf — 10 MB, 256바이트 섹터 평면 이미지. FAT16 파티션 1개(시작 LBA 128, 512바이트 섹터)에 HELLO.TXT 한 개.
앞부분에 LSX-Dodgers 1.61b 부팅 코드(IPL)와 LSX-Dodgers 본체(LD.BIN, hdd.com 포함)가 들어 있어 X1 turbo 에서 하드로 부팅한다.

쓰는 법 (X1turbo 기종):
  1. Machines\X1turbo 에 turbo IPL(ipl.rom, 32 KB) 등 ROM 을 둔다 (ROM 은 포함하지 않음).
  2. 미디어 > 하드 디스크 > 삽입 에서 이 파일을 고른다 → 하드로 자동 부팅(LSX-Dodgers). H: 가 하드.
  3. 이 파일을 복사해서 쓰길 권한다 (쓰면 파일이 바뀐다).

들어 있는 소프트웨어와 사용 허락 (둘 다 MIT):
  - LSX-Dodgers (c) 1995 Gaku — LICENSE-LSX-Dodgers.txt
  - LD-hdd (HDD 드라이버 hdd.com 및 하드 부팅 코드) (c) 2022 ho-ogino — LICENSE-LD-hdd.txt
    (X1 용 SASI 드라이버는 すーぱーたーぼ(@SuperturboZ) 씨 작품이며 LD-hdd 와 함께 배포된 것을 그대로 씀)
만드는 법: tools/mkx1hd.py (LD.BIN 을 담은 MKLDHD.d88 이 필요).
