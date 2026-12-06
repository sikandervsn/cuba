#!/bin/sh
# Fetch the CAD engine (SolidCraft, lite branch of the fork) and build the headless lite CLI.
# Long build (~670 -> 544 crates): run it in a persistent terminal (tmux/screen), not inside an
# agent tool call that may be stopped. Result: cad/solidcraft/target/lite/solidcraft-cli
set -e
cd "$(dirname "$0")/../cad"
[ -d solidcraft ] || git clone --depth 1 -b lite https://github.com/sikandervsn/solidcraft.git solidcraft
cd solidcraft
cargo build --profile lite -p solidcraft-cli --no-default-features --bin solidcraft-cli
ls -la target/lite/solidcraft-cli
