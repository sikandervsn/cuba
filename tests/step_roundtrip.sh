#!/bin/sh
# STEP out and back in: every test script that builds is exported to STEP, the file is imported
# into an empty design, and the volume must come back (a multi-part design comes back as one
# solid, so parts that overlap count once and a small loss there is expected and flagged as such).
# Usage: sh tests/step_roundtrip.sh CUBA  (from the repository root)
CUBA=$1
T=${TMPDIR:-/tmp}/cuba_step_rt; rm -rf "$T"; mkdir -p "$T"
export CUBA_CACHE=off
for f in tests/stress/t*.json tests/exact/*.json studio/examples/*.json; do
  n=$(basename "$f" .json); step="$T/$n.step"
  node -e 'const c=JSON.parse(require("fs").readFileSync(process.argv[1]));const out=c.filter(x=>!/^export|^save|^render|^info/.test(x.cmd));out.push({cmd:"export_step",path:process.argv[2]},{cmd:"info"});require("fs").writeFileSync(process.argv[3],JSON.stringify(out))' "$f" "$step" "$T/out.json"
  "$CUBA" run "$T/out.json" > "$T/a.txt" 2>/dev/null
  node -e 'require("fs").writeFileSync(process.argv[2],JSON.stringify([{cmd:"add",feature:{type:"Import",path:process.argv[1],op:"Join"}},{cmd:"info"}]))' "$step" "$T/in.json"
  rm -f "$T/b.txt"; [ -f "$step" ] && "$CUBA" run "$T/in.json" > "$T/b.txt" 2>/dev/null
  node -e '(()=>{const p=s=>{try{return JSON.parse(s.slice(s.indexOf("{")))}catch{return null}};const fs=require("fs"),rd=q=>fs.existsSync(q)?fs.readFileSync(q,"utf8"):"";const [a,b,f]=[p(rd(process.argv[1])),p(rd(process.argv[2])),process.argv[3]];
    const vol=o=>o.parts?o.parts.reduce((s,p)=>s+(+p.volume_mm3||0),0):+o.volume_mm3;
    if(!a||a.error){console.log("skip      "+f+" (does not build)");return}
    if(!b){console.log("NO STEP   "+f);return}
    if(b.error){console.log("IMPORT FAILS "+f+": "+String(b.error).slice(0,100));return}
    const x=vol(a),y=vol(b),r=Math.abs(x-y)/Math.max(x,1e-9),parts=a.parts?a.parts.length:1;
    console.log((r<1e-4?"same     ":parts>1&&y<x?"overlap? ":"DIFFERS  ")+f.padEnd(52)+" out "+x.toFixed(3)+"  back "+y.toFixed(3)+"  rel "+r.toExponential(1)+(parts>1?"  ("+parts+" parts)":""))})()' "$T/a.txt" "$T/b.txt" "$f"
done
