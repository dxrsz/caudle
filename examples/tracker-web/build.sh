#!/bin/sh
# Builds the front-end into dist/. usage: build.sh TRACKER_DB [--hot]
#
# Without --hot the shared Tern functions are compiled into the page. With it
# the page interprets them from dist/tern_bundle.txt, which `tern` rewrites
# after every change to the database, and an open page picks the change up
# without being rebuilt or reloaded.
set -eu
cd "$(dirname "$0")"
db=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
tern=${TERN:-../../target/release/tern}
names="check_title check_comment normalize_labels matches rank_labels form_body"
"$tern" --db "$db" build --wasm tern $names
if [ "${2:-}" = --hot ]; then
  trunk build --release --features hot
  "$tern" --db "$db" bundle -o dist/tern_bundle.txt $names
else
  "$tern" --db "$db" bundle --remove dist/tern_bundle.txt > /dev/null
  trunk build --release
fi
