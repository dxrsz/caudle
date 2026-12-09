#!/bin/sh
# Rust interop tests. Separate from run.sh because they need cargo and, the
# first time, the network (to fetch the `regex` crate).
set -u
cd "$(dirname "$0")/.."
cargo build --release --quiet || exit 1
T="$PWD/target/release/tern"
W=$(mktemp -d); D="$W/r.db"; fail=0
"$T" --db "$D" put examples/rust.tn > "$W/put" 2>&1 || { cat "$W/put"; echo "FAIL put"; exit 1; }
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
# A Rust type cannot be built or taken apart from Tern.
printf 'fn sneaky() -> Regex {\n  return Regex { }\n}\n' | "$T" --db "$D" put 2>&1 | grep -q 'is a Rust type' \
  && echo "ok   a Rust type cannot be constructed in Tern" || { echo "FAIL opaque"; fail=1; }
# Editing a Tern function does not rebuild the Rust.
before=$(ls "$D/cache" | grep -c '^rust-')
printf 'fn numbers(re: Regex, line: text) -> int {\n  return len(find_all(re, line))\n}\n' | "$T" --db "$D" put > /dev/null
[ "$before" = "$(ls "$D/cache" | grep -c '^rust-')" ] && [ "$("$T" --db "$D" run --no-warm < /dev/null | sed -n 4p)" = 3 ] \
  && echo "ok   editing Tern code leaves the Rust library alone" || { echo "FAIL rust rebuilt"; fail=1; }

rm -rf "$W"
[ $fail = 0 ] && echo "all passed" || { echo "FAILURES"; exit 1; }
