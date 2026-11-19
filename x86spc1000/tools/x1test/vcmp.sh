cd /mnt/h/SPC-1000/x86spc1000 || exit 1
make build/x1run 2>&1 | grep -i " error"
T=/mnt/c/Users/user/AppData/Local/Temp
R=/mnt/c/Users/user/Desktop/X1
mkdir -p $T/vc
n=0; same=0; diff=0
ls $T/vd/*.[dD]88 $T/vd/*.2[dD] 2>/dev/null | head -30 | while IFS= read -r f; do
  b=$(basename "$f" | tr -c 'A-Za-z0-9.\n' '_')
  timeout 60 $T/x1run_old --ipl $R/ipl.rom --ank8 $R/ank8.rom --disk "$f" --frames 1500 --ppm $T/vc/o_$b.ppm </dev/null >/dev/null 2>&1
  timeout 60 ./build/x1run --ipl $R/ipl.rom --ank8 $R/ank8.rom --disk "$f" --frames 1500 --ppm $T/vc/n_$b.ppm </dev/null >/dev/null 2>&1
  if cmp -s $T/vc/o_$b.ppm $T/vc/n_$b.ppm; then echo "SAME $b"; else echo "DIFF $b"; fi
done
