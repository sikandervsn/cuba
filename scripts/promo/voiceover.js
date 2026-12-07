// Voice-over for the promo clip.
//   node scripts/promo/voiceover.js timing              trims each line, writes promo/voice/timing.json
//   node scripts/promo/voiceover.js mix <in.mp4> <out.mp4>   adds the voice to a recording made with ?voice=1
// Each line of scripts/promo/voice.json is read from promo/voice/<id>.mp3 (for example from ElevenLabs)
// or, if there is none, promo/voice/<id>.raw.wav (the Windows voice draft).
const { execFileSync } = require("child_process");
const fs = require("fs");
const path = require("path");

const root = path.resolve(__dirname, "..", "..");
const vdir = path.join(root, "promo", "voice");
const lines = JSON.parse(fs.readFileSync(path.join(__dirname, "voice.json"), "utf8")).lines;

function tool(name) {
  if (process.env.FFMPEG_DIR) return path.join(process.env.FFMPEG_DIR, name + ".exe");
  const pk = path.join(process.env.LOCALAPPDATA || "", "Microsoft", "WinGet", "Packages");
  if (fs.existsSync(pk)) for (const d of fs.readdirSync(pk).filter(d => d.startsWith("Gyan.FFmpeg"))) {
    for (const b of fs.readdirSync(path.join(pk, d))) {
      const exe = path.join(pk, d, b, "bin", name + ".exe");
      if (fs.existsSync(exe)) return exe;
    }
  }
  return name;
}
const ffmpeg = tool("ffmpeg"), ffprobe = tool("ffprobe");
const run = (exe, args) => execFileSync(exe, args, { stdio: ["ignore", "pipe", "inherit"] }).toString();
const seconds = f => parseFloat(run(ffprobe, ["-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0", f]));

const LEAD = 300, GAP = 350, BUILD_MS = 1519, MIN_BUILD = BUILD_MS + 700;

function timing() {
  const t = {};
  for (const l of lines) {
    const mp3 = path.join(vdir, l.id + ".mp3"), raw = path.join(vdir, l.id + ".raw.wav");
    const src = fs.existsSync(mp3) ? mp3 : raw;
    if (!fs.existsSync(src)) throw new Error("missing voice line " + l.id + " (" + mp3 + ")");
    const out = path.join(vdir, l.id + ".wav");
    // Trim the silence at both ends, 48 kHz mono.
    run(ffmpeg, ["-y", "-v", "error", "-i", src, "-ac", "1", "-ar", "48000", "-af",
      "silenceremove=start_periods=1:start_threshold=-45dB,areverse,silenceremove=start_periods=1:start_threshold=-45dB,areverse", out]);
    t[l.id] = Math.round(seconds(out) * 1000);
  }
  // Lay the lines end to end; each caption shows while its line is spoken.
  const starts = {}, beats = [];
  let at = LEAD;
  starts.intro = at; at += t.intro + GAP;
  const build = Math.max(at, 1200);
  at = build;
  const mid = lines.filter(l => l.caption);
  mid.forEach((l, i) => {
    starts[l.id] = at;
    let len = t[l.id] + GAP;
    if (i === 0) len = Math.max(len, MIN_BUILD);
    beats.push([at - 100, at + len - 100, l.caption[0], l.caption[1], l.scene || null]);
    at += len;
  });
  const endcard = at - 100;
  starts.end = endcard + 400;
  const duration = starts.end + t.end + 1000;
  const timingFile = { build, endcard, duration, beats, starts, lengths: t };
  fs.writeFileSync(path.join(vdir, "timing.json"), JSON.stringify(timingFile, null, 2));
  console.log(`build ${build} ms, end card ${endcard} ms, clip ${(duration / 1000).toFixed(1)} s`);
}

function mix(input, output) {
  const tm = JSON.parse(fs.readFileSync(path.join(vdir, "timing.json"), "utf8"));
  const ids = lines.map(l => l.id);
  const args = ["-y", "-v", "error", "-i", input];
  ids.forEach(id => args.push("-i", path.join(vdir, id + ".wav")));
  const parts = ids.map((id, i) => `[${i + 1}]adelay=${tm.starts[id]}:all=1[a${i}]`);
  const filter = parts.join(";") + ";" + ids.map((_, i) => `[a${i}]`).join("") +
    `amix=inputs=${ids.length}:normalize=0,highpass=f=80,loudnorm=I=-16:TP=-1.5:LRA=11,apad[v]`;
  args.push("-filter_complex", filter, "-map", "0:v", "-map", "[v]", "-t", (tm.duration / 1000).toFixed(3),
    "-c:v", "libx264", "-profile:v", "high", "-pix_fmt", "yuv420p", "-preset", "slow", "-crf", "20", "-r", "60",
    "-c:a", "aac", "-b:a", "160k", "-ar", "48000", "-movflags", "+faststart", output);
  run(ffmpeg, args);
  console.log("wrote " + output);
}

const [cmd, a, b] = process.argv.slice(2);
if (cmd === "timing") timing();
else if (cmd === "mix") mix(a, b);
else console.log("usage: voiceover.js timing | mix <in.mp4> <out.mp4>");
