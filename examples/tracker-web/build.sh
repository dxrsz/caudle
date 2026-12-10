#!/bin/sh
# Builds the front-end into dist/. usage: build.sh TRACKER_DB [--hot]
#
# Without --hot the shared Caudle functions are compiled into the page. With it
# the page interprets them from dist/caudle_bundle.txt, which `caudle` rewrites
# after every change to the database, and an open page picks the change up
# without being rebuilt or reloaded.
set -eu
cd "$(dirname "$0")"
db=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
caudle=${CAUDLE:-../../target/release/caudle}
names="check_title check_comment normalize_labels matches rank_labels form_body"
"$caudle" --db "$db" build --wasm caudle $names
if [ "${2:-}" = --hot ]; then
  trunk build --release --features hot
  "$caudle" --db "$db" bundle -o dist/caudle_bundle.txt $names
else
  "$caudle" --db "$db" bundle --remove dist/caudle_bundle.txt > /dev/null
  trunk build --release
fi
