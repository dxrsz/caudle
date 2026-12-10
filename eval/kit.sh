#!/bin/sh
# usage: kit.sh DIR TASK...  -> makes DIR/TASK/ for each task: caudle, SPEC.md,
# TASK.md, and for `amend` a work.db holding the program to change.
D=$(cd "$(dirname "$0")" && pwd)
out=$1; shift
for task in "$@"; do
  mkdir -p "$out/$task"
  cp "$D/../target/release/caudle" "$D/../SPEC.md" "$D/tasks/$task/TASK.md" "$out/$task/"
  if [ "$task" = amend ]; then
    "$out/$task/caudle" --db "$out/$task/work.db" put "$D/../tests/orderbook.cdl" > /dev/null
    rm -f "$out/$task/work.db/log"
  fi
done
