// Generates robot_arm.json: a six-axis industrial robot arm, posed, as a 6-part Cuba assembly.
// Run: node make_robot_arm.js  (writes robot_arm.json next to this file)
const fs = require('fs');
const path = require('path');

const J1 = 30;          // base rotation, degrees about Z
const SHOULDER = -62;   // upper arm pitch (negative = up)
const ELBOW = 12;       // forearm pitch
const WRIST = 58;       // tool pitch
const UPPER = 300, FORE = 280, WRIST_LEN = 90;

const rad = (d) => d * Math.PI / 180;
const rz = (p, d) => { const c = Math.cos(rad(d)), s = Math.sin(rad(d)); return [p[0] * c - p[1] * s, p[0] * s + p[1] * c, p[2]]; };
const ry = (p, d) => { const c = Math.cos(rad(d)), s = Math.sin(rad(d)); return [p[0] * c + p[2] * s, p[1], -p[0] * s + p[2] * c]; };
const add = (a, b) => [a[0] + b[0], a[1] + b[1], a[2] + b[2]];
const r3 = (p) => p.map((v) => Math.round(v * 1000) / 1000);

const cmds = [];
let feat = 0; // feature index inside the current part
const f = (feature) => { cmds.push({ cmd: 'add', feature }); return feat++; };
const part = (name, material, first) => {
  if (first) cmds.push({ cmd: 'set_part', index: 0, name, fixed: true });
  else cmds.push({ cmd: 'add_part', name });
  cmds.push({ cmd: 'material', name: material });
  feat = 0;
};
const sketch = (plane, offset, shapes) => f({ type: 'Sketch', plane, offset, constraints: [], shapes });
const rect = (x0, y0, x1, y1) => ({ shape: 'Rect', x0, y0, x1, y1 });
const circle = (cx, cy, r) => ({ shape: 'Circle', cx, cy, r });
const extrude = (sk, distance, op = 'Join', symmetric = false) => f({ type: 'Extrude', sketch: sk, distance, symmetric, op });
const box = (corner, size, op = 'Join') => f({ type: 'Box', corner, size, op });
const cyl = (base, axis, radius, height, op = 'Join') => f({ type: 'Cylinder', base, axis, radius, height, op });
const loft = (a, b) => f({ type: 'Loft', sketches: [a, b], op: 'Join' });
const fillet = (radius, edges) => f({ type: 'Fillet', radius, edges });
const chamfer = (distance, edges) => f({ type: 'Chamfer', distance, edges });
const move = (at, rot) => f({ type: 'Move', at: r3(at), rot });

// ---------- 1. Base: bolted flange, ribbed pedestal ----------
part('Base', 'steel', true);
const holes = [];
for (let k = 0; k < 6; k++) { const a = rad(k * 60 + 30); holes.push(circle(+(94 * Math.cos(a)).toFixed(3), +(94 * Math.sin(a)).toFixed(3), 7)); }
const s0 = sketch('XY', 0, [circle(0, 0, 115), ...holes]);
extrude(s0, 18);
chamfer(3, [[115, 0, 18]]);
cyl([0, 0, 18], 'Z', 78, 62);
for (let k = 0; k < 6; k++) {                   // six ribs between the bolts
  const a = k * 60;
  f({ type: 'Box', corner: r3(rz([76, -5, 18], a)), size: [30, 10, 34], rot: [0, 0, a], op: 'Join' });
}
cyl([0, 0, 80], 'Z', 70, 6);                   // bearing ring
box([-112, -16, 18], [26, 32, 22]);           // cable connector block
cyl([-112, 0, 29], 'X', 9, 8, 'Cut');         // connector socket

// ---------- 2. Turntable with shoulder yoke and J2 motor ----------
part('Turntable', 'aluminum');
cyl([0, 0, 86], 'Z', 72, 34);
box([-50, 38, 120], [100, 22, 80]);
box([-50, -60, 120], [100, 22, 80]);
cyl([0, 38, 200], 'Y', 50, 22);
cyl([0, -60, 200], 'Y', 50, 22);
cyl([0, 60, 200], 'Y', 34, 42);               // J2 motor
cyl([0, 102, 200], 'Y', 24, 8);               // motor end cap
cyl([0, -60, 200], 'Y', 14, 22, 'Cut');       // shaft bore
box([-64, -38, 120], [24, 76, 40]);           // rear cable housing
fillet(4, [[0, 72, 120]]);
move([0, 0, 0], [0, 0, J1]);

// ---------- 3. Upper arm: tapered hollow-look link with a window ----------
part('Upper arm', 'aluminum');
const a0 = sketch('YZ', 30, [rect(-30, -44, 30, 44)]);
const a1 = sketch('YZ', UPPER - 20, [rect(-24, -30, 24, 30)]);
loft(a0, a1);
cyl([0, -36, 0], 'Y', 52, 72);                // shoulder hub
cyl([UPPER, -30, 0], 'Y', 38, 60);            // elbow hub
const w = sketch('XZ', 0, [{ shape: 'Slot', x0: 95, y0: 0, x1: 215, y1: 0, r: 17 }]);
extrude(w, 120, 'Cut', true);
cyl([0, -36, 0], 'Y', 18, 72, 'Cut');         // shoulder bore
cyl([UPPER, -30, 0], 'Y', 12, 60, 'Cut');     // elbow bore
const shoulder = [0, 0, 200];
move(rz(shoulder, J1), [0, SHOULDER, J1]);
const elbow = add(shoulder, ry([UPPER, 0, 0], SHOULDER));

// ---------- 4. Forearm: clevis, J3/J4 motor behind, tapered link ----------
part('Forearm', 'aluminum');
cyl([0, 31, 0], 'Y', 42, 20);
cyl([0, -51, 0], 'Y', 42, 20);
box([0, 31, -40], [60, 20, 80]);
box([0, -51, -40], [60, 20, 80]);
box([-92, -51, -20], [50, 102, 50]);          // bridge behind the elbow
cyl([-160, 0, 0], 'X', 34, 70);               // J3 motor
cyl([-172, 0, 0], 'X', 26, 12);               // motor end cap
const b0 = sketch('YZ', 44, [rect(-51, -36, 51, 36)]);
const b1 = sketch('YZ', FORE - 10, [rect(-26, -26, 26, 26)]);
loft(b0, b1);
cyl([FORE - 12, 0, 0], 'X', 30, 12);          // wrist bearing collar
move(rz(elbow, J1), [0, ELBOW, J1]);
const wrist = add(elbow, ry([FORE, 0, 0], ELBOW));

// ---------- 5. Wrist: roll body and pitch fork ----------
part('Wrist', 'aluminum');
cyl([1, 0, 0], 'X', 26, 45);
box([40, 19, -26], [WRIST_LEN - 40, 12, 52]);
box([40, -31, -26], [WRIST_LEN - 40, 12, 52]);
cyl([WRIST_LEN, 19, 0], 'Y', 26, 12);
cyl([WRIST_LEN, -31, 0], 'Y', 26, 12);
box([36, -31, -26], [10, 62, 52]);            // fork root
move(rz(wrist, J1), [0, ELBOW, J1]);
const flange = add(wrist, ry([WRIST_LEN, 0, 0], ELBOW));

// ---------- 6. Tool flange and two-finger gripper ----------
part('Gripper', 'steel');
cyl([0, -18, 0], 'Y', 22, 36);                // pitch hub between the fork ears
cyl([0, 0, 0], 'X', 17, 52);
const fl = sketch('YZ', 52, [circle(0, 0, 36), ...[0, 1, 2, 3, 4, 5].map((k) => circle(+(26 * Math.cos(rad(k * 60))).toFixed(3), +(26 * Math.sin(rad(k * 60))).toFixed(3), 3))]);
extrude(fl, 10);
box([62, -44, -20], [36, 88, 40]);            // gripper body
box([98, 18, -13], [58, 12, 26]);             // finger
box([98, -30, -13], [58, 12, 26]);            // finger
box([142, 8, -13], [14, 10, 26]);             // finger tip pads
box([142, -18, -13], [14, 10, 26]);
chamfer(2, [[98, -44, 0]]);
move(rz(flange, J1), [0, ELBOW + WRIST, J1]);

cmds.push({ cmd: 'select_part', index: 0 });
cmds.push({ cmd: 'interference' });
cmds.push({ cmd: 'info' });

fs.writeFileSync(path.join(__dirname, 'robot_arm.json'), JSON.stringify(cmds, null, 1));
console.log(cmds.length + ' commands');
