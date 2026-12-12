#!/bin/sh
# Parity between the ways of running a program:
#   the lint (tests/parity_lint.py): nothing is refused in one way, and every
#     feature is used by a program that tests/run.sh runs every way;
#   random programs (tests/fuzz): each prints the same interpreted, compiled,
#     half and half, and built; with PAGE=1, also built for a page and
#     called three times there (needs the wasm32-unknown-unknown Rust
#     target, a clang that targets wasm32, and node).
# Usage: [PAGE=1] tests/parity.sh [LAST_SEED]   (default 40)
set -u
cd "$(dirname "$0")/.."
cargo build --release --quiet || exit 1
T="$PWD/target/release/caudle"
fail=0
python3 tests/parity_lint.py "$T" || fail=1
python3 tests/fuzz/parity.py "$T" 1 "${1:-40}" --jobs 3 ${PAGE:+--wasm} || fail=1
[ $fail = 0 ] && echo "all passed" || { echo "FAILURES"; exit 1; }
