#!/bin/sh
# Run some stress parts: sh one.sh <cuba> t22 t23 ...
CUBA=$1; shift
for p in "$@"; do for f in $p*.json; do
  s=$(date +%s%N); out=$($CUBA run "$f" 2>&1); e=$(( ($(date +%s%N)-s)/1000000 ))
  printf '%s' "$out" | node -e 'let s="";process.stdin.on("data",d=>s+=d).on("end",()=>{let o;try{o=JSON.parse(s)}catch{console.log(process.argv[1].padEnd(36),"NOT JSON");return}
  console.log(process.argv[1].padEnd(36),(process.argv[2]+"ms").padStart(8),"vol="+o.volume_mm3,"bodies="+o.bodies,o.error?"ERR: "+o.error.slice(0,200):"OK")})' "$f" "$e"
done; done
