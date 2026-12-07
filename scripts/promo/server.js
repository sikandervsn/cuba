// Serves the promo recorder and saves the videos it records into promo/.
// node scripts/promo/server.js, then open http://localhost:8140/?w=1080&h=1080&rec=1
const http = require("http");
const fs = require("fs");
const path = require("path");
const { spawn } = require("child_process");

const root = path.resolve(__dirname, "..", "..");
const out = path.join(root, "promo");
const files = {
  "/": [path.join(__dirname, "record.html"), "text/html; charset=utf-8"],
  "/robot_arm.bin": [path.join(root, "website", "assets", "robot_arm.bin"), "application/octet-stream"],
  "/cuba.svg": [path.join(root, "website", "assets", "cuba.svg"), "image/svg+xml"],
  "/timing.json": [path.join(root, "promo", "voice", "timing.json"), "application/json"],
  "/compare.json": [path.join(__dirname, "compare.json"), "application/json"],
};

// ffmpeg from PATH, FFMPEG_DIR, or the winget install
function findFfmpeg() {
  if (process.env.FFMPEG_DIR) return path.join(process.env.FFMPEG_DIR, "ffmpeg.exe");
  const pk = path.join(process.env.LOCALAPPDATA || "", "Microsoft", "WinGet", "Packages");
  if (fs.existsSync(pk)) for (const d of fs.readdirSync(pk).filter(d => d.startsWith("Gyan.FFmpeg")))
    for (const b of fs.readdirSync(path.join(pk, d))) {
      const exe = path.join(pk, d, b, "bin", "ffmpeg.exe");
      if (fs.existsSync(exe)) return exe;
    }
  return "ffmpeg";
}
const ffmpeg = findFfmpeg();
const encoders = {};

http.createServer((req, res) => {
  const url = new URL(req.url, "http://localhost");
  if (req.method === "POST" && url.pathname === "/save") {
    const name = path.basename(url.searchParams.get("name") || "clip.mp4").replace(/[^\w.-]/g, "_");
    fs.mkdirSync(out, { recursive: true });
    const chunks = [];
    req.on("data", c => chunks.push(c));
    req.on("end", () => {
      const buf = Buffer.concat(chunks);
      fs.writeFileSync(path.join(out, name), buf);
      console.log(`saved promo/${name} (${(buf.length / 1e6).toFixed(1)} MB)`);
      res.end("ok");
    });
    return;
  }
  // ?frames=1 renders: raw RGBA frames, in order, piped into one ffmpeg per size
  const size = (url.searchParams.get("size") || "").match(/^(\d+)x(\d+)$/);
  if (req.method === "POST" && url.pathname === "/raw" && size) {
    let enc = encoders[size[0]];
    if (!enc) {
      fs.mkdirSync(out, { recursive: true });
      const file = path.join(out, `cuba-robot-arm-${size[0]}-frames.mp4`);
      enc = encoders[size[0]] = spawn(ffmpeg, ["-y", "-v", "error", "-f", "rawvideo", "-pix_fmt", "rgba",
        "-s", size[0], "-framerate", "60", "-i", "-", "-c:v", "libx264", "-pix_fmt", "yuv420p",
        "-preset", "medium", "-crf", "14", file], { stdio: ["pipe", "inherit", "inherit"] });
      enc.file = file;
    }
    req.on("data", c => { if (!enc.stdin.write(c)) { req.pause(); enc.stdin.once("drain", () => req.resume()); } });
    req.on("end", () => res.end("ok"));
    return;
  }
  if (req.method === "POST" && url.pathname === "/rawend" && size && encoders[size[0]]) {
    const enc = encoders[size[0]];
    delete encoders[size[0]];
    enc.on("close", code => { console.log(`encoded ${path.relative(root, enc.file)} (ffmpeg exit ${code})`); res.end("ok"); });
    enc.stdin.end();
    return;
  }
  if (url.pathname.startsWith("/promo/")) {  // play back a saved clip
    const p = path.join(out, path.basename(url.pathname));
    if (!fs.existsSync(p)) { res.statusCode = 404; return res.end(); }
    res.setHeader("Content-Type", "video/mp4");
    return fs.createReadStream(p).pipe(res);
  }
  const f = files[url.pathname];
  if (!f) { res.statusCode = 404; return res.end(); }
  res.setHeader("Content-Type", f[1]);
  fs.createReadStream(f[0]).pipe(res);
}).listen(8140, () => console.log("promo recorder on http://localhost:8140"));
