// Builds the Microsoft Store package (MSIX) of Cuba. The Store signs it, so it needs no certificate of ours.
//
//   node scripts/msix.js --name <Package/Identity/Name> --publisher "<CN=...>" --publisher-name "<display name>"
//   Store values: --name sikandervsn.CubaCAD --publisher "CN=1CF2D0A2-4670-4E07-91F6-283222233503" --publisher-name sikandervsn
//
// The three values come from Partner Center: your app > Product management > Product identity.
// Without them it builds a local test package (Name Cuba.Test, Publisher CN=CubaTest).
// Needs: studio/target/release/cuba.exe (cargo build --release), the Windows SDK (makeappx, makepri) and ffmpeg.
// Output: dist/msix/Cuba_<version>_x64.msix, and the folder it was packed from (dist/msix/layout).
const { execFileSync } = require("child_process");
const fs = require("fs");
const path = require("path");

const root = path.resolve(__dirname, "..");
const arg = (k, d) => { const i = process.argv.indexOf("--" + k); return i > 0 ? process.argv[i + 1] : d; };
const name = arg("name", "Cuba.Test");
const publisher = arg("publisher", "CN=CubaTest");
const publisherName = arg("publisher-name", "Cuba (test build)");

const cargo = fs.readFileSync(path.join(root, "studio", "Cargo.toml"), "utf8");
const semver = cargo.match(/^version\s*=\s*"(\d+)\.(\d+)\.(\d+)"/m);
const version = arg("version", `${semver[1]}.${semver[2]}.${semver[3]}.0`); // the Store wants the 4th number to be 0

function sdkTool(exe) {
  const base = "C:\\Program Files (x86)\\Windows Kits\\10\\bin";
  const vers = fs.existsSync(base) ? fs.readdirSync(base).filter(v => /^10\./.test(v)).sort().reverse() : [];
  for (const v of vers) { const p = path.join(base, v, "x64", exe); if (fs.existsSync(p)) return p; }
  throw new Error(exe + " not found: install the Windows SDK");
}
function ffmpegExe() {
  const pk = path.join(process.env.LOCALAPPDATA || "", "Microsoft", "WinGet", "Packages");
  if (fs.existsSync(pk)) for (const d of fs.readdirSync(pk).filter(d => d.startsWith("Gyan.FFmpeg")))
    for (const b of fs.readdirSync(path.join(pk, d))) { const p = path.join(pk, d, b, "bin", "ffmpeg.exe"); if (fs.existsSync(p)) return p; }
  return "ffmpeg";
}
const run = (exe, args) => execFileSync(exe, args, { stdio: ["ignore", "pipe", "pipe"] }).toString();

const out = path.join(root, "dist", "msix");
const layout = path.join(out, "layout");
fs.rmSync(layout, { recursive: true, force: true });
fs.mkdirSync(path.join(layout, "Assets"), { recursive: true });
fs.mkdirSync(path.join(layout, "examples"), { recursive: true });

// Program and documents
const exe = path.join(root, "studio", "target", "release", "cuba.exe");
if (!fs.existsSync(exe)) throw new Error("build Cuba first: cd studio && cargo build --release");
fs.copyFileSync(exe, path.join(layout, "cuba.exe"));
fs.copyFileSync(path.join(root, "studio", "AGENT_GUIDE.md"), path.join(layout, "AGENT_GUIDE.md"));
fs.copyFileSync(path.join(root, "LICENSE"), path.join(layout, "LICENSE.txt"));
fs.copyFileSync(path.join(root, "THIRD_PARTY_LICENSES.txt"), path.join(layout, "THIRD_PARTY_LICENSES.txt"));
for (const f of ["robot_arm.json", "f450_frame.json", "interceptor_drone.json", "bracket.json", "holes.json", "assembly.json", "sweep_loft.json"])
  fs.copyFileSync(path.join(root, "studio", "examples", f), path.join(layout, "examples", f));

// Icons, from the 512 px app icon: every size Windows asks for, so nothing is blurry
const ffmpeg = ffmpegExe(), icon = path.join(root, "studio", "assets", "icon-512.png");
function png(file, w, h, iconSize) {
  const s = iconSize || Math.min(w, h);
  run(ffmpeg, ["-y", "-v", "error", "-i", icon, "-vf",
    `scale=${s}:${s}:flags=lanczos,pad=${w}:${h}:(ow-iw)/2:(oh-ih)/2:color=0x00000000,format=rgba`,
    "-frames:v", "1", path.join(layout, "Assets", file)]);
}
for (const sc of [100, 125, 150, 200, 400]) {
  const k = sc / 100;
  png(`Square44x44Logo.scale-${sc}.png`, Math.round(44 * k), Math.round(44 * k));
  png(`Square150x150Logo.scale-${sc}.png`, Math.round(150 * k), Math.round(150 * k), Math.round(100 * k));
  png(`Wide310x150Logo.scale-${sc}.png`, Math.round(310 * k), Math.round(150 * k), Math.round(100 * k));
  png(`StoreLogo.scale-${sc}.png`, Math.round(50 * k), Math.round(50 * k));
}
for (const t of [16, 24, 32, 48, 256]) {
  png(`Square44x44Logo.targetsize-${t}.png`, t, t);
  png(`Square44x44Logo.targetsize-${t}_altform-unplated.png`, t, t);
  png(`Square44x44Logo.targetsize-${t}_altform-lightunplated.png`, t, t);
}

// Manifest
const manifest = fs.readFileSync(path.join(root, "studio", "packaging", "msix", "AppxManifest.xml"), "utf8")
  .replace("{{NAME}}", name).replace("{{PUBLISHER}}", publisher.replace(/&/g, "&amp;").replace(/"/g, "&quot;"))
  .replace("{{PUBLISHER_NAME}}", publisherName.replace(/&/g, "&amp;").replace(/</g, "&lt;")).replace("{{VERSION}}", version);
fs.writeFileSync(path.join(layout, "AppxManifest.xml"), manifest);

// Resource index (picks the right icon size), then the package
const makepri = sdkTool("makepri.exe"), makeappx = sdkTool("makeappx.exe");
const cfg = path.join(out, "priconfig.xml");
run(makepri, ["createconfig", "/cf", cfg, "/dq", "en-US", "/pv", "10.0.0", "/o"]);
fs.writeFileSync(cfg, fs.readFileSync(cfg, "utf8").replace(/<packaging>[\s\S]*?<\/packaging>/, ""));  // one resources.pri, no split packages
run(makepri, ["new", "/pr", layout, "/cf", cfg, "/mn", path.join(layout, "AppxManifest.xml"), "/of", path.join(layout, "resources.pri"), "/o"]);
fs.unlinkSync(cfg);
const msix = path.join(out, `Cuba_${version}_x64.msix`);
run(makeappx, ["pack", "/d", layout, "/p", msix, "/o"]);
console.log(`built ${path.relative(root, msix)} (${(fs.statSync(msix).size / 1e6).toFixed(1)} MB): ${name}, ${publisher}, ${version}`);
