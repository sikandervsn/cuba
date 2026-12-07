// Serves the promo recorder and saves the videos it records into promo/.
// node scripts/promo/server.js, then open http://localhost:8140/?w=1080&h=1080&rec=1
const http = require("http");
const fs = require("fs");
const path = require("path");

const root = path.resolve(__dirname, "..", "..");
const out = path.join(root, "promo");
const files = {
  "/": [path.join(__dirname, "record.html"), "text/html; charset=utf-8"],
  "/robot_arm.bin": [path.join(root, "website", "assets", "robot_arm.bin"), "application/octet-stream"],
  "/cuba.svg": [path.join(root, "website", "assets", "cuba.svg"), "image/svg+xml"],
  "/timing.json": [path.join(root, "promo", "voice", "timing.json"), "application/json"],
};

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
