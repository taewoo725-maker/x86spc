#!/bin/bash
# WSL 에서: 빌드 + 전체 시험. 결과 요약만 출력
cd /mnt/h/SPC-1000/x86spc1000 || exit 1
make build/BOOTX64.EFI 2>&1 | grep -iE "error|warning" | head -20
make build/fehost 2>&1 | grep -iE "error|warning" | head -20
make test > /tmp/test_out.txt 2>&1
echo "fail lines: $(grep -ci fail /tmp/test_out.txt)"
tail -3 /tmp/test_out.txt
