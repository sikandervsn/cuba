// A 60° V16 engine, twin-turbo: 16 parts, every one built from plain numbers so Cuba and
// SolidCraft get the same geometry. node v16.js  ->  v16.cuba.json, v16.sc.json
const m = require('./lib').model();
const { rotX, add, mul, cross } = m;

const N = 8, P = 112, OFF = 28;            // cylinders per bank, pitch, right bank offset (rod width)
const BORE = 48, D = 300;                  // bore radius, deck height from the crank axis
const XL = -90, XR = (N - 1) * P + OFF + 90, LEN = XR - XL;
const BANK = [
  { name: 'R', d: [0, 0.5, Math.sqrt(3) / 2], out: [0, Math.sqrt(3) / 2, -0.5], dx: OFF },
  { name: 'L', d: [0, -0.5, Math.sqrt(3) / 2], out: [0, -Math.sqrt(3) / 2, -0.5], dx: 0 },
];
const at = (x, b, along, side = 0) => add(add([x, 0, 0], mul(b.d, along)), mul(b.out, side));
const yz = (x) => m.frame([x, 0, 0], [0, 1, 0], [0, 0, 1]);              // plane across the crank, normal +X
// Plane whose sketch y runs along world X (for turning a profile about a line parallel to X).
const axial = (o) => m.frame(o, [0, 1, 0], [1, 0, 0]);
const ring = (x0, x1, r0, r1, c = [0, 0]) => [m.rect(r0, x0, r1, x1)];  // radial r0..r1, axial x0..x1 (relative)

// ---------- Crankcase / block ----------
m.part('Block', 'aluminum', '#b9c0c8');
const dk = (b, s) => { const p = at(0, b, D, s); return [p[1], p[2]]; };
const R0 = BANK[0], L0 = BANK[1];
m.extrude(m.sketch(yz(XL), [m.poly([
  [-170, -110], [170, -110], [182, 30], dk(R0, 76), dk(R0, -76), [42, 175], [-42, 175], dk(L0, -76), dk(L0, 76), [-182, 30],
])]), LEN);
m.cyl([XL - 1, 0, 0], [1, 0, 0], 82, LEN + 2, 'Cut');                    // crank tunnel
for (const b of BANK) for (let i = 0; i < N; i++) m.cyl(at(i * P + b.dx, b, 90), b.d, BORE, D - 80, 'Cut');   // 16 bores
for (let j = 0; j <= N; j++) for (const s of [-1, 1]) {                 // main bearing bolt bosses
  const x = j * P + 14 - P / 2 + (j === 0 ? 30 : j === N ? -30 : 0);
  m.cyl([x, s * 170, -70], [0, s, 0], 15, 24);
  m.cyl([x, s * 170, -20], [0, s, 0], 11, 18);
}
for (const s of [-1, 1]) m.box([XL + 120, s > 0 ? 178 : -218, -40], [LEN - 240, 40, 22]);  // engine mount rails

// ---------- Crankshaft ----------
m.part('Crankshaft', 'steel', '#6c7178');
const THETA = [0, 180, 90, 270, 270, 90, 180, 0], STROKE = 55;
const web = (th) => {                       // web outline: round end round the pin, counterweight opposite
  const pts = [];
  for (let a = -90; a <= 90; a += 15) pts.push([STROKE + 42 * Math.cos(m.rad(a)), 42 * Math.sin(m.rad(a))]);
  for (let a = 115; a <= 245; a += 10) pts.push([100 * Math.cos(m.rad(a)), 100 * Math.sin(m.rad(a))]);
  const c = Math.cos(m.rad(th)), s = Math.sin(m.rad(th));
  return pts.map(([u, v]) => [u * c - v * s, u * s + v * c]);
};
let xPrev = XL - 10;
m.cyl([XL - 120, 0, 0], [1, 0, 0], 30, 120);                               // snout
for (let i = 0; i < N; i++) {
  const xc = i * P + OFF / 2, th = THETA[i];
  const pin = [0, STROKE * Math.cos(m.rad(th)), STROKE * Math.sin(m.rad(th))];
  m.cyl([xPrev, 0, 0], [1, 0, 0], 40, xc - 46 - xPrev);                     // main journal
  m.extrude(m.sketch(yz(xc - 46), [m.poly(web(th))]), 16);                 // front web
  m.cyl(add(pin, [xc - 31, 0, 0]), [1, 0, 0], 33, 62);                     // crank pin (both rods)
  m.extrude(m.sketch(yz(xc + 30), [m.poly(web(th))]), 16);                 // rear web
  xPrev = xc + 46;
}
m.cyl([xPrev, 0, 0], [1, 0, 0], 40, XR - xPrev);
m.cyl([XR, 0, 0], [1, 0, 0], 70, 12);                                       // flywheel flange

// ---------- Oil pan ----------
m.part('Oil pan', 'aluminum', '#3d4248');
m.box([XL + 10, -160, -250], [LEN - 20, 320, 140]);
m.box([XL + 10 + LEN * 0.55, -110, -300], [LEN * 0.4 - 20, 220, 60]);    // deep sump
for (let k = 0; k < 16; k++) for (const s of [-1, 1]) m.box([XL + 40 + k * (LEN - 80) / 15, s > 0 ? 160 : -168, -245], [8, 8, 125]);  // cooling ribs
m.cyl([XL + LEN * 0.75, 0, -301], [0, 0, 1], 14, 12, 'Cut');                // drain hole

// ---------- Heads, valve covers, coil packs ----------
for (const b of BANK) {
  const xdir = [1, 0, 0], ydir = cross(b.d, xdir);                          // ydir is +out or -out
  const deck = m.frame(at(XL + 20, b, D), xdir, ydir);
  m.part(`Head ${b.name}`, 'aluminum', '#d3d7db');
  m.extrude(m.sketch(deck, [m.rect(0, -80, LEN - 40, 80)]), 88);
  for (let i = 0; i < N; i++) {                                             // exhaust and intake port faces
    m.cyl(at(i * P + b.dx, b, D + 44, 78), b.out, 26, 10);
    m.cyl(at(i * P + b.dx, b, D + 44, -78), mul(b.out, -1), 24, 10);
  }
  m.part(`Cover ${b.name}`, 'aluminum', '#b3261e');
  const top = m.frame(at(XL + 30, b, D + 88), xdir, ydir);
  m.extrude(m.sketch(top, [m.rect(0, -66, LEN - 60, 66)]), 34);
  for (const s of [-46, 0, 46]) m.extrude(m.sketch(m.frame(at(XL + 40, b, D + 122, 0), xdir, ydir), [m.rect(0, s - 4, LEN - 80, s + 4)]), 8); // ribs
  m.part(`Coils ${b.name}`, 'steel', '#222428');
  for (let i = 0; i < N; i++) {
    m.cyl(at(i * P + b.dx, b, D + 120, 0), b.d, 15, 52);
    m.box(add(at(i * P + b.dx - 14, b, D + 168, 0), [0, -14, -14]), [28, 28, 28]);
  }
}

// ---------- Exhaust: runners into one collector per bank ----------
const coll = {};
for (const b of BANK) {
  m.part(`Exhaust ${b.name}`, 'steel', '#8a5a3c');
  const dir = m.unit(add(b.out, [0, 0, -0.55]));
  let end;
  for (let i = 0; i < N; i++) {
    const p = at(i * P + b.dx, b, D + 44, 86);
    m.cyl(p, dir, 22, 150);
    end = add(p, mul(dir, 150));
  }
  coll[b.name] = end;
  m.cyl([XL + 30, end[1], end[2]], [1, 0, 0], 42, XR + 60 - XL - 30);
}

// ---------- Twin turbos at the back ----------
for (const b of BANK) {
  m.part(`Turbo ${b.name}`, 'steel', '#9ea3a8');
  const c = [XR + 140, coll[b.name][1], coll[b.name][2]];
  m.cyl(add(c, [-70, 0, 0]), [1, 0, 0], 50, 210);                                 // bearing housing + shaft line
  m.revolve(m.sketch(axial(add(c, [-40, 0, 0])), [m.circle(78, 0, 34)]), 'y');   // turbine scroll
  m.revolve(m.sketch(axial(add(c, [80, 0, 0])), [m.circle(92, 0, 38)]), 'y');    // compressor scroll
  m.cyl(add(c, [-140, 0, 0]), [1, 0, 0], 42, 90);                                 // turbine inlet from the collector
  m.cyl(add(c, [130, 0, 0]), [1, 0, 0], 52, 70);                                  // compressor inlet
  m.cyl(add(c, [135, 0, 0]), [1, 0, 0], 44, 70, 'Cut');                           // inlet bore
  m.cyl(add(c, [80, 0, 92]), [0, 0, 1], 30, 120);                                  // charge pipe up
}

// ---------- Intake: plenum in the V with 16 runners ----------
m.part('Intake', 'aluminum', '#c9ced3');
const PZ = 400;
m.cyl([XL + 50, 0, PZ], [1, 0, 0], 62, LEN - 100);
for (const b of BANK) for (let i = 0; i < N; i++) {
  const x = i * P + b.dx, tgt = at(x, b, D + 44, -86), base = [x, 0, PZ];
  const v = [0, tgt[1] - base[1], tgt[2] - base[2]];
  m.cyl(base, v, 21, Math.hypot(v[1], v[2]));
}
m.cyl([XL + 50, 0, PZ], [-1, 0, 0], 50, 110);                     // throttle body
m.cyl([XL - 61, 0, PZ], [1, 0, 0], 43, 100, 'Cut');                // throttle bore
m.cyl([XL - 55, 0, PZ], [1, 0, 0], 43, 6);                         // throttle plate

// ---------- Front drive: pulleys, belt grooves, alternator, water pump ----------
m.part('Front drive', 'steel', '#2b2e33');
const FX = XL - 110;
m.cyl([FX, 0, 0], [1, 0, 0], 120, 36);                                            // crank pulley + damper
for (let g = 0; g < 5; g++) m.revolve(m.sketch(axial([FX + 5 + g * 6, 0, 0]), [m.rect(114, 0, 121, 3)]), 'y', 'Cut');
m.cyl([FX + 4, 0, 250], [1, 0, 0], 66, 30);                                        // water pump pulley
m.cyl([FX + 34, 0, 250], [1, 0, 0], 50, 76);                                       // water pump body
for (const b of BANK) m.cyl([FX + 4, ...at(0, b, D + 40).slice(1)], [1, 0, 0], 84, 26);   // cam pulleys
m.cyl([FX - 60, 190, 140], [1, 0, 0], 70, 140);                                     // alternator
m.cyl([FX - 70, 190, 140], [1, 0, 0], 38, 12);                                      // its pulley
m.cyl([FX + 80, 190, 140], [1, 0, 0], 18, 110);                                     // bracket arm

// ---------- Flywheel with starter ring gear ----------
m.part('Flywheel', 'steel', '#7d838a');
const TEETH = 132, gear = [];
for (let k = 0; k < TEETH * 2; k++) { const r = k % 2 ? 222 : 232, a = m.rad(k * 180 / TEETH); gear.push([r * Math.cos(a), r * Math.sin(a)]); }
m.extrude(m.sketch(yz(XR + 12), [m.poly(gear)]), 30);
for (let k = 0; k < 8; k++) { const a = m.rad(22.5 + k * 45); m.cyl([XR + 11, 140 * Math.cos(a), 140 * Math.sin(a)], [1, 0, 0], 30, 32, 'Cut'); }  // lightening holes
m.cyl([XR + 11, 0, 0], [1, 0, 0], 28, 32, 'Cut');

m.write(__dirname, 'v16');
