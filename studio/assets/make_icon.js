// Draws the Cuba mark: an extruded, machined letter C with a CAD radius dimension inside it
// (centre mark -> dashed line -> sketch node in the C's opening). "A sketch becoming a solid."
// Writes cuba.ico (16-256 px), icon-256.png, icon-512.png, icon-64.rgba (window icon), cuba.svg.
// Run: node make_icon.js   (no dependencies)
const fs = require('fs'), zlib = require('zlib');

const C = [0.47, 0.49], R0 = 0.215, R1 = 0.345, GAP = 38 * Math.PI / 180; // C ring, opening half-angle (to the right)
const DEPTH = 0.055, DIR = [0.55, 0.83];                                     // extrusion: down-right
const NODE = [C[0] + (R0 + R1) / 2, C[1]];                                   // sketch node in the opening
const BG0 = [24, 31, 52], BG1 = [11, 15, 28];

const mix = (a, b, t) => a.map((v, i) => v + (b[i] - v) * t);
function inC(x, y) {
  const dx = x - C[0], dy = y - C[1], r = Math.hypot(dx, dy);
  if (r < R0 || r > R1) return false;
  return Math.abs(Math.atan2(dy, dx)) > GAP;
}
function frontCol(x, y) { // cyan (top-left) to violet (bottom-right), with a soft top highlight on the rim
  const t = Math.min(1, Math.max(0, ((x - 0.12) + (y - 0.12)) / 0.85));
  let c = mix([56, 214, 255], [124, 92, 255], t);
  const r = Math.hypot(x - C[0], y - C[1]);
  if (r > R1 - 0.018) c = mix(c, [235, 250, 255], 0.35);       // outer bevel
  if (r < R0 + 0.014) c = mix(c, [20, 30, 70], 0.25);          // inner bevel
  return c;
}
function sideCol(k) { return mix([46, 62, 150], [26, 32, 86], k); }
function segDist(px, py, a, b) {
  const vx = b[0] - a[0], vy = b[1] - a[1];
  const t = Math.max(0, Math.min(1, ((px - a[0]) * vx + (py - a[1]) * vy) / (vx * vx + vy * vy)));
  return [Math.hypot(px - a[0] - vx * t, py - a[1] - vy * t), t];
}
function shade(x, y) {
  // background: rounded square with a vertical gradient
  let col = mix(BG0, BG1, y);
  // extrusion side walls (sampled back to front)
  for (let k = 1; k >= 0; k -= 0.125) {
    const d = DEPTH * k;
    if (inC(x - DIR[0] * d, y - DIR[1] * d)) { col = sideCol(k); }
  }
  if (inC(x, y)) col = frontCol(x, y);
  // radius dimension: dashed line from centre to the node, centre cross, node square
  const [dl, t] = segDist(x, y, C, NODE);
  const s = 0.5 / 512;
  if (dl < 0.0085 + s && Math.floor(t * 7) % 2 === 0 && t < 0.86) col = [255, 159, 67];
  const cx = Math.abs(x - C[0]), cy = Math.abs(y - C[1]);
  if ((cx < 0.008 && cy < 0.04) || (cy < 0.008 && cx < 0.04)) col = [255, 159, 67];
  const nx = Math.abs(x - NODE[0]), ny = Math.abs(y - NODE[1]);
  if (Math.max(nx, ny) < 0.045) col = Math.max(nx, ny) < 0.022 ? [255, 244, 230] : [255, 159, 67];
  return col;
}
function inRound(x, y, r) { const cx = Math.min(Math.max(x, r), 1 - r), cy = Math.min(Math.max(y, r), 1 - r); return (x - cx) ** 2 + (y - cy) ** 2 <= r * r; }
function render(n) {
  const out = Buffer.alloc(n * n * 4), ss = n <= 32 ? 8 : n <= 64 ? 6 : 4;
  for (let py = 0; py < n; py++) for (let px = 0; px < n; px++) {
    let r = 0, g = 0, b = 0, hit = 0;
    for (let sy = 0; sy < ss; sy++) for (let sx = 0; sx < ss; sx++) {
      const x = (px + (sx + 0.5) / ss) / n, y = (py + (sy + 0.5) / ss) / n;
      if (!inRound(x, y, 0.225)) continue;
      const c = shade(x, y); r += c[0]; g += c[1]; b += c[2]; hit++;
    }
    const o = (py * n + px) * 4;
    if (hit) { out[o] = Math.round(r / hit); out[o + 1] = Math.round(g / hit); out[o + 2] = Math.round(b / hit); out[o + 3] = Math.round(255 * hit / (ss * ss)); }
  }
  return out;
}
const CRC = new Uint32Array(256).map((_, n) => { let c = n; for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1; return c >>> 0; });
const crc = (buf) => { let c = 0xffffffff; for (const v of buf) c = CRC[(c ^ v) & 255] ^ (c >>> 8); return (c ^ 0xffffffff) >>> 0; };
function chunk(t, d) { const l = Buffer.alloc(4); l.writeUInt32BE(d.length); const td = Buffer.concat([Buffer.from(t), d]); const c = Buffer.alloc(4); c.writeUInt32BE(crc(td)); return Buffer.concat([l, td, c]); }
function png(n, rgba) {
  const raw = Buffer.alloc(n * (n * 4 + 1));
  for (let y = 0; y < n; y++) rgba.copy(raw, y * (n * 4 + 1) + 1, y * n * 4, (y + 1) * n * 4);
  const ih = Buffer.alloc(13); ih.writeUInt32BE(n, 0); ih.writeUInt32BE(n, 4); ih[8] = 8; ih[9] = 6;
  return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk('IHDR', ih), chunk('IDAT', zlib.deflateSync(raw, { level: 9 })), chunk('IEND', Buffer.alloc(0))]);
}
const sizes = [16, 24, 32, 48, 64, 128, 256];
const pngs = sizes.map(n => png(n, render(n)));
const head = Buffer.alloc(6 + 16 * sizes.length); head.writeUInt16LE(1, 2); head.writeUInt16LE(sizes.length, 4);
let off = head.length;
sizes.forEach((n, i) => { const e = 6 + i * 16; head[e] = n % 256; head[e + 1] = n % 256; head.writeUInt16LE(1, e + 4); head.writeUInt16LE(32, e + 6); head.writeUInt32LE(pngs[i].length, e + 8); head.writeUInt32LE(off, e + 12); off += pngs[i].length; });
fs.writeFileSync('cuba.ico', Buffer.concat([head, ...pngs]));
fs.writeFileSync('icon-256.png', pngs[6]);
fs.writeFileSync('icon-512.png', png(512, render(512)));
fs.writeFileSync('icon-64.rgba', render(64));

// SVG for the web (same geometry, 512 units).
const U = (v) => (v * 512).toFixed(1);
function cPath(dx, dy) {
  const a0 = GAP, a1 = 2 * Math.PI - GAP, p = (r, a) => `${U(C[0] + dx + r * Math.cos(a))} ${U(C[1] + dy + r * Math.sin(a))}`;
  return `M${p(R1, a0)} A${U(R1)} ${U(R1)} 0 1 1 ${p(R1, a1)} L${p(R0, a1)} A${U(R0)} ${U(R0)} 0 1 0 ${p(R0, a0)} Z`;
}
const layers = [];
for (let k = 1; k > 0; k -= 0.125) { const c = sideCol(k).map(Math.round); layers.push(`<path d="${cPath(DIR[0] * DEPTH * k, DIR[1] * DEPTH * k)}" fill="rgb(${c})"/>`); }
fs.writeFileSync('cuba.svg', `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512">
<defs><linearGradient id="bg" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="rgb(${BG0})"/><stop offset="1" stop-color="rgb(${BG1})"/></linearGradient>
<linearGradient id="fc" x1="0.12" y1="0.12" x2="0.97" y2="0.97" gradientUnits="objectBoundingBox"><stop offset="0" stop-color="#38d6ff"/><stop offset="1" stop-color="#7c5cff"/></linearGradient></defs>
<rect width="512" height="512" rx="115" fill="url(#bg)"/>
${layers.join('\n')}
<path d="${cPath(0, 0)}" fill="url(#fc)"/>
<line x1="${U(C[0])}" y1="${U(C[1])}" x2="${U(NODE[0] - 0.05)}" y2="${U(C[1])}" stroke="#ff9f43" stroke-width="${U(0.017)}" stroke-dasharray="${U(0.032)} ${U(0.032)}"/>
<path d="M${U(C[0] - 0.04)} ${U(C[1])}H${U(C[0] + 0.04)}M${U(C[0])} ${U(C[1] - 0.04)}V${U(C[1] + 0.04)}" stroke="#ff9f43" stroke-width="${U(0.016)}"/>
<rect x="${U(NODE[0] - 0.045)}" y="${U(NODE[1] - 0.045)}" width="${U(0.09)}" height="${U(0.09)}" fill="#ff9f43"/>
<rect x="${U(NODE[0] - 0.022)}" y="${U(NODE[1] - 0.022)}" width="${U(0.044)}" height="${U(0.044)}" fill="#fff4e6"/>
</svg>
`);
console.log('icons written');
