// Signs a release installer for Cuba's automatic updates: writes <file>.sig next to it (64-byte ed25519
// signature of the whole file). Cuba refuses an update whose signature does not check out.
//
//   node scripts/sign-update.js dist/fix121/Cuba-Setup-x64.exe
//
// The private key stays outside the repository (default %USERPROFILE%\.cuba-keys\update-ed25519.pem,
// or set CUBA_SIGNING_KEY). Keep a backup: without it no installed Cuba can be updated automatically.
const crypto = require("crypto");
const fs = require("fs");
const path = require("path");

const file = process.argv[2];
if (!file) { console.error("usage: node scripts/sign-update.js <installer.exe>"); process.exit(1); }
const keyPath = process.env.CUBA_SIGNING_KEY || path.join(process.env.USERPROFILE || process.env.HOME, ".cuba-keys", "update-ed25519.pem");
const key = crypto.createPrivateKey(fs.readFileSync(keyPath));
const data = fs.readFileSync(file);
const sig = crypto.sign(null, data, key);
fs.writeFileSync(file + ".sig", sig);
const pub = crypto.createPublicKey(key).export({ type: "spki", format: "der" }).subarray(-32).toString("hex");
if (!crypto.verify(null, data, crypto.createPublicKey(key), sig)) { console.error("signature does not verify"); process.exit(1); }
console.log(`signed ${file} (${data.length} bytes) -> ${file}.sig, public key ${pub}`);
