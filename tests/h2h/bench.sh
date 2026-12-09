#!/bin/sh
# Head to head: each part 3 times in Cuba and in SolidCraft, best wall-clock time (includes start-up).
# sh bench.sh <cuba.exe> <solidcraft-cli.exe>
CUBA=$1; SC=$2
best() { b=999999999; for k in 1 2 3; do s=$(date +%s%N); "$@" >/dev/null 2>&1; e=$(( ($(date +%s%N)-s)/1000000 )); [ $e -lt $b ] && b=$e; done; echo $b; }
printf '%-22s %10s %10s %8s\n' part cuba_ms sc_ms ratio
for f in p*.cuba.json; do n=${f%.cuba.json}
  c=$(best "$CUBA" run $f); s=$(best "$SC" run $n.sc.json)
  printf '%-22s %10s %10s %8s\n' $n $c $s $(node -e "console.log((process.argv[2]/process.argv[1]).toFixed(2)+String.fromCharCode(120))" $c $s)
done
