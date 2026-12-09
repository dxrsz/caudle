#!/bin/sh
# Builds the tracker's browser front-end (examples/tracker-web): the shared
# Tern functions to WebAssembly, then the Leptos app with trunk, and checks
# that the server hands the result out. Needs trunk, the wasm32 Rust target,
# a clang that targets wasm32, and the network the first time.
set -u
cd "$(dirname "$0")/.."
cargo build --release --quiet || exit 1
T="$PWD/target/release/tern"
W=$(mktemp -d); fail=0
"$T" --db "$W/t.db" put examples/tracker.tn > /dev/null 2>&1 || { echo "FAIL put"; exit 1; }
TERN="$T" examples/tracker-web/build.sh "$W/t.db" > "$W/build" 2>&1 || { echo "FAIL front-end build"; tail -20 "$W/build"; exit 1; }
ls examples/tracker-web/dist/*.wasm > /dev/null 2>&1 && echo "ok   the Leptos front-end builds with the Tern functions linked in" || { echo "FAIL no wasm in dist"; fail=1; }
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
rm -rf "$W"
[ $fail = 0 ] && echo "all passed" || { echo "FAILURES"; exit 1; }
