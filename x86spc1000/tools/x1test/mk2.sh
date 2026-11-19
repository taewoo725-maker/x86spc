set -e
T=/mnt/c/Users/user/AppData/Local/Temp/hd
cd $T
rm -f base2.img
dd if=/dev/zero of=base2.img bs=1M count=10 status=none
printf 'label: dos\nunit: sectors\n\nstart=128, type=6\n' | sfdisk base2.img >/dev/null
SECT=$(( 10*1024*1024/512 - 128 ))
mkfs.fat -F 16 -S 512 -s 4 --offset=128 base2.img $((SECT/2)) >/dev/null
echo hello-from-host > hello.txt
head -c 300000 /dev/urandom > big.bin
mcopy -i base2.img@@65536 hello.txt ::HELLO.TXT
mcopy -i base2.img@@65536 big.bin ::BIG.BIN
python3 /mnt/h/SPC-1000/x86spc1000/tools/mkx1hd.py "/mnt/d/작업/OPENcode작업/MeEdit/X1turbo_HDD/LD-hdd/ld-hddboot/MKLDHD.d88" fat2.hdf base2.img
sha1sum big.bin
