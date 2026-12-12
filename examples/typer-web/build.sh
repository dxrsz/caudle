#!/bin/sh
# Builds the page into examples/typer-web/site: index.html and glyphfall.wasm.
# Needs the wasm32-unknown-unknown Rust target and a clang that targets wasm32.
# Usage: examples/typer-web/build.sh   (then serve `site` with any web server)
set -eu
cd "$(dirname "$0")/../.."
cargo build --release --quiet
T="$PWD/target/release/caudle"
W=$(mktemp -d)
"$T" --db "$W/typer.db" put examples/typer.cdl > /dev/null
"$T" --db "$W/typer.db" build --wasm "$W/app" web_new web_frame > /dev/null
(cd examples/typer-web && CAUDLE_APP_DIR="$W/app" CARGO_TARGET_DIR="$W/target" cargo build --release --quiet --target wasm32-unknown-unknown)
mkdir -p examples/typer-web/site
cp examples/typer-web/index.html examples/typer-web/site/
cp "$W/target/wasm32-unknown-unknown/release/glyphfall.wasm" examples/typer-web/site/
rm -rf "$W"
ls -l examples/typer-web/site
