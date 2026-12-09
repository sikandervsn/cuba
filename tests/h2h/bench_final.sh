#!/bin/sh
# Final head to head. Each part: Cuba first run (empty step cache), Cuba repeat run, and SolidCraft
# (best of 3, it keeps nothing between runs). Wall-clock times include start-up. Volumes from each app.
# sh bench_final.sh <cuba.exe> <solidcraft-cli.exe> <empty dir for Cuba's cache>
CUBA=$1; SC=$2; export CUBA_CACHE_DIR=$3
ms() { s=$(date +%s%N); "$@" > .out 2>/dev/null; echo $(( ($(date +%s%N)-s)/1000000 )); }
vol() { grep -m1 '"volume_mm3"' .out | sed 's/.*: *//' | tr -dc '0-9.'; }
printf '%-20s %9s %9s %9s %14s %14s\n' part cuba_1st cuba_rep sc_best cuba_vol sc_vol
for f in p*.cuba.json; do n=${f%.cuba.json}
  rm -rf "$CUBA_CACHE_DIR"
  c1=$(ms "$CUBA" run $f); cv=$(vol)
  c2=$(ms "$CUBA" run $f); c3=$(ms "$CUBA" run $f); [ $c3 -lt $c2 ] && c2=$c3
  sb=999999999; for k in 1 2 3; do t=$(ms "$SC" run $n.sc.json); [ $t -lt $sb ] && sb=$t; done; sv=$(vol)
  printf '%-20s %9s %9s %9s %14s %14.3f\n' $n $c1 $c2 $sb $cv $sv
done
rm -f .out
