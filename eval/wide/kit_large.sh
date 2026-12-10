#!/bin/sh
# usage: kit_large.sh GENERATED OUT  -> OUT/caudle-1, caudle-2 (Caudle), rust-1,
# rust-2 (Rust as asked), rust-3, rust-4 (Rust, mode passed explicitly).
D=$(cd "$(dirname "$0")" && pwd)
gen=$1; out=$2
for n in 1 2; do
  t="$out/caudle-$n"
  mkdir -p "$t"
  cp "$D/../../target/release/caudle" "$D/../../SPEC.md" "$gen/sample.in" "$gen/sample.out" "$t/"
  cp "$D/TASK_LARGE.md" "$t/TASK.md"
  "$t/caudle" --db "$t/work.db" put "$gen/before/system.cdl" > /dev/null
  "$t/caudle" --db "$t/work.db" warm > /dev/null
done
for n in 1 2 3 4; do
  r="$out/rust-$n"
  mkdir -p "$r"
  cp "$gen/sample.in" "$gen/sample.out" "$r/"
  cp "$D/TASK_LARGE.md" "$r/TASK.md"
  if [ $n -gt 2 ]; then
    printf '\n## One constraint\n\nThe rounding mode must reach each calculation as an explicit argument. Do\nnot hold it in global, static or thread-local state.\n' >> "$r/TASK.md"
  fi
  cp -R "$gen/before/rust/Cargo.toml" "$gen/before/rust/src" "$r/"
  (cd "$r" && cargo build --quiet 2> /dev/null)
done
