D='/mnt/c/Users/user/Desktop/X1'
T=/mnt/c/Users/user/AppData/Local/Temp
cd /mnt/h/SPC-1000/x86spc1000
cp $T/hd/fat2.hdf /tmp/fat2.hdf
timeout 900 ./build/x1run --ipl "$D/ipl.x1t" --ank8 "$D/ank8.rom" --turbo --dip 0F --hd0 /tmp/fat2.hdf --hdsave /tmp/fat2_out.hdf --frames 9000 --type "900:H:|" --type "1100:COPY BIG.BIN BIG2.BIN|" --type "7000:DIR|" </dev/null 2>&1 | sed -n '/---- text/,+9p'
echo ==== host
mdir -i /tmp/fat2_out.hdf@@65536 ::
mcopy -i /tmp/fat2_out.hdf@@65536 ::BIG2.BIN /tmp/big2.bin && sha1sum /tmp/big2.bin $T/hd/big.bin
