#!/bin/bash
# 릴리스 빌드: 버전 올린 뒤 WSL 에서. 사용: rel_build.sh 0.9.8
V=$1
cd /mnt/h/SPC-1000/x86spc1000 || exit 1
make clean >/dev/null 2>&1
make build/BOOTX64.EFI 2>&1 | grep -E " error"
make test > /tmp/test_out.txt 2>&1
echo "fail lines: $(grep -ci fail /tmp/test_out.txt)"
ls -la build/BOOTX64.EFI
python3 tools/mkimage.py /tmp/x86spc_$V.img machines/SPC-1000 --no-roms --test-carts tests/carts --efi build/BOOTX64.EFI 2>&1 | tail -3
ls -la /tmp/x86spc_$V.img
