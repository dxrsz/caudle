#!/bin/sh
# usage: kit.sh GENERATED OUT  -> OUT/caudle-1, OUT/caudle-2, OUT/rust-1, OUT/rust-2,
# each what one model is given. GENERATED is a directory written by gen.py
# with sample.out added (see README.md).
D=$(cd "$(dirname "$0")" && pwd)
gen=$1; out=$2
for n in 1 2; do
  t="$out/caudle-$n"; r="$out/rust-$n"
  mkdir -p "$t" "$r"
  cp "$D/../../target/release/caudle" "$D/../../SPEC.md" "$D/TASK.md" "$gen/sample.in" "$gen/sample.out" "$t/"
  "$t/caudle" --db "$t/work.db" put "$gen/before/system.cdl" > /dev/null
  "$t/caudle" --db "$t/work.db" warm > /dev/null
  cp "$D/TASK.md" "$gen/sample.in" "$gen/sample.out" "$r/"
  cp -R "$gen/before/rust/Cargo.toml" "$gen/before/rust/src" "$r/"
  (cd "$r" && cargo build --quiet 2> /dev/null)
done
