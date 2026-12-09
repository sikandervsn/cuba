// One model description, two scripts: a Cuba command list and a SolidCraft command script that
// build the same parts from the same numbers. Each part is its own body in both apps.
//
//   const m = require('./lib').model();
//   m.part('Block', 'aluminum', '#9aa4ad');
//   const s = m.sketch(m.frame([0,0,0], [1,0,0], [0,1,0]), [m.rect(-10,-10,10,10)]);
//   m.extrude(s, 20);
//   m.write('name');   // name.cuba.json and name.sc.json next to the generator

const fs = require('fs');
const path = require('path');

const r6 = (v) => Math.round(v * 1e6) / 1e6;
const p3 = (p) => p.map(r6);
const sub = (a, b) => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
const add = (a, b) => [a[0] + b[0], a[1] + b[1], a[2] + b[2]];
const mul = (a, k) => [a[0] * k, a[1] * k, a[2] * k];
const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
const unit = (a) => mul(a, 1 / Math.hypot(...a));
const rad = (d) => d * Math.PI / 180;
// Turn a point or direction about the X, Y or Z axis through the origin.
const rotX = (p, d) => { const c = Math.cos(rad(d)), s = Math.sin(rad(d)); return [p[0], p[1] * c - p[2] * s, p[1] * s + p[2] * c]; };
const rotY = (p, d) => { const c = Math.cos(rad(d)), s = Math.sin(rad(d)); return [p[0] * c + p[2] * s, p[1], -p[0] * s + p[2] * c]; };
const rotZ = (p, d) => { const c = Math.cos(rad(d)), s = Math.sin(rad(d)); return [p[0] * c - p[1] * s, p[0] * s + p[1] * c, p[2]]; };

function model() {
  const cuba = [];        // Cuba commands
  const sc = [];          // SolidCraft commands
  const parts = [];       // {name, material, color, features}
  let cur = null;         // current part
  let nsk = 0;            // SolidCraft sketch names
  let nft = 0;            // SolidCraft feature names

  const opName = (op) => ({ Join: 'join', Cut: 'cut', Intersect: 'intersect' })[op];
  // The first solid of a part makes its body; later ones join or cut that body only.
  const scOp = (op) => {
    if (!cur.hasBody) {
      if (op !== 'Join') throw new Error(`${cur.name}: the first solid of a part must join`);
      cur.hasBody = true;
      return { operation: 'new', body_name: cur.name };
    }
    return { operation: opName(op), targets: [cur.name] };
  };
  const cubaAdd = (feature) => { cuba.push({ cmd: 'add', feature }); return cur.n++; };

  const m = {
    rotX, rotY, rotZ, add, sub, mul, cross, unit, dot, rad,
    /// A sketch plane: origin, sketch x and sketch y directions in the world (y is made square to x).
    frame(o, x, y) {
      const xu = unit(x); const n = unit(cross(xu, y)); const yu = cross(n, xu);
      return { o: p3(o), x: p3(xu), y: p3(yu), n: p3(n) };
    },
    rect: (x0, y0, x1, y1) => ({ t: 'rect', x0: r6(x0), y0: r6(y0), x1: r6(x1), y1: r6(y1) }),
    circle: (cx, cy, r) => ({ t: 'circle', cx: r6(cx), cy: r6(cy), r: r6(r) }),
    poly: (pts) => ({ t: 'poly', pts: pts.map((p) => [r6(p[0]), r6(p[1])]) }),

    part(name, material, color) {
      cur = { name, material, color, n: 0, hasBody: false };
      if (!parts.length) cuba.push({ cmd: 'set_part', index: 0, name });
      else cuba.push({ cmd: 'add_part', name });
      cuba.push({ cmd: 'material', name: material });
      parts.push(cur);
    },
    sketch(fr, shapes) {
      const shapes2 = shapes.map((s) => s.t === 'rect' ? { shape: 'Rect', x0: s.x0, y0: s.y0, x1: s.x1, y1: s.y1 }
        : s.t === 'circle' ? { shape: 'Circle', cx: s.cx, cy: s.cy, r: s.r }
          : { shape: 'Poly', pts: s.pts });
      const k = cubaAdd({ type: 'Sketch', plane: 'XY', frame: { origin: fr.o, normal: fr.n, x: fr.x }, shapes: shapes2 });
      const name = `S${++nsk}`;
      sc.push({ command: 'sketch.create', params: { plane: { origin: fr.o, x_dir: fr.x, y_dir: fr.y }, name } });
      for (const s of shapes) {
        if (s.t === 'rect') sc.push({ command: 'sketch.rectangle.two_point', params: { p0: [s.x0, s.y0], p1: [s.x1, s.y1] } });
        else if (s.t === 'circle') sc.push({ command: 'sketch.circle.center', params: { center: [s.cx, s.cy], radius: s.r } });
        else sc.push({ command: 'sketch.line', params: { points: s.pts, closed: true } });
      }
      sc.push({ command: 'sketch.finish', params: {} });
      return { k, name };
    },
    extrude(s, distance, op = 'Join', symmetric = false) {
      const k = cubaAdd({ type: 'Extrude', sketch: s.k, distance: r6(distance), symmetric, op });
      const p = { sketch: s.name, distance: r6(Math.abs(distance)), name: `F${++nft}`, ...scOp(op) };
      if (symmetric) p.direction = 'symmetric'; else if (distance < 0) p.direction = 'negative';
      sc.push({ command: 'solid.extrude', params: p });
      return { k, name: p.name };
    },
    /// Full turn about the sketch's x or y axis (through the sketch origin).
    revolve(s, axis = 'y', op = 'Join') {
      const k = cubaAdd({ type: 'Revolve', sketch: s.k, axis_x: axis === 'x', angle_deg: 360, op });
      sc.push({ command: 'solid.revolve', params: { sketch: s.name, axis, angle: 360, name: `F${++nft}`, ...scOp(op) } });
      return { k, name: `F${nft}` };
    },
    loft(sketches, op = 'Join') {
      const k = cubaAdd({ type: 'Loft', sketches: sketches.map((s) => s.k), op });
      sc.push({ command: 'solid.loft', params: { sections: sketches.map((s) => ({ sketch: s.name })), name: `F${++nft}`, ...scOp(op) } });
      return { k, name: `F${nft}` };
    },
    cyl(base, dir, radius, height, op = 'Join') {
      const d = p3(unit(dir));
      const k = cubaAdd({ type: 'Cylinder', base: p3(base), dir: d, radius: r6(radius), height: r6(height), op });
      sc.push({ command: 'solid.cylinder', params: { base: p3(base), axis: d, radius: r6(radius), height: r6(height), name: `F${++nft}`, ...scOp(op) } });
      return { k, name: `F${nft}` };
    },
    box(corner, size, op = 'Join') {
      const k = cubaAdd({ type: 'Box', corner: p3(corner), size: p3(size), op });
      const center = p3(add(corner, mul(size, 0.5)));
      sc.push({ command: 'solid.box', params: { center, length: r6(size[0]), width: r6(size[1]), height: r6(size[2]), name: `F${++nft}`, ...scOp(op) } });
      return { k, name: `F${nft}` };
    },
    /// Copies of earlier features of this part (`feats`: what extrude/cyl/... returned) turned about
    /// the world X, Y or Z axis, `count` in all, spread over a full turn.
    circular(feats, axis, count) {
      cubaAdd({ type: 'CircularPattern', count, axis, angle_deg: 360, features: feats.map((f) => f.k) });
      sc.push({ command: 'solid.pattern.circular', params: { features: feats.map((f) => f.name), axis, count, name: `F${++nft}` } });
    },
    write(dir, name) {
      for (const p of parts) if (p.color) sc.push({ command: 'appearance.assign', params: { bodies: [p.name], color: p.color } });
      fs.writeFileSync(path.join(dir, `${name}.cuba.json`), JSON.stringify(cuba));
      fs.writeFileSync(path.join(dir, `${name}.sc.json`), JSON.stringify({ commands: sc }));
      const feats = cuba.filter((c) => c.cmd === 'add').length;
      console.log(`${name}: ${parts.length} parts, ${feats} Cuba features, ${sc.length} SolidCraft commands`);
    },
  };
  return m;
}

module.exports = { model };
