// A high-bypass turbofan, cut away to show the inside: twisted fan blades, an 8-stage compressor,
// annular combustor and a 6-stage turbine, about 800 blades. Air flows along +X.
// node turbofan.js  ->  turbofan.cuba.json, turbofan.sc.json
const m = require('./lib').model();
const { rotZ, add } = m;

// A plane containing the X axis and the radial direction +Z, for turning profiles about X:
// sketch x = radius (along +Z), sketch y = axial position (along +X); revolve about sketch y.
const meridian = (x0 = 0) => m.frame([x0, 0, 0], [0, 0, 1], [1, 0, 0]);
const rz = (pts) => pts.map(([r, x]) => [r, x]);       // profiles are written as [radius, x]
// Cut away the quarter of a body facing the viewer (y < 0, z > 0) between x0 and x1.
const cutaway = (x0, x1, r) => m.box([x0, -r - 10, 0], [x1 - x0, r + 10, r + 10], 'Cut');
// Airfoil outline, chord c along sketch x, thickness t: cambered, with a round leading edge and a
// blunt trailing edge (no knife edges, which make kinks where the blade meets the hub).
const airfoil = (c, t, n = 10) => {
  const up = [], lo = [];
  for (let i = 0; i <= n; i++) {
    const s = i / n, x = (s - 0.5) * c;
    const half = t * (0.18 + 2.2 * Math.sqrt(s) * (1 - s)) / 2, camber = 0.35 * t * Math.sin(Math.PI * s);
    up.push([x, camber + half]); lo.push([x, camber - half]);
  }
  return [...up, ...lo.reverse()];
};
// A small blade: a six-sided section (enough at this size, and a quarter of the faces).
const hexfoil = (c, t) => [[-c / 2, 0], [-c / 4, t / 2], [c / 4, t / 2], [c / 2, 0.15 * t], [c / 4, -t / 3], [-c / 4, -t / 3]];
// One blade of a row, standing along +Z at axial position x, chord turned `stagger` degrees from X.
const bladeFrame = (x, r, stagger) => m.frame([x, 0, r], rotZ([1, 0, 0], stagger), rotZ([0, 1, 0], stagger));
const row = (x, rHub, rTip, chord, stagger, t, count) => {
  const a = m.sketch(bladeFrame(x, rHub - 6, stagger), [m.poly(hexfoil(chord, t))]);
  const b = m.sketch(bladeFrame(x, rTip, stagger + 8), [m.poly(hexfoil(chord * 0.85, t * 0.7))]);
  m.circular([m.loft([a, b])], 'X', count);
};

// ---------- Spinner ----------
m.part('Spinner', 'titanium', '#d9dde2');
const ogive = [[0, -330]];
for (let i = 1; i <= 12; i++) { const s = i / 12; ogive.push([210 * Math.sin(s * Math.PI / 2), -330 + 330 * s]); }
m.revolve(m.sketch(meridian(), [m.poly([...ogive, [210, 30], [0, 30]])]), 'y');

// ---------- Fan: hub and 24 twisted blades ----------
m.part('Fan', 'titanium', '#a9b4bf');
m.cyl([20, 0, 0], [1, 0, 0], 212, 150);
{
  const sec = [[200, 160, 28, 18], [420, 210, 50, 10], [612, 235, 64, 6]];   // radius, chord, stagger, thickness
  const sk = sec.map(([r, c, st, t]) => m.sketch(bladeFrame(95, r, st), [m.poly(airfoil(c, t, 12))]));
  m.circular([m.loft(sk)], 'X', 24);
}

// ---------- Nacelle (cut away) ----------
m.part('Nacelle', 'aluminum', '#eef0f2');
m.revolve(m.sketch(meridian(), [m.poly(rz([
  [650, -300], [690, -296], [725, -270], [745, -200], [752, 0], [748, 500], [725, 1000], [690, 1380], [660, 1500],
  [640, 1500], [632, 1300], [624, 900], [620, 400], [620, 0], [626, -180], [636, -270],
]))]), 'y');
cutaway(-320, 1520, 760);

// ---------- Bypass outlet guide vanes ----------
m.part('Guide vanes', 'aluminum', '#c4cad0');
{
  const fr = m.frame([560, 0, 0], rotZ([1, 0, 0], 0), [0, 0, 1]);
  const v = m.extrude(m.sketch(m.frame([560, 0, 0], [Math.cos(m.rad(12)), 0, Math.sin(m.rad(12)) * 0], [0, 0, 1]), [m.rect(-55, 330, 55, 626)]), 8, 'Join', true);
  m.circular([v], 'X', 36);
}

// ---------- Core casing (cut away) ----------
m.part('Core casing', 'steel', '#8f969d');
m.revolve(m.sketch(meridian(), [m.poly(rz([
  [300, 230], [318, 220], [340, 260], [336, 800], [300, 1150], [262, 1500], [244, 1700], [228, 1700], [246, 1500], [284, 1150], [318, 800], [318, 300], [298, 260],
]))]), 'y');
cutaway(200, 1720, 350);

// ---------- Compressor: drum and 8 rotor stages ----------
m.part('Compressor', 'titanium', '#b7c3cc');
m.revolve(m.sketch(meridian(), [m.poly(rz([[0, 240], [235, 240], [215, 560], [180, 820], [0, 820]]))]), 'y');
for (let k = 0; k < 8; k++) {
  const x = 285 + k * 68, hub = 235 - k * 7.5, tip = 312 - k * 3.2;
  row(x, hub, tip, 46 - k * 2.5, 38 + k * 2, 5, 36 + k * 4);
}

// ---------- Combustor and fuel nozzles ----------
m.part('Combustor', 'copper', '#c07a4a');
m.revolve(m.sketch(meridian(), [m.poly(rz([[200, 850], [262, 850], [278, 950], [270, 1040], [205, 1040], [192, 950]]))]), 'y');
m.revolve(m.sketch(meridian(), [m.poly(rz([[210, 860], [252, 860], [266, 950], [258, 1030], [215, 1030], [204, 950]]))]), 'y', 'Cut');
{ const n = m.cyl([800, 0, 236], [1, 0, 0], 9, 70); m.circular([n], 'X', 20); }

// ---------- Turbine: drum and 6 stages ----------
m.part('Turbine', 'steel', '#7f6a5a');
m.revolve(m.sketch(meridian(), [m.poly(rz([[0, 1060], [190, 1060], [205, 1460], [0, 1460]]))]), 'y');
for (let k = 0; k < 6; k++) {
  const x = 1095 + k * 66, hub = 192 + k * 2.4, tip = 262 + k * 9;
  row(x, hub, tip, 34 + k * 2, -40 - k * 3, 6, 56 + k * 4);
}

// ---------- Shaft, exhaust plug, pylon ----------
m.part('Shaft', 'steel', '#5d6369');
m.cyl([-40, 0, 0], [1, 0, 0], 58, 1700);
m.part('Exhaust plug', 'steel', '#6e7378');
m.revolve(m.sketch(meridian(), [m.poly(rz([[0, 1450], [215, 1450], [200, 1600], [150, 1800], [60, 1980], [0, 2010]]))]), 'y');
m.part('Pylon', 'aluminum', '#dfe3e7');
m.extrude(m.sketch(m.frame([0, 0, 0], [1, 0, 0], [0, 0, 1]), [m.poly([[150, 735], [1450, 680], [1700, 900], [1700, 1050], [400, 1050]])]), 70, 'Join', true);

m.write(__dirname, 'turbofan');
