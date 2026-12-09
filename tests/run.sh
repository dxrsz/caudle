#!/bin/sh
# Differential tests: every program must print the same thing when fully
# interpreted, fully compiled, half and half (both ways round), and as an
# optimised executable. Usage: tests/run.sh   (from the repository root)
set -u
cd "$(dirname "$0")/.."
cargo build --release --quiet || exit 1
T="$PWD/target/release/tern"
W=$(mktemp -d)
fail=0

# modes NAME STDIN_FILE -> writes $W/NAME.MODE.out (stdout, stderr, exit code)
modes() {
  name=$1; in=$2
  db="$W/$name.db"
  for mode in interp native mix0 mix1 release; do
    case $mode in
      interp)  "$T" --db "$db" run --interp --no-warm < "$in" > "$W/$name.$mode.out" 2>&1 ;;
      native)  "$T" --db "$db" run --no-warm < "$in" > "$W/$name.$mode.out" 2>&1 ;;
      mix0)    "$T" --db "$db" run --mix 0 < "$in" > "$W/$name.$mode.out" 2>&1 ;;
      mix1)    "$T" --db "$db" run --mix 1 < "$in" > "$W/$name.$mode.out" 2>&1 ;;
      release) "$db/prog" < "$in" > "$W/$name.$mode.out" 2>&1 ;;
    esac
    echo "exit $?" >> "$W/$name.$mode.out"
  done
}

# check NAME STDIN_FILE EXPECTED_FILE LABEL
check() {
  modes "$1" "$2"
  for mode in interp native mix0 mix1 release; do
    if ! cmp -s "$W/$1.$mode.out" "$3"; then
      echo "FAIL $4 [$mode]"; diff "$W/$1.$mode.out" "$3" | head -5; fail=1
    fi
  done
  echo "ok   $4"
}

load() {
  "$T" --db "$W/$1.db" put "tests/$1.tn" > /dev/null || { echo "FAIL put $1"; exit 1; }
  "$T" --db "$W/$1.db" warm > /dev/null || exit 1
  "$T" --db "$W/$1.db" build -o "$W/$1.db/prog" > /dev/null || exit 1
}

load semantics
{ cat tests/semantics.out; echo "exit 0"; } > "$W/want"
check semantics /dev/null "$W/want" "semantics"

load faults
n=1
for msg in "list index 3 is out of range (length 3)" "division by zero" "pop from an empty list" \
           "custom 4" "substr range 2..9 is out of range (length 3)" "parse_int: not a number" \
           "list index -1 is out of range (length 1)"; do
  echo $n > "$W/in"
  printf 'before\nfault: %s\nexit 2\n' "$msg" > "$W/want"
  check faults "$W/in" "$W/want" "fault $n: $msg"
  n=$((n + 1))
done

load orderbook
for in in tests/orderbook/*.in; do
  { cat "${in%.in}.out"; echo "exit 0"; } > "$W/want"
  check orderbook "$in" "$W/want" "orderbook $(basename "$in" .in)"
done

# The stored form must be accepted back unchanged, and the write rules must hold.
"$T" --db "$W/semantics.db" show --all > "$W/all.tn"
"$T" --db "$W/round.db" put "$W/all.tn" > /dev/null
"$T" --db "$W/round.db" show --all | cmp -s - "$W/all.tn" && echo "ok   stored form round-trips" || { echo "FAIL round-trip"; fail=1; }
"$T" --db "$W/round.db" run --interp --no-warm | cmp -s - tests/semantics.out && echo "ok   round-tripped program runs the same" || { echo "FAIL round-trip run"; fail=1; }
before=$(cat "$W"/round.db/defs/* | cksum)
printf 'fn three(a: int, b: int) -> int {\n  return a + b\n}\n' | "$T" --db "$W/round.db" put > /dev/null 2>&1 && { echo "FAIL breaking write was accepted"; fail=1; }
"$T" --db "$W/round.db" rm note > /dev/null 2>&1 && { echo "FAIL rm of a used definition was accepted"; fail=1; }
[ "$before" = "$(cat "$W"/round.db/defs/* | cksum)" ] && echo "ok   rejected writes change nothing" || { echo "FAIL rejected write changed the database"; fail=1; }
"$T" --db "$W/semantics.db" mv note record > /dev/null
"$T" --db "$W/semantics.db" status | grep -q "15 functions, 15 with current" && echo "ok   rename recompiles nothing" || { echo "FAIL rename invalidated compiled code"; fail=1; }
"$T" --db "$W/semantics.db" run --no-warm | cmp -s - tests/semantics.out || { echo "FAIL run after rename"; fail=1; }

# Crash safety. A write killed before its journal is in place changes nothing;
# one killed after that point is finished by the next command, whatever it is.
D="$W/crash.db"
"$T" --db "$D" put tests/semantics.tn > /dev/null
before=$(cat "$D"/defs/* "$D/index" | cksum)
"$T" --db "$D" show --all | sed 's/a \* 100 + b \* 10 + c/a * 1000 + b * 10 + c/; s/push(log, v)/push(log, v + 0)/' > "$W/edit.tn"
TERN_CRASH=before_journal "$T" --db "$D" put "$W/edit.tn" > /dev/null 2>&1
[ "$before" = "$(cat "$D"/defs/* "$D/index" | cksum)" ] && "$T" --db "$D" check > /dev/null \
  && echo "ok   crash before the journal changes nothing" || { echo "FAIL crash before journal"; fail=1; }
"$T" --db "$W/whole.db" put tests/semantics.tn > /dev/null
"$T" --db "$W/whole.db" put "$W/edit.tn" > /dev/null
want=$(cat "$W"/whole.db/defs/* "$W/whole.db/index" | cksum)
for point in after_journal mid_apply; do
  rm -rf "$D"; "$T" --db "$D" put tests/semantics.tn > /dev/null
  TERN_CRASH=$point "$T" --db "$D" put "$W/edit.tn" > /dev/null 2>&1
  [ -f "$D/journal" ] || { echo "FAIL no journal left after crash at $point"; fail=1; }
  "$T" --db "$D" ls > /dev/null
  [ ! -f "$D/journal" ] && [ "$want" = "$(cat "$D"/defs/* "$D/index" | cksum)" ] && "$T" --db "$D" check > /dev/null \
    && echo "ok   crash at $point is finished by the next command" || { echo "FAIL recovery after $point"; fail=1; }
done
# The index is derived: deleting it loses nothing.
rm "$D/index"; "$T" --db "$D" ls > /dev/null
[ "$want" = "$(cat "$D"/defs/* "$D/index" | cksum)" ] && echo "ok   index is rebuilt from defs/" || { echo "FAIL index rebuild"; fail=1; }
# Twenty writers at once: every write lands and the database still checks.
D="$W/race.db"; "$T" --db "$D" put tests/semantics.tn > /dev/null
for i in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20; do
  printf 'fn extra%s(n: int) -> int {\n  return three(n, %s, n)\n}\n' $i $i | "$T" --db "$D" put > /dev/null &
done
wait
[ "$("$T" --db "$D" ls extra | wc -l | tr -d ' ')" = 20 ] && "$T" --db "$D" check > /dev/null \
  && echo "ok   concurrent writers all land" || { echo "FAIL concurrent writers"; fail=1; }

rm -rf "$W"
[ $fail = 0 ] && echo "all passed" || { echo "FAILURES"; exit 1; }
