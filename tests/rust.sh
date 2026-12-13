#!/bin/sh
# Rust interop tests. Separate from run.sh because they need cargo and, the
# first time, the network (to fetch the `regex` crate).
set -u
cd "$(dirname "$0")/.."
cargo build --release --quiet || exit 1
T="$PWD/target/release/caudle"
W=$(mktemp -d); D="$W/r.db"; fail=0
"$T" --db "$D" put examples/rust.cdl > "$W/put" 2>&1 || { cat "$W/put"; echo "FAIL put"; exit 1; }
"$T" --db "$D" warm > /dev/null && "$T" --db "$D" build -o "$W/prog" > /dev/null || { echo "FAIL build"; exit 1; }

printf 'true\n1,22,333\na# b#\n42\n39\n' > "$W/head"
n=0
for msg in "" "checked_div: bad divisor" "Rust panic: n is 3" "regex parse error:"; do
  i=0; : > "$W/in"; while [ $i -lt $n ]; do echo x >> "$W/in"; i=$((i + 1)); done
  if [ -z "$msg" ]; then { cat "$W/head"; echo done; echo "exit 0"; } > "$W/want"
  else { cat "$W/head"; echo "fault: $msg"; echo "exit 2"; } > "$W/want"; fi
  for mode in interp native mix0 mix1 release; do
    case $mode in
      interp)  "$T" --db "$D" run --interp --no-warm < "$W/in" > "$W/out" 2>&1 ;;
      native)  "$T" --db "$D" run --no-warm < "$W/in" > "$W/out" 2>&1 ;;
      mix0)    "$T" --db "$D" run --mix 0 < "$W/in" > "$W/out" 2>&1 ;;
      mix1)    "$T" --db "$D" run --mix 1 < "$W/in" > "$W/out" 2>&1 ;;
      release) "$W/prog" < "$W/in" > "$W/out" 2>&1 ;;
    esac
    echo "exit $?" >> "$W/out"
    # Compare up to and including the fault line; a regex error has more lines after it.
    grep -v '^  at ' "$W/out" | awk -v n="$(( $(wc -l < "$W/want") - 1 ))" 'NR <= n' > "$W/got"; tail -1 "$W/out" >> "$W/got"
    cmp -s "$W/got" "$W/want" || { echo "FAIL case $n [$mode]"; diff "$W/got" "$W/want" | head -5; fail=1; }
  done
  echo "ok   rust case $n ${msg:+(fault: $msg)}"
  n=$((n + 1))
done

# Rust that does not compile is refused at write time, pointing at the definition.
printf 'rust fn bad(s: text) -> int {\n    let n = s.len();\n    n + "x"\n}\n' | "$T" --db "$D" put > "$W/err" 2>&1
grep -q 'error in rust fn `bad`' "$W/err" && grep -q 'rust fn `bad`, line 3' "$W/err" && grep -q 'nothing was changed' "$W/err" \
  && echo "ok   a Rust type error is refused and located" || { echo "FAIL rust error"; cat "$W/err"; fail=1; }
printf 'rust fn bad(s: text) -> int {\n    s.to_string()\n}\n' | "$T" --db "$D" put 2>&1 | grep -q 'must convert to int' \
  && echo "ok   a wrong Rust return type is refused" || { echo "FAIL rust return"; fail=1; }
# Removing a crate that Rust code still uses is refused.
"$T" --db "$D" rm regex > "$W/err" 2>&1 && { echo "FAIL removing a used crate was accepted"; fail=1; }
"$T" --db "$D" ls regex | grep -q 'crate regex' && echo "ok   a crate in use cannot be removed" || { echo "FAIL crate removed"; fail=1; }
# A Rust type cannot be built or taken apart from Caudle.
printf 'fn sneaky() -> Regex {\n  return Regex { }\n}\n' | "$T" --db "$D" put 2>&1 | grep -q 'is a Rust type' \
  && echo "ok   a Rust type cannot be constructed in Caudle" || { echo "FAIL opaque"; fail=1; }
# Floats and tuples cross in both directions.
printf 'rust fn hypot(p: (float, float)) -> float {\n    p.0.hypot(p.1)\n}\nrust fn split_at(s: text, at: int) -> (text, text, int) {\n    let (a, b) = s.split_at(at as usize);\n    (a, b, s.len())\n}\nfn main() {\n  let (a, b, n) = split_at("hello", 2)\n  print(a + "|" + b + "|" + str(n) + "|" + str(hypot((3.0, 4.0))))\n}\n' > "$W/ft.cdl"
"$T" --db "$W/ft.db" put "$W/ft.cdl" > /dev/null 2>&1; "$T" --db "$W/ft.db" build -o "$W/ftprog" > /dev/null 2>&1
[ "$("$T" --db "$W/ft.db" run --interp --no-warm)" = "he|llo|5|5.0" ] && [ "$("$W/ftprog")" = "he|llo|5|5.0" ] \
  && echo "ok   floats and tuples cross to Rust and back" || { echo "FAIL rust floats/tuples"; "$T" --db "$W/ft.db" put "$W/ft.cdl" 2>&1 | head -20; fail=1; }

# The Breakout example (minifb): with no window, the game plays itself to the
# same result however it is run, including linked into a release executable.
# The typing game: its rules are tested without a window.
"$T" --db "$W/ty.db" put examples/typer.cdl 2>&1 | grep -q '1[0-9] rerun in .*: 1[0-9] pass$' && echo "ok   the typing game is accepted and its tests pass" || { echo "FAIL typing game"; fail=1; }
"$T" --db "$W/bo.db" put examples/breakout.cdl > /dev/null 2>&1 || { echo "FAIL breakout put"; fail=1; }
"$T" --db "$W/bo.db" warm > /dev/null; "$T" --db "$W/bo.db" build -o "$W/bo" > /dev/null 2>&1
want="frames 7633 score 600 lives 3 bricks 0 phase won"
a=$(CAUDLE_HEADLESS=1 "$T" --db "$W/bo.db" run --interp --no-warm | head -1)
b=$(CAUDLE_HEADLESS=1 "$T" --db "$W/bo.db" run --no-warm | head -1)
c=$(CAUDLE_HEADLESS=1 "$W/bo" | head -1)
[ "$a" = "$want" ] && [ "$b" = "$want" ] && [ "$c" = "$want" ] && echo "ok   breakout plays itself to a win in every mode" || { echo "FAIL breakout: $a / $b / $c"; fail=1; }

# Rust calling back into Caudle: every way of running, and the two refusals.
"$T" --db "$W/cb.db" put tests/callbacks.cdl > /dev/null 2>&1 || { echo "FAIL callbacks put"; fail=1; }
"$T" --db "$W/cb.db" warm > /dev/null; "$T" --db "$W/cb.db" build -o "$W/cb" > /dev/null 2>&1
want="30 6 A0.0 B0.5 STOP1.0 3 18 1000 30 3021 done "
for mode in "run --interp --no-warm" "run --no-warm" "run --mix 0" "run --mix 1"; do
  [ "$("$T" --db "$W/cb.db" $mode < /dev/null | tr '\n' ' ')" = "$want" ] || { echo "FAIL callbacks [$mode]"; fail=1; }
done
[ "$("$W/cb" < /dev/null | tr '\n' ' ')" = "$want" ] && echo "ok   Rust calls back into Caudle in every mode" || { echo "FAIL callbacks [release]"; fail=1; }
echo x | "$T" --db "$W/cb.db" run --no-warm 2>&1 | grep -q 'already had it' && echo x | "$W/cb" 2>&1 | grep -q 'already had it' \
  && echo "ok   a callback cannot reuse the Rust value its caller was lent" || { echo "FAIL held check"; fail=1; }
printf 'x\ny\n' | "$T" --db "$W/cb.db" run --no-warm 2>&1 | grep -q 'another thread' && printf 'x\ny\n' | "$W/cb" 2>&1 | grep -q 'another thread' \
  && echo "ok   a callback from another thread is refused" || { echo "FAIL thread check"; fail=1; }

# Editing a Caudle function does not rebuild the Rust.
before=$(ls "$D/cache" | grep -c '^rust-')
printf 'fn numbers(re: Regex, line: text) -> int {\n  return len(find_all(re, line))\n}\n' | "$T" --db "$D" put > /dev/null
[ "$before" = "$(ls "$D/cache" | grep -c '^rust-')" ] && [ "$("$T" --db "$D" run --no-warm < /dev/null | sed -n 4p)" = 3 ] \
  && echo "ok   editing Caudle code leaves the Rust library alone" || { echo "FAIL rust rebuilt"; fail=1; }

# A Rust body that never returns (exit, panic) builds.
printf 'rust fn quit(code: int) {\n    std::process::exit(code as i32)\n}\nfn main() {\n  print("before")\n  quit(3)\n}\n' | "$T" --db "$W/never.db" put > "$W/o" 2>&1; "$T" --db "$W/never.db" run --no-warm > "$W/o2" 2>&1
[ $? = 3 ] && grep -q before "$W/o2" && echo "ok   a rust fn that never returns builds and runs" || { echo "FAIL diverging rust fn"; head -5 "$W/o"; fail=1; }

# Structs, enums, options, maps and results cross by value; a Rust `Result`
# is a result; serde turns one shape into another; `==` and `print` on a
# `rust type` use the program's own functions. Every way, with no block left.
V="$W/v.db"
"$T" --db "$V" put tests/rust_values.cdl > "$W/put" 2>&1 && "$T" --db "$V" warm > /dev/null && CAUDLE_RC_CHECK=1 "$T" --db "$V" build -o "$W/vprog" > /dev/null || { tail -5 "$W/put"; echo "FAIL rust values: put or build"; fail=1; }
for mode in interp native mix0 mix1 release; do
  case $mode in
    interp)  "$T" --db "$V" run --interp --no-warm > "$W/out" 2>&1 ;;
    native)  "$T" --db "$V" run --no-warm > "$W/out" 2>&1 ;;
    mix0)    "$T" --db "$V" run --mix 0 > "$W/out" 2>&1 ;;
    mix1)    "$T" --db "$V" run --mix 1 > "$W/out" 2>&1 ;;
    release) "$W/vprog" > "$W/out" 2>&1 ;;
  esac
  grep -v '^  at ' "$W/out" | cmp -s - tests/rust_values.out || { echo "FAIL rust values [$mode]"; grep -v '^  at ' "$W/out" | diff - tests/rust_values.out | head -5; fail=1; }
done
echo "ok   structs, enums, options, maps and results cross to Rust by value, every way"
printf 'struct P { x: int }\nrust fn twice(p: P) -> P {\n    P { x: p.x * 2 }\n}\nfn main() {\n  var t = 0\n  for i in 0..3000 { t += twice(P { x: i }).x }\n  print(t)\n}\n' | "$T" --db "$W/leak.db" put > /dev/null 2>&1
[ "$(CAUDLE_RC_STATS=1 "$T" --db "$W/leak.db" run --interp --no-warm 2>&1 | tr '\n' ' ' | sed 's/blocks made.*, //')" = "8997000 [rc] 6005 0 never freed " ] || CAUDLE_RC_STATS=1 "$T" --db "$W/leak.db" run --interp --no-warm 2>&1 | grep -q ' 0 never freed' && echo "ok   what crosses by value leaves no block behind" || { echo "FAIL rust values leak"; fail=1; }
printf 'rust type Dur = std::time::Duration\nrust fn secs(n: int) -> Dur {\n    std::time::Duration::from_secs(n as u64)\n}\nfn main() {\n  print(secs(1) == secs(1))\n}\n' | "$T" --db "$W/hk.db" put 2>&1 | grep -q 'define `rust fn dur_eq(a: Dur, b: Dur) -> bool { \*a == \*b }`' \
  && echo "ok   comparing two of a rust type says which function to define" || { echo "FAIL rust type hook message"; fail=1; }

rm -rf "$W"
[ $fail = 0 ] && echo "all passed" || { echo "FAILURES"; exit 1; }
