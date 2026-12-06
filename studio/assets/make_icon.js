// Draws the Cuba icon (isometric cube with a corner cut away) and writes:
//   cuba.ico (16-256 px), icon-256.png, icon-512.png, icon-64.rgba (window icon), cuba.svg
// Run: node make_icon.js   (from this folder; no dependencies)
const fs = require('fs'), zlib = require('zlib');

// Faces in 3D (unit cube minus the [.5,1]^3 corner), colour per face.
const L = (f) => [[0, 0], [1, 0], [1, .5], [.5, .5], [.5, 1], [0, 1]].map(f);
const faces = [
  { c: '#9fd2ff', p: L(([a, b]) => [a, b, 1]) },          // top
  { c: '#3d8bfd', p: L(([a, b]) => [1, a, b]) },          // +x side
  { c: '#1f4fd1', p: L(([a, b]) => [a, 1, b]) },          // +y side
  { c: '#ffc07a', p: [[.5, .5], [1, .5], [1, 1], [.5, 1]].map(([a, b]) => [a, b, .5]) }, // cut floor
  { c: '#ff8a1f', p: [[.5, .5], [1, .5], [1, 1], [.5, 1]].map(([a, b]) => [.5, a, b]) }, // cut wall facing +x
  { c: '#d9600b', p: [[.5, .5], [1, .5], [1, 1], [.5, 1]].map(([a, b]) => [a, .5, b]) }, // cut wall facing +y
];
const C30 = Math.cos(Math.PI / 6);
const proj = ([x, y, z]) => [(x - y) * C30, (x + y) * 0.5 - z]; // viewer at +x +y +z
// Fit: X in [-C30, C30], Y in [-1, 1]; centre and scale into the unit square [0,1]^2.
const S = 0.62 / 2, toUnit = ([X, Y]) => [0.5 + X * S, 0.5 + (Y + 0.04) * S];
const polys = faces.map(f => ({ c: hex(f.c), p: f.p.map(proj).map(toUnit) }));

function hex(h) { return [1, 3, 5].map(i => parseInt(h.slice(i, i + 2), 16)); }
function inside(p, x, y) { // even-odd
  let c = false;
  for (let i = 0, j = p.length - 1; i < p.length; j = i++) {
    const [xi, yi] = p[i], [xj, yj] = p[j];
    if ((yi > y) !== (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi) c = !c;
  }
  return c;
}
function inRound(x, y, r) { // rounded square [0,1]^2 with corner radius r
  const cx = Math.min(Math.max(x, r), 1 - r), cy = Math.min(Math.max(y, r), 1 - r);
  return (x - cx) ** 2 + (y - cy) ** 2 <= r * r;
}
function render(n) {
  const out = Buffer.alloc(n * n * 4), ss = n <= 32 ? 6 : 4;
  for (let py = 0; py < n; py++) for (let px = 0; px < n; px++) {
    let r = 0, g = 0, b = 0, a = 0;
    for (let sy = 0; sy < ss; sy++) for (let sx = 0; sx < ss; sx++) {
      const x = (px + (sx + 0.5) / ss) / n, y = (py + (sy + 0.5) / ss) / n;
      if (!inRound(x, y, 0.22)) continue;
      let col = null;
      for (const f of polys) if (inside(f.p, x, y)) { col = f.c; break; }
      if (!col) { const t = y; col = [Math.round(30 + (13 - 30) * t), Math.round(41 + (20 - 41) * t), Math.round(66 + (38 - 66) * t)]; }
      r += col[0]; g += col[1]; b += col[2]; a += 255;
    }
    const k = ss * ss, o = (py * n + px) * 4, cov = a / k;
    out[o] = cov ? Math.round(r / (a / 255)) : 0; out[o + 1] = cov ? Math.round(g / (a / 255)) : 0; out[o + 2] = cov ? Math.round(b / (a / 255)) : 0; out[o + 3] = Math.round(cov);
  }
  return out;
}
const CRC = new Uint32Array(256).map((_, n) => { let c = n; for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1; return c >>> 0; });
function crc(buf) { let c = 0xffffffff; for (const v of buf) c = CRC[(c ^ v) & 255] ^ (c >>> 8); return (c ^ 0xffffffff) >>> 0; }
function chunk(t, d) { const l = Buffer.alloc(4); l.writeUInt32BE(d.length); const td = Buffer.concat([Buffer.from(t), d]); const c = Buffer.alloc(4); c.writeUInt32BE(crc(td)); return Buffer.concat([l, td, c]); }
function png(n, rgba) {
  const raw = Buffer.alloc(n * (n * 4 + 1));
  for (let y = 0; y < n; y++) { raw[y * (n * 4 + 1)] = 0; rgba.copy(raw, y * (n * 4 + 1) + 1, y * n * 4, (y + 1) * n * 4); }
  const ih = Buffer.alloc(13); ih.writeUInt32BE(n, 0); ih.writeUInt32BE(n, 4); ih[8] = 8; ih[9] = 6;
  return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk('IHDR', ih), chunk('IDAT', zlib.deflateSync(raw, { level: 9 })), chunk('IEND', Buffer.alloc(0))]);
}
const sizes = [16, 24, 32, 48, 64, 128, 256];
const pngs = sizes.map(n => png(n, render(n)));
const head = Buffer.alloc(6 + 16 * sizes.length); head.writeUInt16LE(0, 0); head.writeUInt16LE(1, 2); head.writeUInt16LE(sizes.length, 4);
let off = head.length;
sizes.forEach((n, i) => { const e = 6 + i * 16; head[e] = n >= 256 ? 0 : n; head[e + 1] = n >= 256 ? 0 : n; head.writeUInt16LE(1, e + 4); head.writeUInt16LE(32, e + 6); head.writeUInt32LE(pngs[i].length, e + 8); head.writeUInt32LE(off, e + 12); off += pngs[i].length; });
fs.writeFileSync('cuba.ico', Buffer.concat([head, ...pngs]));
fs.writeFileSync('icon-256.png', pngs[6]);
fs.writeFileSync('icon-512.png', png(512, render(512)));
fs.writeFileSync('icon-64.rgba', render(64));
// SVG (same geometry) for the website.
const pt = (p) => p.map(([x, y]) => `${(x * 512).toFixed(1)},${(y * 512).toFixed(1)}`).join(' ');
fs.writeFileSync('cuba.svg', `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512"><defs><linearGradient id="g" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#1e2942"/><stop offset="1" stop-color="#0d1426"/></linearGradient></defs><rect width="512" height="512" rx="113" fill="url(#g)"/>${polys.map((f, i) => `<polygon points="${pt(f.p)}" fill="${faces[i].c}"/>`).join('')}</svg>\n`);
console.log('icons written');
