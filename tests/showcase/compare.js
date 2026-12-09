// node compare.js cuba_out.json sc_out.json : volume of each part in both apps
const fs = require('fs');
const rd = (f) => JSON.parse(fs.readFileSync(f, 'utf8').replace(/^﻿/, '').slice(fs.readFileSync(f, 'utf8').indexOf('{')));
const c = rd(process.argv[2]), s = rd(process.argv[3]);
const sv = {}; for (const b of s.bodies || []) { const n = b.name.replace(/ \(\d+\)$/, ""); if (sv[n]) sv[n] = { ...sv[n], volume_mm3: sv[n].volume_mm3 + b.volume_mm3, pieces: (sv[n].pieces || 1) + 1 }; else sv[n] = b; }
let tc = 0, ts = 0, worst = 0;
for (const p of c.parts) {
  const b = sv[p.name]; const v2 = b ? b.volume_mm3 : NaN; tc += p.volume_mm3; ts += v2 || 0;
  const rel = Math.abs(p.volume_mm3 - v2) / Math.max(1, Math.abs(v2)); worst = Math.max(worst, rel || 1);
  console.log(`${p.name.padEnd(22)} cuba ${p.volume_mm3.toFixed(3).padStart(14)}  sc ${(v2 || 0).toFixed(3).padStart(14)}  rel ${rel.toExponential(1)}${p.error ? '  CUBA ERROR ' + p.error : ''}`);
}
for (const n of Object.keys(sv)) if (!c.parts.some((p) => p.name === n)) console.log(`only in SolidCraft: ${n} ${sv[n].volume_mm3}`);
console.log(`TOTAL cuba ${tc.toFixed(3)}  sc ${ts.toFixed(3)}  worst part rel ${worst.toExponential(1)}  bodies cuba ${c.parts.length} sc ${(s.bodies || []).length}`);
