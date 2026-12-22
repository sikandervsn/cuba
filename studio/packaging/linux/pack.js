// Packs a built Linux cuba into a .tar.gz (any distribution, installs for one user) and a .deb
// (Debian, Ubuntu, Mint). Runs anywhere Node does, Windows included.
//   node packaging/linux/pack.js <cuba> <output folder>
const fs = require('fs'), path = require('path'), zlib = require('zlib');
const [exe, out] = process.argv.slice(2);
if (!exe || !out) { console.error('usage: node pack.js <cuba> <output folder>'); process.exit(1); }
const at = (...p) => path.join(__dirname, ...p), studio = at('..', '..');
const text = (f) => Buffer.from(fs.readFileSync(f, 'utf8').replace(/\r\n/g, '\n'));
const version = /^version = "(.+)"/m.exec(fs.readFileSync(path.join(studio, 'Cargo.toml'), 'utf8'))[1];
const bin = fs.readFileSync(exe);
if (bin.readUInt32BE(0) !== 0x7f454c46) { console.error(exe + ' is not a Linux program'); process.exit(1); }
const time = Math.floor(Date.now() / 1000);

function entry(name, data, mode) {
  const dir = data === null, h = Buffer.alloc(512), num = (v, o, n) => h.write(v.toString(8).padStart(n - 1, '0') + '\0', o);
  if (Buffer.byteLength(name) > 100) throw Error('name too long: ' + name);
  h.write(name, 0); num(mode, 100, 8); num(0, 108, 8); num(0, 116, 8); num(dir ? 0 : data.length, 124, 12); num(time, 136, 12);
  h.write('        ', 148); h.write(dir ? '5' : '0', 156); h.write('ustar\0' + '00', 257); h.write('root', 265); h.write('root', 297);
  h.write(h.reduce((a, b) => a + b, 0).toString(8).padStart(6, '0') + '\0 ', 148);
  return dir ? h : Buffer.concat([h, data, Buffer.alloc((512 - data.length % 512) % 512)]);
}
/** files: [name, data, mode]; the folders leading to them are added. */
function tgz(files, prefix = '') {
  const seen = new Set(), parts = [];
  for (const [n, data, mode] of files) {
    const d = n.split('/').slice(0, -1);
    d.forEach((_, i) => { const p = prefix + d.slice(0, i + 1).join('/') + '/'; if (!seen.has(p)) { seen.add(p); parts.push(entry(p, null, 0o755)); } });
    parts.push(entry(prefix + n, data, mode));
  }
  return zlib.gzipSync(Buffer.concat([...parts, Buffer.alloc(1024)]), { level: 9 });
}
fs.mkdirSync(out, { recursive: true });
const save = (n, b) => { fs.writeFileSync(path.join(out, n), b); console.log(`${n}: ${(b.length / 1e6).toFixed(1)} MB`); };
const svg = text(path.join(studio, 'assets', 'cuba.svg')), desktop = text(at('cuba.desktop')), mime = text(at('cuba.xml'));
const licence = Buffer.concat([text(path.join(studio, '..', 'LICENSE')), Buffer.from('\n\n'), text(path.join(studio, '..', 'THIRD_PARTY_LICENSES.txt'))]);

const top = `cuba-${version}/`;
save('Cuba-Linux-x64.tar.gz', tgz([[top + 'cuba', bin, 0o755], [top + 'install.sh', text(at('install.sh')), 0o755],
  [top + 'cuba.desktop', desktop, 0o644], [top + 'cuba.svg', svg, 0o644], [top + 'cuba.xml', mime, 0o644], [top + 'LICENSE.txt', licence, 0o644]]));

const data = [['usr/bin/cuba', bin, 0o755], ['usr/share/applications/cuba.desktop', desktop, 0o644],
  ['usr/share/doc/cuba/copyright', licence, 0o644], ['usr/share/icons/hicolor/scalable/apps/cuba.svg', svg, 0o644], ['usr/share/mime/packages/cuba.xml', mime, 0o644]];
const control = Buffer.from(`Package: cuba-cad
Version: ${version}
Architecture: amd64
Maintainer: sikandervsn <292755679+sikandervsn@users.noreply.github.com>
Installed-Size: ${Math.ceil(data.reduce((a, f) => a + f[1].length, 0) / 1024)}
Depends: libc6 (>= 2.31), libgl1, libegl1, libxkbcommon0, libxkbcommon-x11-0, libx11-6, libx11-xcb1, libxcursor1, libxi6, libxrandr2, libwayland-client0, libwayland-egl1, libdbus-1-3
Recommends: xdg-desktop-portal, fonts-dejavu-core
Section: graphics
Priority: optional
Homepage: https://cubacad.pages.dev
Description: Lightweight parametric CAD
 Sketches, constraints, solids, sheet metal, assemblies, STEP, STL and 3MF,
 for people and AI agents. Free for personal and commercial use.
`);
const member = (n, b) => Buffer.concat([Buffer.from(n.padEnd(16) + String(time).padEnd(12) + '0'.padEnd(6) + '0'.padEnd(6) + '100644'.padEnd(8) + String(b.length).padEnd(10) + '`\n'), b, Buffer.alloc(b.length % 2, 10)]);
save('Cuba-Linux-x64.deb', Buffer.concat([Buffer.from('!<arch>\n'), member('debian-binary', Buffer.from('2.0\n')),
  member('control.tar.gz', tgz([['control', control, 0o644]], './')), member('data.tar.gz', tgz(data, './'))]));
