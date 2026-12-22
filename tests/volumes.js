// Builds every example and exactness script with one cuba and prints file, volume and part count, or
// with a third argument compares them with a list made on another system: any difference fails.
// The scripts also save files: they do that in a temporary folder.
//   node tests/volumes.js <cuba> > tests/volumes.tsv        node tests/volumes.js <cuba> tests/volumes.tsv
const { execFile } = require('child_process'), fs = require('fs'), os = require('os'), path = require('path');
const [cuba, list] = process.argv.slice(2);
const files = ['studio/examples', 'tests/exact'].flatMap((d) => fs.readdirSync(d).filter((f) => f.endsWith('.json')).sort().map((f) => d + '/' + f));
const work = fs.mkdtempSync(path.join(os.tmpdir(), 'cuba-volumes-'));
process.on('exit', () => fs.rmSync(work, { recursive: true, force: true }));
const env = { ...process.env, CUBA_CACHE: 'off' };
const one = (f) => new Promise((ok) => execFile(path.resolve(cuba), ['run', path.resolve(f)], { cwd: work, env, maxBuffer: 1 << 28 }, (e, out) => {
  let o; try { o = JSON.parse(out.slice(out.indexOf('{'))); } catch { return ok([f, 'failed', 0]); }
  if (e || o.error) return ok([f, 'failed', 0]);
  ok([f, o.parts ? o.parts.reduce((a, p) => a + (p.volume_mm3 || 0), 0) : o.volume_mm3, o.parts ? o.parts.length : 1]);
}));
(async () => {
  const got = [], todo = [...files.keys()];
  await Promise.all(Array.from({ length: Math.max(1, os.cpus().length >> 2) }, async () => { while (todo.length) { const i = todo.shift(); got[i] = await one(files[i]); } }));
  if (!list) return got.forEach((g) => console.log(g.join('\t')));
  const want = new Map(fs.readFileSync(list, 'utf8').trim().split(/\r?\n/).map((l) => { const [f, ...r] = l.split('\t'); return [f, r]; }));
  let bad = 0;
  for (const [f, v, n] of got) {
    const w = want.get(f); if (!w) continue;
    const same = String(v) === w[0] || Math.abs(v - w[0]) <= 1e-6 * Math.abs(w[0]);
    if (!same || String(n) !== w[1]) { bad++; console.log(`DIFFERS ${f}: ${v} (${n} parts), expected ${w.join(' ')}`); }
  }
  console.log(`${got.length - bad} of ${got.length} designs match`);
  process.exit(bad ? 1 : 0);
})();
