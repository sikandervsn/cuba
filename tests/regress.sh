#!/bin/sh
# Every script in the test folders, built by two Cuba builds: time, volume, error, and whether they agree.
# Usage: sh tests/regress.sh NEW_CUBA OLD_CUBA [FILES…]  (run from the repository root). Cold: no step cache.
# With FILES, only those: run a few sets side by side to finish sooner (times are then not comparable).
NEW=$1; OLD=$2; shift 2
[ $# -gt 0 ] || set -- tests/stress/t*.json tests/exact/*.json studio/examples/*.json
export CUBA_CACHE=off
one() { # cuba file -> "ms<TAB>volume<TAB>error"
  s=$(date +%s%N); out=$("$1" run "$2" 2>&1); e=$(( ($(date +%s%N)-s)/1000000 ))
  printf '%s' "$out" | node -e 'let s="";process.stdin.on("data",d=>s+=d).on("end",()=>{let o;try{o=JSON.parse(s.slice(s.indexOf("{")))}catch{console.log(process.argv[1]+"\t-\tNOT JSON: "+s.slice(0,120).replace(/\s+/g," "));return}
  const v=o.parts?o.parts.reduce((a,p)=>a+(p.volume_mm3||0),0):o.volume_mm3; console.log(process.argv[1]+"\t"+v+"\t"+(o.error?String(o.error).slice(0,140).replace(/\s+/g," "):""))})' "$e"
}
printf '%-44s %9s %9s %16s %16s  %s\n' file new_ms old_ms new_volume old_volume verdict
for f in "$@"; do
  a=$(one "$NEW" "$f"); b=$(one "$OLD" "$f")
  an=$(echo "$a" | cut -f1); av=$(echo "$a" | cut -f2); ae=$(echo "$a" | cut -f3-)
  bn=$(echo "$b" | cut -f1); bv=$(echo "$b" | cut -f2); be=$(echo "$b" | cut -f3-)
  v=$(node -e 'const [a,b,ae,be]=process.argv.slice(1);const x=+a,y=+b;
    if(ae&&!be)console.log("REGRESSION new fails: "+ae);
    else if(ae&&be)console.log("both fail: "+ae.slice(0,60));
    else if(!ae&&be)console.log("FIXED (old failed)");
    else if(!isFinite(x)||!isFinite(y))console.log("no volume");
    else{const r=Math.abs(x-y)/Math.max(Math.abs(y),1e-9);console.log(r<1e-6?"same":"DIFFERS rel "+r.toExponential(2))}' "$av" "$bv" "$ae" "$be")
  printf '%-44s %9s %9s %16.3f %16.3f  %s\n' "$f" "$an" "$bn" "${av:-0}" "${bv:-0}" "$v" 2>/dev/null || printf '%-44s %9s %9s %16s %16s  %s\n' "$f" "$an" "$bn" "$av" "$bv" "$v"
done
