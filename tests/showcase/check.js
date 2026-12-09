const m = require('./lib').model();
m.part('A', 'steel', '#888888');
m.box([0, 0, 0], [40, 30, 10]);                                   // 12000
m.cyl([20, 15, 10], [0, 0, 1], 5, 10);                             // +785.398
m.cyl([5, 5, -1], [0, 0, 1], 2, 12, 'Cut');                        // -125.664
const t = m.frame([60, 0, 0], [0, 1, 0], m.rotY([0, 0, 1], 20));  // tilted plane
m.part('B', 'aluminum', '#3388cc');
m.extrude(m.sketch(t, [m.rect(-5, 0, 5, 20)]), 4);                 // 800
m.extrude(m.sketch(t, [m.poly([[-5, 20], [5, 20], [0, 30]])]), -3);   // +150 (other side)
m.part('C', 'steel', '#cc8833');
m.revolve(m.sketch(m.frame([0, 80, 0], [1, 0, 0], [0, 0, 1]), [m.rect(10, 0, 20, 5)]), 'y'); // ring about the world Z through (0,80)
m.part('D', 'titanium', '#44aa66');
const a = m.sketch(m.frame([0, -60, 0], [1, 0, 0], [0, 1, 0]), [m.rect(-6, -2, 6, 2)]);
const b = m.sketch(m.frame([0, -60, 30], m.rotZ([1, 0, 0], 40), m.rotZ([0, 1, 0], 40)), [m.rect(-4, -1, 4, 1)]);
m.loft([a, b]);
m.write(__dirname, 'check');
