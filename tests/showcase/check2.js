const m = require('./lib').model();
m.part('Rotor', 'titanium', '#aaaaaa');
m.cyl([0, 0, 0], [1, 0, 0], 50, 20);
const fr = m.frame([10, 0, 45], m.rotZ([1, 0, 0], 0), m.rotX([0, 0, 1], 0));    // placeholder
const bf = m.frame([10, 0, 0], [0, 0, 1], m.rotZ([1, 0, 0], 0));
// a blade: thin plate standing out radially along +Z from r=45 to r=90, turned 30° about Z
const blade = m.frame([10, 0, 45], m.rotZ([1, 0, 0], 30), [0, 0, 1]);
const b1 = m.extrude(m.sketch(blade, [m.rect(-8, 0, 8, 45)]), 1.5, 'Join', true);
m.circular([b1], 'X', 12);
m.write(__dirname, 'check2');
