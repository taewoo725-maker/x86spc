#!/bin/bash
# made in Kim.T.W. 수정일 : 2026-11-24
# 파일 시스템 읽기 시험용 이미지 만들기 (WSL: mkfs.fat · mtools · sfdisk). 결과는 ../fixtures/ 에 둔다.
# 파일 내용은 python 으로 정해진 규칙(content)대로 만들어, 시험 코드가 같은 규칙으로 기대값을 계산한다.
set -eu
HERE="$(cd "$(dirname "$0")" && pwd)"
OUT="$HERE/../fixtures"
W="$(mktemp -d)"
mkdir -p "$OUT"
export MTOOLS_SKIP_CHECK=1

python3 - "$W" <<'PY'
import sys, os
w = sys.argv[1]
def content(seed, n):
    return bytes(((i * 7 + seed) + i // 251) & 0xFF for i in range(n))
os.makedirs(w + "/src/ROMS/KONAMI", exist_ok=True)
open(w + "/src/README.TXT", "wb").write(b"hello fat\n")
open(w + "/src/Long File Name Test.txt", "wb").write(b"long name ok\n")
open(w + "/src/한글 파일.txt".encode("utf-16", "surrogatepass").decode("utf-16"), "wb").write("한글 파일 내용\n".encode("utf-8"))
open(w + "/src/ROMS/KONAMI/GAME.ROM", "wb").write(content(1, 300000))
open(w + "/src/ROMS/KONAMI/small.rom", "wb").write(content(2, 700))
for i in range(6):
    open(w + "/src/gap%d.bin" % i, "wb").write(content(10 + i, 5000))
open(w + "/src/FRAG.BIN", "wb").write(content(3, 200000))
open(w + "/src/EMPTY.TXT", "wb").write(b"")
open(w + "/src/X86MSX.WRT", "wb").write(content(20, 8192))
PY

populate() {  # populate <mtools-image-spec> : 폴더·파일을 넣되, 중간 파일을 지워 FRAG.BIN 이 조각나게 한다
    local img="$1"
    mmd -i "$img" ::/ROMS ::/ROMS/KONAMI
    mcopy -i "$img" "$W/src/README.TXT" ::/README.TXT
    mcopy -i "$img" "$W/src/Long File Name Test.txt" "::/Long File Name Test.txt"
    mcopy -i "$img" "$W/src/한글 파일.txt" "::/한글 파일.txt"
    mcopy -i "$img" "$W/src/ROMS/KONAMI/GAME.ROM" ::/ROMS/KONAMI/GAME.ROM
    mcopy -i "$img" "$W/src/ROMS/KONAMI/small.rom" ::/ROMS/KONAMI/small.rom
    mcopy -i "$img" "$W/src/EMPTY.TXT" ::/EMPTY.TXT
    mcopy -i "$img" "$W/src/X86MSX.WRT" ::/X86MSX.WRT
    for i in 0 1 2 3 4 5; do mcopy -i "$img" "$W/src/gap$i.bin" ::/gap$i.bin; done
    for i in 0 2 4; do mdel -i "$img" ::/gap$i.bin; done      # 빈 틈
    mcopy -i "$img" "$W/src/FRAG.BIN" ::/FRAG.BIN               # 빈 틈에 나뉘어 들어감
}

# FAT12: 1.44 MB 플로피 모양
rm -f "$OUT/fat12.img"
mformat -C -f 1440 -i "$OUT/fat12.img" ::
populate "$OUT/fat12.img"

# FAT16: 8 MiB, 클러스터 1 KiB
rm -f "$OUT/fat16.img"
mkfs.fat -F 16 -s 2 -C "$OUT/fat16.img" 8192 >/dev/null
populate "$OUT/fat16.img"

# FAT32 + MBR 파티션: 36 MiB 디스크, 파티션은 LBA 2048 부터, 클러스터 512 B
rm -f "$OUT/mbr_fat32.img"
dd if=/dev/zero of="$OUT/mbr_fat32.img" bs=1M count=36 status=none
printf 'label: dos\nstart=2048, type=c\n' | sfdisk "$OUT/mbr_fat32.img" >/dev/null
mkfs.fat -F 32 -s 1 --offset 2048 "$OUT/mbr_fat32.img" 34000 >/dev/null 2>&1 || mkfs.fat -F 32 -s 1 --offset 2048 "$OUT/mbr_fat32.img" >/dev/null
populate "$OUT/mbr_fat32.img@@1048576"

# FRAG.BIN 을 실제로 조각낸다(사슬 뒤쪽 절반을 볼륨 끝쪽으로 옮김) — FAT16·FAT32
python3 "$HERE/frag.py" "$OUT/fat16.img" 0
python3 "$HERE/frag.py" "$OUT/mbr_fat32.img" 1048576

# exFAT: 32 MiB, 클러스터 4 KiB (mkfs.exfat 으로 빈 이미지 → make_exfat.py 가 파일을 넣음, fsck.exfat 로 확인)
rm -f "$OUT/exfat.img"
dd if=/dev/zero of="$OUT/exfat.img" bs=1M count=32 status=none
mkfs.exfat -c 4096 "$OUT/exfat.img" >/dev/null
python3 "$HERE/make_exfat.py" "$OUT/exfat.img"
fsck.exfat "$OUT/exfat.img" 2>&1 | tail -3

# 기대 파일 목록(시험이 읽는다): 이름|크기
cat > "$OUT/EXPECT.txt" <<'EOF'
README.TXT|10
Long File Name Test.txt|13
한글 파일.txt|21
ROMS/KONAMI/GAME.ROM|300000
ROMS/KONAMI/small.rom|700
EMPTY.TXT|0
gap1.bin|5000
gap3.bin|5000
gap5.bin|5000
FRAG.BIN|200000
EOF

for f in fat12 fat16 mbr_fat32 exfat; do
    ls -l "$OUT/$f.img" | awk '{print $5, $9}'
done
fsck.fat -n "$OUT/fat16.img" | tail -2
rm -rf "$W"
