#!/bin/sh
# Stress parts that big CAD tools handle routinely. Usage: sh run.sh [path to cuba]
# Prints time, volume and the first error for each part. Run from this folder.
CUBA=${1:-cuba}
for f in t*.json; do
  s=$(date +%s%N); out=$($CUBA run "$f" 2>&1); e=$(( ($(date +%s%N)-s)/1000000 ))
  printf '%s' "$out" | node -e 'let s="";process.stdin.on("data",d=>s+=d).on("end",()=>{let o;try{o=JSON.parse(s)}catch{console.log(process.argv[1].padEnd(32),"NOT JSON");return}
  console.log(process.argv[1].padEnd(32),(process.argv[2]+"ms").padStart(8),"vol="+o.volume_mm3,o.error?"ERR: "+o.error.slice(0,160):"OK")})' "$f" "$e"
done
