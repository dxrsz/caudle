#!/bin/sh
# Tern in WebAssembly: builds tests/wasm.tn for wasm32, links it into a small
# Rust crate, runs it under Node, and compares with the expected output.
# Needs a clang that targets wasm32, the wasm32-unknown-unknown Rust target,
# and node.
set -u
cd "$(dirname "$0")/.."
cargo build --release --quiet || exit 1
T="$PWD/target/release/tern"
W=$(mktemp -d)
"$T" --db "$W/w.db" put tests/wasm.tn > /dev/null || exit 1
"$T" --db "$W/w.db" build --wasm "$W/app" shout checked_ratio factorial_text describe pairs boom say > /dev/null || { echo "FAIL build --wasm"; exit 1; }
(cd tests/wasm && TERN_APP_DIR="$W/app" CARGO_TARGET_DIR="$W/target" cargo build --release --quiet --target wasm32-unknown-unknown) || { echo "FAIL cargo"; exit 1; }
node tests/wasm/run.mjs "$W/target/wasm32-unknown-unknown/release/tern_wasm_test.wasm" > "$W/out" 2>&1
fail=0
cmp -s "$W/out" tests/wasm.out && echo "ok   Tern functions give the expected results in WebAssembly" || { echo "FAIL wasm output"; diff "$W/out" tests/wasm.out | head; fail=1; }
# A function that reaches Rust cannot go to the browser, and the tool says why.
printf 'rust fn host() -> int {\n    1\n}\nfn uses_host() -> int {\n  return host()\n}\n' | "$T" --db "$W/w.db" put > /dev/null 2>&1
"$T" --db "$W/w.db" build --wasm "$W/app2" uses_host 2>&1 | grep -q 'is Rust and is not part of a browser build' \
  && echo "ok   a function that needs Rust is refused for the browser" || { echo "FAIL rust closure check"; fail=1; }
"$T" --db "$W/w.db" build --wasm "$W/app2" boom shout > /dev/null && printf 'struct P { x: int }\nfn takes(p: P) -> int {\n  return p.x\n}\n' | "$T" --db "$W/w.db" put > /dev/null
"$T" --db "$W/w.db" build --wasm "$W/app2" takes 2>&1 | grep -q 'cannot be called from the browser' \
  && echo "ok   only data may cross into a browser build" || { echo "FAIL signature check"; fail=1; }
rm -rf "$W"
[ $fail = 0 ] && echo "all passed" || { echo "FAILURES"; exit 1; }
