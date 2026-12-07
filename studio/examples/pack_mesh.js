// Packs binary STL parts into one small file for the website viewer.
// node pack_mesh.js out.bin part0.stl part1.stl ...
// Layout (little endian): u32 magic 'CUBM', u32 parts, then per part u32 nv, nt, ne;
// then per part: i16 xyz * nv (units of 1/40 mm), u16 tri indices * 3nt, u16 edge indices * 2ne (padded to 4 bytes).
const fs = require('fs');
const [, , out, ...files] = process.argv;
const Q = 40; // 0.025 mm steps
const parts = files.map((file) => {
  const b = fs.readFileSync(file);
  const n = b.readUInt32LE(80);
  const verts = [], index = new Map(), tris = [];
  const id = (x, y, z) => {
    const q = [Math.round(x * Q), Math.round(y * Q), Math.round(z * Q)];
    const k = q.join(',');
    let i = index.get(k);
    if (i === undefined) { i = verts.length; index.set(k, i); verts.push(q); }
    return i;
  };
  for (let t = 0; t < n; t++) {
    const o = 84 + t * 50 + 12;
    const v = [0, 1, 2].map((j) => id(b.readFloatLE(o + j * 12), b.readFloatLE(o + j * 12 + 4), b.readFloatLE(o + j * 12 + 8)));
    if (v[0] !== v[1] && v[1] !== v[2] && v[0] !== v[2]) tris.push(v);
  }
  if (verts.length > 65535) throw new Error(file + ': too many vertices');
  // Face normals, then feature edges: open edges and creases sharper than 28 degrees.
  const nrm = tris.map(([a, c, d]) => {
    const A = verts[a], B = verts[c], C = verts[d];
    const u = [B[0] - A[0], B[1] - A[1], B[2] - A[2]], w = [C[0] - A[0], C[1] - A[1], C[2] - A[2]];
    const x = [u[1] * w[2] - u[2] * w[1], u[2] * w[0] - u[0] * w[2], u[0] * w[1] - u[1] * w[0]];
    const l = Math.hypot(...x) || 1;
    return x.map((s) => s / l);
  });
  const em = new Map();
  tris.forEach((t, i) => {
    for (let k = 0; k < 3; k++) {
      const a = t[k], c = t[(k + 1) % 3], key = a < c ? a + ',' + c : c + ',' + a;
      (em.get(key) || em.set(key, []).get(key)).push(i);
    }
  });
  const edges = [];
  const cos = Math.cos(28 * Math.PI / 180);
  for (const [key, fs2] of em) {
    let sharp = fs2.length !== 2;
    if (!sharp) { const p = nrm[fs2[0]], q = nrm[fs2[1]]; sharp = p[0] * q[0] + p[1] * q[1] + p[2] * q[2] < cos; }
    if (sharp) edges.push(key.split(',').map(Number));
  }
  return { verts, tris, edges };
});

const head = 8 + parts.length * 12;
let size = head;
for (const p of parts) { size += p.verts.length * 6 + p.tris.length * 6 + p.edges.length * 4; size += (4 - size % 4) % 4; }
const buf = Buffer.alloc(size);
buf.write('CUBM', 0, 'ascii');
buf.writeUInt32LE(parts.length, 4);
parts.forEach((p, i) => { buf.writeUInt32LE(p.verts.length, 8 + i * 12); buf.writeUInt32LE(p.tris.length, 12 + i * 12); buf.writeUInt32LE(p.edges.length, 16 + i * 12); });
let o = head;
for (const p of parts) {
  for (const v of p.verts) { buf.writeInt16LE(v[0], o); buf.writeInt16LE(v[1], o + 2); buf.writeInt16LE(v[2], o + 4); o += 6; }
  for (const t of p.tris) { for (const k of t) { buf.writeUInt16LE(k, o); o += 2; } }
  for (const e of p.edges) { buf.writeUInt16LE(e[0], o); buf.writeUInt16LE(e[1], o + 2); o += 4; }
  o += (4 - o % 4) % 4;
}
fs.writeFileSync(out, buf);
parts.forEach((p, i) => console.log(files[i], p.verts.length + ' verts', p.tris.length + ' tris', p.edges.length + ' edges'));
console.log(out, size + ' bytes');
