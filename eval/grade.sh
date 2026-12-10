#!/bin/sh
# usage: grade.sh TASK DB   -> runs the hidden tests against the database in
# three ways (interpreted, compiled, release build) and prints a score line.
D=$(cd "$(dirname "$0")" && pwd)
T="$D/../target/release/caudle"
task=$1; db=$2
W=$(mktemp -d)
"$T" --db "$db" check > "$W/check" 2>&1 || { echo "$task: database does not check: $(head -1 "$W/check")"; exit 1; }
"$T" --db "$db" warm > /dev/null 2>&1
"$T" --db "$db" build -o "$W/prog" > /dev/null 2>&1
pass=0; total=0; notes=""
for in in "$D/tasks/$task/tests"/*.in; do
  name=$(basename "$in" .in); total=$((total + 1)); ok=1
  for mode in interp native release; do
    case $mode in
      interp)  "$T" --db "$db" run --interp --no-warm < "$in" > "$W/out" 2> "$W/err" ;;
      native)  "$T" --db "$db" run --no-warm < "$in" > "$W/out" 2> "$W/err" ;;
      release) "$W/prog" < "$in" > "$W/out" 2> "$W/err" ;;
    esac
    code=$?
    if [ $code -ne 0 ] || ! cmp -s "$W/out" "$D/tasks/$task/tests/$name.out"; then
      ok=0; bad=$(diff "$W/out" "$D/tasks/$task/tests/$name.out" | grep -c '^[<>]')
      notes="$notes\n  FAIL $name [$mode] exit $code, $bad differing lines. $(head -1 "$W/err")"
    fi
  done
  pass=$((pass + ok))
done
echo "$task: $pass/$total$notes"
rm -rf "$W"
