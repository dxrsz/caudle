#!/bin/sh
# End-to-end test of examples/tracker.cdl: starts the server, talks to it with
# curl, restarts it to check the log replays, and does all of that with the
# program interpreted, compiled, and as a release executable.
# Needs cargo (and the network once, for tiny_http) and curl.
set -u
cd "$(dirname "$0")/.."
cargo build --release --quiet || exit 1
T="$PWD/target/release/caudle"
W=$(mktemp -d); D="$W/t.db"; fail=0
PORT=${TRACKER_PORT:-18087}
export TRACKER_ADDR="127.0.0.1:$PORT"
"$T" --db "$D" put examples/tracker.cdl > "$W/put" 2>&1 || { cat "$W/put"; echo "FAIL put"; exit 1; }
"$T" --db "$D" build -o "$W/tracker" > /dev/null || { echo "FAIL build"; exit 1; }

# req METHOD PATH [BODY] -> "status body"
req() {
  if [ $# -ge 3 ]; then curl -s -o "$W/body" -w '%{http_code}' -X "$1" --data "$3" "http://$TRACKER_ADDR$2" > "$W/code"
  else curl -s -o "$W/body" -w '%{http_code}' -X "$1" "http://$TRACKER_ADDR$2" > "$W/code"; fi
  printf '%s %s -> %s %s\n' "$1" "$2" "$(cat "$W/code")" "$(cat "$W/body")"
}

start() {
  "$@" > "$W/server.out" 2>&1 &
  i=0
  until curl -s -o /dev/null "http://$TRACKER_ADDR/stats" 2>/dev/null; do
    i=$((i + 1)); [ $i -gt 100 ] && { echo "server did not start"; cat "$W/server.out"; exit 1; }
    sleep 0.1
  done
}

session() {
  req POST /issues 'title=Crash+on+empty+input&body=Stack+trace%3A%0Aline+2&labels=bug,Parser'
  req POST /issues 'title=Add+%22dark%22+mode+%3Cui%3E&labels=feature, ui ,feature'
  req POST /issues 'title=Slow+startup&labels=bug'
  req POST /issues 'body=no+title'
  req POST /issues 'title=two%0Alines'
  req POST /issues/1/comments 'text=Reproduced+on+main'
  req POST /issues/1/comments 'text='
  req POST /issues/9/comments 'text=hello'
  req POST /issues/2/close
  req POST /issues/2/close
  req POST /issues/3/close
  req POST /issues/3/reopen
  req POST /issues/1/reopen
  req GET /issues
  req GET '/issues?status=closed'
  req GET '/issues?status=all&label=BUG'
  req GET '/issues?status=all&q=DARK'
  req GET '/issues?status=maybe'
  req GET /issues/2
  req GET /issues/77
  req GET /issues/abc
  req GET /issues/1/comments
  req DELETE /issues/1
  req GET /nothing
  req GET /stats
  curl -s "http://$TRACKER_ADDR/" | grep -o '<li class="[a-z]*"><b>#[0-9]</b> [^<]*' 
}

run_mode() {
  label=$1; shift
  rm -f "$W/log"; export TRACKER_LOG="$W/log"
  start "$@"
  session > "$W/$label.out" 2>&1
  req POST /shutdown >> "$W/$label.out"
  wait
  # A second run must rebuild the same state from the log alone.
  start "$@"
  { req GET '/issues?status=all'; req GET /stats; req POST /shutdown; } > "$W/$label.replay" 2>&1
  wait
  grep -q "loaded 3 issues" "$W/server.out" || { echo "FAIL [$label] replay did not load 3 issues"; cat "$W/server.out"; fail=1; }
}

run_mode interp "$T" --db "$D" run --interp --no-warm
"$T" --db "$D" warm > /dev/null
run_mode compiled "$T" --db "$D" run --no-warm
run_mode release "$W/tracker"

for label in interp compiled release; do
  cmp -s "$W/$label.out" tests/tracker.out || { echo "FAIL [$label] session"; diff "$W/$label.out" tests/tracker.out | head -8; fail=1; }
  cmp -s "$W/$label.replay" tests/tracker.replay || { echo "FAIL [$label] replay"; diff "$W/$label.replay" tests/tracker.replay | head -8; fail=1; }
  echo "ok   tracker [$label]: $(wc -l < "$W/$label.out" | tr -d ' ') responses and a restart"
done
[ "${KEEP:-}" = 1 ] && cp "$W/interp.out" tests/tracker.out && cp "$W/interp.replay" tests/tracker.replay
rm -rf "$W"
[ $fail = 0 ] && echo "all passed" || { echo "FAILURES"; exit 1; }
