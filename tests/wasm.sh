#!/bin/sh
# Caudle in WebAssembly, run under Node. Builds tests/wasm.cdl two ways and
# compares each with its expected output:
#   compiled:    the functions linked into the module
#   interpreted: the module carries the interpreter and is given definitions
#                at run time, then given changed ones while it is running
# Needs a clang that targets wasm32, the wasm32-unknown-unknown Rust target,
# and node. KEEP=1 records the outputs as the expected ones.
set -u
cd "$(dirname "$0")/.."
cargo build --release --quiet || exit 1
T="$PWD/target/release/caudle"
W=$(mktemp -d); fail=0
NAMES="shout checked_ratio factorial_text describe pairs boom say depth tally_new tally_add tally_show"
"$T" --db "$W/w.db" put tests/wasm.cdl > /dev/null || exit 1
"$T" --db "$W/w.db" build --wasm "$W/app" $NAMES > /dev/null || { echo "FAIL build --wasm"; exit 1; }
"$T" --db "$W/w.db" bundle -o "$W/app/bundle.txt" $NAMES > /dev/null || { echo "FAIL bundle"; exit 1; }
cp "$W/app/bundle.txt" "$W/b1.txt"
# Every write refreshes the bundle. A changed body:
printf 'fn factorial_text(n: int) -> text {\n  return "factorial of " + str(n) + " was replaced"\n}\n' | "$T" --db "$W/w.db" put | grep -q 'bundle .* updated' \
  && echo "ok   a write refreshes the bundle file" || { echo "FAIL bundle refresh"; fail=1; }
cp "$W/app/bundle.txt" "$W/b2.txt"
# And a changed signature, which a page built for the old one must refuse:
printf 'fn checked_ratio(a: int, b: int, c: int) -> result[float] {\n  return ok(1.0)\n}\n' | "$T" --db "$W/w.db" put > /dev/null
cp "$W/app/bundle.txt" "$W/b3.txt"

build() { (cd tests/wasm && CAUDLE_APP_DIR="$W/app" CARGO_TARGET_DIR="$W/target-$1" cargo build --release --quiet --target wasm32-unknown-unknown $2) || { echo "FAIL cargo ($1)"; exit 1; }; }
build compiled ""
build hot "--features hot"
node tests/wasm/run.mjs "$W/target-compiled/wasm32-unknown-unknown/release/caudle_wasm_test.wasm" > "$W/compiled.out" 2>&1
node tests/wasm/run.mjs "$W/target-hot/wasm32-unknown-unknown/release/caudle_wasm_test.wasm" "$W/b1.txt" "$W/b2.txt" "$W/b3.txt" > "$W/hot.out" 2>&1
[ "${KEEP:-}" = 1 ] && cp "$W/compiled.out" tests/wasm.out && cp "$W/hot.out" tests/wasm_hot.out
cmp -s "$W/compiled.out" tests/wasm.out && echo "ok   compiled Caudle gives the expected results in WebAssembly" || { echo "FAIL compiled"; diff "$W/compiled.out" tests/wasm.out | head; fail=1; }
cmp -s "$W/hot.out" tests/wasm_hot.out && echo "ok   interpreted Caudle does too, and takes new definitions while running" || { echo "FAIL interpreted"; diff "$W/hot.out" tests/wasm_hot.out | head; fail=1; }
# Both ways of running must agree on everything they both print.
sed -n '1,10p' "$W/compiled.out" > "$W/a"; sed -n '2,11p' "$W/hot.out" > "$W/b"
cmp -s "$W/a" "$W/b" && echo "ok   compiled and interpreted agree" || { echo "FAIL compiled and interpreted differ"; diff "$W/a" "$W/b" | head; fail=1; }

# A function that reaches Rust cannot go to the browser, and the tool says why.
printf 'rust fn host() -> int {\n    1\n}\nfn uses_host() -> int {\n  return host()\n}\n' | "$T" --db "$W/w.db" put > /dev/null 2>&1
"$T" --db "$W/w.db" build --wasm "$W/app2" uses_host 2>&1 | grep -q 'is Rust and is not part of a browser build' \
  && echo "ok   a function that needs Rust is refused for the browser" || { echo "FAIL rust closure check"; fail=1; }
printf 'struct P { x: int }\nfn takes(mut p: P) -> int {\n  p.x += 1\n  return p.x\n}\nfn each(f: fn(int) -> int) -> int {\n  return f(1)\n}\n' | "$T" --db "$W/w.db" put > /dev/null
"$T" --db "$W/w.db" build --wasm "$W/app2" takes 2>&1 | grep -q 'Take it plain and return the new value' \
  && "$T" --db "$W/w.db" build --wasm "$W/app2" each 2>&1 | grep -q 'cannot be called from the browser: a parameter is' \
  && echo "ok   a mut parameter and a function parameter are refused for a browser build, with what to write" || { echo "FAIL signature check"; fail=1; }
# The typing game's page: built, then played without a browser.
sh examples/typer-web/build.sh > /dev/null 2>&1 && [ "$(node examples/typer-web/check.mjs examples/typer-web/site/glyphfall.wasm)" = ok ] \
  && echo "ok   the typing game builds for a page and plays two rounds" || { echo "FAIL typing game page"; fail=1; }
rm -rf "$W"
[ $fail = 0 ] && echo "all passed" || { echo "FAILURES"; exit 1; }
