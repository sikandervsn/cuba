#!/bin/sh
# The step cache must never change a result. For every test script:
#   cold   no cache at all
#   resume the first half of its steps built earlier and cached, the rest built on top
#   warm   everything from the cache
# All three must give the same volume per part and the same error.
# Usage: sh tests/cache_check.sh CUBA  (from the repository root)
CUBA=$1
T=${TMPDIR:-/tmp}/cuba_cache_check; rm -rf "$T"; mkdir -p "$T"
sig() { # the result as one line: error, then the volume of each part
  node -e 'let s="";process.stdin.on("data",d=>s+=d).on("end",()=>{let o;try{o=JSON.parse(s.slice(s.indexOf("{")))}catch{console.log("NOT JSON");return}
  const v=(o.parts||[{volume_mm3:o.volume_mm3}]).map(p=>(+p.volume_mm3).toFixed(4)).join(",");console.log((o.error?"ERR "+String(o.error).slice(0,80):"ok")+" | "+v)})'
}
pass=0; fail=0
for f in tests/stress/t*.json tests/exact/*.json studio/examples/*.json tests/showcase/check*.cuba.json; do
  half="$T/half.json"
  node -e 'const c=JSON.parse(require("fs").readFileSync(process.argv[1]));const a=c.map((x,i)=>x.cmd==="add"?i:-1).filter(i=>i>=0);const cut=a[Math.floor(a.length/2)]??c.length;
    require("fs").writeFileSync(process.argv[2],JSON.stringify(c.slice(0,cut).filter(x=>!/^export|^save|^render/.test(x.cmd))))' "$f" "$half"
  dir="$T/steps_$(basename "$f" .json)"
  cold=$(CUBA_CACHE=off "$CUBA" run "$f" 2>/dev/null | sig)
  CUBA_CACHE_DIR="$dir" "$CUBA" run "$half" > /dev/null 2>&1
  resume=$(CUBA_CACHE_DIR="$dir" "$CUBA" run "$f" 2>/dev/null | sig)
  warm=$(CUBA_CACHE_DIR="$dir" "$CUBA" run "$f" 2>/dev/null | sig)
  if [ "$cold" = "$resume" ] && [ "$cold" = "$warm" ]; then pass=$((pass+1)); printf 'same     %s\n' "$f"
  else fail=$((fail+1)); printf 'DIFFERS  %s\n   cold   %s\n   resume %s\n   warm   %s\n' "$f" "$cold" "$resume" "$warm"; fi
done
echo "$pass same, $fail differ"
