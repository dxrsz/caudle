#!/bin/sh
# Builds the tracker's browser front-end (examples/tracker-web): the shared
# Caudle functions to WebAssembly, then the Leptos app with trunk, and checks
# that the server hands the result out. Needs trunk, the wasm32 Rust target,
# a clang that targets wasm32, and the network the first time.
set -u
cd "$(dirname "$0")/.."
cargo build --release --quiet || exit 1
T="$PWD/target/release/caudle"
W=$(mktemp -d); fail=0
"$T" --db "$W/t.db" put examples/tracker.cdl > /dev/null 2>&1 || { echo "FAIL put"; exit 1; }
CAUDLE="$T" examples/tracker-web/build.sh "$W/t.db" > "$W/build" 2>&1 || { echo "FAIL front-end build"; tail -20 "$W/build"; exit 1; }
ls examples/tracker-web/dist/*.wasm > /dev/null 2>&1 && echo "ok   the Leptos front-end builds with the Caudle functions linked in" || { echo "FAIL no wasm in dist"; fail=1; }
export TRACKER_ADDR="127.0.0.1:${TRACKER_PORT:-18088}" TRACKER_LOG="$W/log" TRACKER_WEB="$PWD/examples/tracker-web/dist"
"$T" --db "$W/t.db" run --no-warm > /dev/null 2>&1 &
i=0; until curl -s -o /dev/null "http://$TRACKER_ADDR/stats"; do i=$((i + 1)); [ $i -gt 100 ] && { echo "FAIL server did not start"; exit 1; }; sleep 0.1; done
wasm=$(basename "$(ls examples/tracker-web/dist/*.wasm)")
a=$(curl -s -o /dev/null -w '%{http_code} %{content_type}' "http://$TRACKER_ADDR/app/")
b=$(curl -s -o /dev/null -w '%{http_code} %{content_type}' "http://$TRACKER_ADDR/app/$wasm")
c=$(curl -s -o /dev/null -w '%{http_code}' "http://$TRACKER_ADDR/app/../Cargo.toml")
curl -s -o /dev/null -X POST "http://$TRACKER_ADDR/shutdown"; wait
[ "$a" = "200 text/html; charset=utf-8" ] && [ "$b" = "200 application/wasm" ] && [ "$c" = 404 ] \
  && echo "ok   the server hands out the front-end and nothing outside it" || { echo "FAIL serving: $a / $b / $c"; fail=1; }
# The hot-reload flavour: the page fetches its definitions, and a write to the
# database rewrites what it fetches.
CAUDLE="$T" examples/tracker-web/build.sh "$W/t.db" --hot > "$W/build" 2>&1 || { echo "FAIL hot build"; tail -20 "$W/build"; fail=1; }
before=$(cksum < examples/tracker-web/dist/caudle_bundle.txt)
printf 'fn check_comment(raw: text) -> result[text] {\n  return ok(trim(raw))\n}\n' | "$T" --db "$W/t.db" put > /dev/null
[ "$before" != "$(cksum < examples/tracker-web/dist/caudle_bundle.txt)" ] && grep -q 'return @ok(@trim(raw))' examples/tracker-web/dist/caudle_bundle.txt \
  && echo "ok   the hot-reload front-end builds, and a put rewrites its definitions" || { echo "FAIL hot bundle"; fail=1; }
"$T" --db "$W/t.db" bundle --remove examples/tracker-web/dist/caudle_bundle.txt > /dev/null

rm -rf "$W"
[ $fail = 0 ] && echo "all passed" || { echo "FAILURES"; exit 1; }
