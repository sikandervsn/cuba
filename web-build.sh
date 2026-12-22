#!/usr/bin/env bash
# Builds the browser version into web/dist. Needs: rustup component add rust-src,
# rustup target add wasm32-unknown-unknown, cargo install wasm-bindgen-cli --version 0.2.130.
# Threads that share memory need the standard library built with atomics (build-std), which stable
# Rust only does with RUSTC_BOOTSTRAP. PROFILE=release for a shipping build.
set -e
cd "$(dirname "$0")"
P=${PROFILE:-webdev}
export RUSTC_BOOTSTRAP=1 CARGO_TARGET_DIR="$PWD/studio/target-web"
export RUSTFLAGS="-C target-feature=+atomics,+bulk-memory,+mutable-globals,+simd128 -C link-arg=--shared-memory -C link-arg=--import-memory -C link-arg=--max-memory=2147483648 -C link-arg=-zstack-size=8388608 -C link-arg=--export=__wasm_init_tls -C link-arg=--export=__tls_size -C link-arg=--export=__tls_align -C link-arg=--export=__tls_base"
(cd studio && cargo build --profile "$P" --bin cuba --target wasm32-unknown-unknown -Z build-std=std,panic_abort)
# Each build goes in a folder named after its contents, which a browser may keep for good; only
# index.html, never kept, says which one is current.
rm -rf web/dist/v web/dist/new && mkdir -p web/dist/new
wasm-bindgen --target web --no-typescript --out-dir web/dist/new "studio/target-web/wasm32-unknown-unknown/$P/cuba.wasm"
cp web/app.js web/worker.js web/dist/new/
cp web/_headers web/404.html web/dist/
node -e 'const fs=require("fs"),z=require("zlib"),d="web/dist/new/",p=d+"cuba_bg.wasm",b=fs.readFileSync(p),g=z.gzipSync(b,{level:process.argv[1]==="release"?9:1});fs.writeFileSync(p+".gz",g);fs.unlinkSync(p);fs.writeFileSync(d+"size.json",JSON.stringify({gz:g.length,raw:b.length}));console.log((b.length/1e6).toFixed(1)+" MB, "+(g.length/1e6).toFixed(1)+" MB to download");const h=require("crypto").createHash("sha256");for(const f of fs.readdirSync(d).sort())h.update(f).update(fs.readFileSync(d+f));const v="v/"+h.digest("hex").slice(0,12);fs.mkdirSync("web/dist/v");fs.renameSync(d,"web/dist/"+v);fs.writeFileSync("web/dist/index.html",fs.readFileSync("web/index.html","utf8").replace("VERSION",v));console.log(v)' "$P"
