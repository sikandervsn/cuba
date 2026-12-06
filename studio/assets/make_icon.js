// The Cuba mark: an isometric part caught mid-build. Two faces are already solid; the third is
// still being traced by a glowing pen tip, its last edge a dashed construction line.
// "An AI agent drawing real CAD, live."
// Writes cuba.ico (16-256 px), icon-256.png, icon-512.png, icon-64.rgba (window icon), cuba.svg.
// Run: node make_icon.js   (no dependencies)
const fs = require('fs'), zlib = require('zlib');

const CX = 0.5, CY = 0.53, S = 0.30, K = Math.cos(Math.PI / 6);
const V = { T: [CX, CY - S], UL: [CX - S * K, CY - S / 2], UR: [CX + S * K, CY - S / 2], C: [CX, CY], LL: [CX - S * K, CY + S / 2], LR: [CX + S * K, CY + S / 2], B: [CX, CY + S] };
const TIP_T = 0.42;                                    // pen position along LR -> B
const TIP = [V.LR[0] + (V.B[0] - V.LR[0]) * TIP_T, V.LR[1] + (V.B[1] - V.LR[1]) * TIP_T];
const GAP = 0.011;                                     // hairline gap between faces
const BG0 = [22, 30, 56], BG1 = [9, 13, 27];
const INK = [232, 246, 255], PEN = [255, 159, 67];

const mix = (a, b, t) => a.map((v, i) => v + (b[i] - v) * t);
function inside(p, x, y) { let c = false; for (let i = 0, j = p.length - 1; i < p.length; j = i++) { const [xi, yi] = p[i], [xj, yj] = p[j]; if ((yi > y) !== (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi) c = !c; } return c; }
function shrink(p, g) { const c = p.reduce((a, q) => [a[0] + q[0] / p.length, a[1] + q[1] / p.length], [0, 0]); return p.map(([x, y]) => { const dx = x - c[0], dy = y - c[1], l = Math.hypot(dx, dy); return [x - dx / l * g, y - dy / l * g]; }); }
function seg(px, py, a, b) { const vx = b[0] - a[0], vy = b[1] - a[1]; const t = Math.max(0, Math.min(1, ((px - a[0]) * vx + (py - a[1]) * vy) / (vx * vx + vy * vy))); return [Math.hypot(px - a[0] - vx * t, py - a[1] - vy * t), t]; }

const TOP = shrink([V.T, V.UR, V.C, V.UL], GAP), LEFT = shrink([V.UL, V.C, V.B, V.LL], GAP), RIGHT = [V.C, V.UR, V.LR, V.B];
const topCol = (x, y) => mix([168, 236, 255], [76, 205, 255], Math.min(1, Math.max(0, (y - (CY - S)) / S)));
const leftCol = (x, y) => mix([124, 104, 255], [72, 52, 205], Math.min(1, Math.max(0, (y - (CY - S / 2)) / (S * 1.5))));

// Colour (rgb) and coverage at a point, painted back to front.
function shade(x, y) {
  let col = mix(BG0, BG1, y);
  const over = (c, a) => { col = mix(col, c, a); };
  if (inside(RIGHT, x, y)) over([76, 205, 255], 0.07);                       // the face to come
  const g = Math.hypot(x - TIP[0], y - TIP[1]);
  if (g < 0.16) over(PEN, 0.30 * (1 - g / 0.16) ** 2);                        // pen glow
  if (inside(TOP, x, y)) col = topCol(x, y);
  if (inside(LEFT, x, y)) col = leftCol(x, y);
  // traced outline of the right face: done up to the pen, then dashed construction line
  const W = 0.0135;
  const solid = [[V.C, V.UR], [V.UR, V.LR], [V.LR, TIP]];
  for (const [a, b] of solid) if (seg(x, y, a, b)[0] < W) col = INK;
  const [dd, t] = seg(x, y, TIP, V.B);
  if (dd < W * 0.62 && t > 0.12 && Math.floor(t * 5.5) % 2 === 0) col = mix(INK, BG0, 0.35);
  const [dc] = seg(x, y, V.B, V.C);
  if (dc < W * 0.62 && Math.floor(seg(x, y, V.B, V.C)[1] * 6.5) % 2 === 1 && !inside(LEFT, x, y)) col = mix(INK, BG0, 0.35);
  // pen tip
  if (g < 0.034) col = g < 0.016 ? [255, 246, 232] : PEN;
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

// SVG for the web.
const U = (v) => (v * 512).toFixed(1), P = (p) => p.map(([x, y]) => `${U(x)},${U(y)}`).join(' ');
fs.writeFileSync('cuba.svg', `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512">
<defs>
<linearGradient id="bg" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="rgb(${BG0})"/><stop offset="1" stop-color="rgb(${BG1})"/></linearGradient>
<linearGradient id="top" x1="0" y1="${U(CY - S)}" x2="0" y2="${U(CY)}" gradientUnits="userSpaceOnUse"><stop offset="0" stop-color="#a8ecff"/><stop offset="1" stop-color="#4ccdff"/></linearGradient>
<linearGradient id="left" x1="0" y1="${U(CY - S / 2)}" x2="0" y2="${U(CY + S)}" gradientUnits="userSpaceOnUse"><stop offset="0" stop-color="#7c68ff"/><stop offset="1" stop-color="#4834cd"/></linearGradient>
<radialGradient id="glow"><stop offset="0" stop-color="#ff9f43" stop-opacity=".45"/><stop offset="1" stop-color="#ff9f43" stop-opacity="0"/></radialGradient>
</defs>
<rect width="512" height="512" rx="115" fill="url(#bg)"/>
<polygon points="${P(RIGHT)}" fill="#4ccdff" fill-opacity=".07"/>
<circle cx="${U(TIP[0])}" cy="${U(TIP[1])}" r="${U(0.16)}" fill="url(#glow)"/>
<polygon points="${P(TOP)}" fill="url(#top)"/>
<polygon points="${P(LEFT)}" fill="url(#left)"/>
<polyline points="${P([V.C, V.UR, V.LR, TIP])}" fill="none" stroke="#e8f6ff" stroke-width="${U(0.027)}" stroke-linejoin="round" stroke-linecap="round"/>
<line x1="${U(TIP[0])}" y1="${U(TIP[1])}" x2="${U(V.B[0])}" y2="${U(V.B[1])}" stroke="#e8f6ff" stroke-opacity=".6" stroke-width="${U(0.017)}" stroke-dasharray="${U(0.03)} ${U(0.03)}" stroke-dashoffset="${U(-0.02)}"/>
<circle cx="${U(TIP[0])}" cy="${U(TIP[1])}" r="${U(0.034)}" fill="#ff9f43"/>
<circle cx="${U(TIP[0])}" cy="${U(TIP[1])}" r="${U(0.016)}" fill="#fff6e8"/>
</svg>
`);
console.log('icons written');
