#!/bin/sh
# Builds the front-end: the shared Tern functions to WebAssembly, then the
# Leptos app with trunk. usage: build.sh TRACKER_DB
set -eu
cd "$(dirname "$0")"
db=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
tern=${TERN:-../../target/release/tern}
"$tern" --db "$db" build --wasm tern check_title check_comment normalize_labels matches rank_labels form_body
trunk build --release
