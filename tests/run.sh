#!/bin/sh
# Differential tests: every program must print the same thing when fully
# interpreted, fully compiled, half and half (both ways round), and as an
# optimised executable. Usage: tests/run.sh   (from the repository root)
set -u
cd "$(dirname "$0")/.."
cargo build --release --quiet || exit 1
T="$PWD/target/release/caudle"
W=$(mktemp -d)
fail=0

# modes NAME STDIN_FILE -> writes $W/NAME.MODE.out (stdout, stderr, exit code)
modes() {
  name=$1; in=$2
  db="$W/$name.db"
  for mode in interp native mix0 mix1 release fast; do
    case $mode in
      fast)    env -u CAUDLE_RC_CHECK "$db/fast" < "$in" > "$W/$name.$mode.out" 2>&1 ;;
      interp)  "$T" --db "$db" run --interp --no-warm < "$in" > "$W/$name.$mode.out" 2>&1 ;;
      native)  "$T" --db "$db" run --no-warm < "$in" > "$W/$name.$mode.out" 2>&1 ;;
      mix0)    "$T" --db "$db" run --mix 0 < "$in" > "$W/$name.$mode.out" 2>&1 ;;
      mix1)    "$T" --db "$db" run --mix 1 < "$in" > "$W/$name.$mode.out" 2>&1 ;;
      release) "$db/prog" < "$in" > "$W/$name.$mode.out" 2>&1 ;;
    esac
    echo "exit $?" >> "$W/$name.$mode.out"
    # Where a fault happened is reported by the interpreter and development
    # code but not by release builds; it is checked separately below.
    grep -v '^  at ' "$W/$name.$mode.out" > "$W/tmp.out"; mv "$W/tmp.out" "$W/$name.$mode.out"
  done
}

# check NAME STDIN_FILE EXPECTED_FILE LABEL
check() {
  modes "$1" "$2"
  for mode in interp native mix0 mix1 release fast; do
    if ! cmp -s "$W/$1.$mode.out" "$3"; then
      echo "FAIL $4 [$mode]"; diff "$W/$1.$mode.out" "$3" | head -5; fail=1
    fi
  done
  echo "ok   $4"
}

load() {
  "$T" --db "$W/$1.db" put "tests/$1.cdl" > /dev/null || { echo "FAIL put $1"; exit 1; }
  "$T" --db "$W/$1.db" warm > /dev/null || exit 1
  CAUDLE_RC_CHECK=1 "$T" --db "$W/$1.db" build -o "$W/$1.db/prog" > /dev/null || exit 1
  # (And as it is built when nothing is asked for: without the checks of
  # each use against a freed block.)
  "$T" --db "$W/$1.db" build -o "$W/$1.db/fast" > /dev/null || exit 1
}

load semantics
{ cat tests/semantics.out; echo "exit 0"; } > "$W/want"
check semantics /dev/null "$W/want" "semantics"

load features
{ cat tests/features.out; echo "exit 0"; } > "$W/want"
check features /dev/null "$W/want" "features (maps, sorting, text, lists)"

# Memory. With CAUDLE_RC_CHECK a freed block is never reused and touching one
# stops the program, so a value dropped too early shows; CAUDLE_RC_STATS says
# how many blocks were never freed.
load gc
echo 4 > "$W/gc.in"
{ cat tests/gc.out; echo "exit 0"; } > "$W/want"
export CAUDLE_RC_CHECK=1
check gc "$W/gc.in" "$W/want" "nothing is used after it is freed, in any mode"
unset CAUDLE_RC_CHECK
left=$(echo 4 | CAUDLE_RC_STATS=1 "$W/gc.db/prog" 2>&1 > /dev/null | sed -n 's/.*made, \([0-9]*\) never freed.*/\1/p')
[ "$left" = 0 ] && echo "ok   every block is freed by the end" || { echo "FAIL blocks were never freed (${left:-?})"; fail=1; }
peak=$(echo 5000 | /usr/bin/time -l "$W/gc.db/prog" 2>&1 > /dev/null | awk '/maximum resident set size/ { print int($1 / 1048576) }')
[ -z "$peak" ] && peak=$(echo 5000 | /usr/bin/time -v "$W/gc.db/prog" 2>&1 > /dev/null | awk '/Maximum resident set size/ { print int($NF / 1024) }')
[ -n "$peak" ] && [ "$peak" -lt 150 ] && echo "ok   a program that allocates 700 MB peaks at $peak MB" || { echo "FAIL memory is not being freed (peak ${peak:-?} MB)"; fail=1; }

# Results and enum values through every way one moves between a local, a
# parameter, a result and a list, map, struct, tuple or another value.
load unboxed
{ cat tests/unboxed.out; echo "exit 0"; } > "$W/want"
check unboxed /dev/null "$W/want" "results and enum values, moved every way"
export CAUDLE_RC_CHECK=1
check unboxed /dev/null "$W/want" "and with no freed block ever reused"
unset CAUDLE_RC_CHECK

# Every value is its own, and changes are made through `var` and `mut`.
load values
{ cat tests/values.out; echo "exit 0"; } > "$W/want"
export CAUDLE_RC_CHECK=1
check values /dev/null "$W/want" "values are their own, and mut parameters change the caller's"
unset CAUDLE_RC_CHECK
left=$(CAUDLE_RC_STATS=1 "$W/values.db/prog" 2>&1 > /dev/null | sed -n 's/.*made, \([0-9]*\) never freed.*/\1/p')
[ "$left" = 0 ]; reg0=$?; [ $reg0 = 0 ] && echo "ok   and every block of it is freed" || { echo "FAIL blocks were never freed (${left:-?})"; fail=1; }

# Equality on values, contexts that code changes, `match` as a value,
# functions with type parameters, and sixteen parameters.
load more
{ cat tests/more.out; echo "exit 0"; } > "$W/want"
export CAUDLE_RC_CHECK=1
check more /dev/null "$W/want" "equality, changeable contexts, match values, type parameters"
unset CAUDLE_RC_CHECK
left=$(CAUDLE_RC_STATS=1 "$W/more.db/prog" 2>&1 > /dev/null | sed -n 's/.*made, \([0-9]*\) never freed.*/\1/p')
[ "$left" = 0 ] && echo "ok   and every block of that is freed" || { echo "FAIL blocks were never freed (${left:-?})"; fail=1; }

# The standard library and the built-ins that came with it.
export CAUDLE_STD_TMP="$W"
load std
{ cat tests/std.out; echo "exit 0"; } > "$W/want"
export CAUDLE_RC_CHECK=1
check std /dev/null "$W/want" "the standard library's list, map, text, maths and file functions"
unset CAUDLE_RC_CHECK
left=$(CAUDLE_RC_STATS=1 "$W/std.db/prog" 2>&1 > /dev/null | sed -n 's/.*made, \([0-9]*\) never freed.*/\1/p')
[ "$left" = 0 ] && echo "ok   and every block of that is freed" || { echo "FAIL blocks were never freed (${left:-?})"; fail=1; }
"$T" --db "$W/std.db" show --all | grep -q '^fn std::' && { echo "FAIL show --all lists the standard library"; fail=1; }
"$T" --db "$W/std.db" index | grep -q '^std::    (.* the standard library' && "$T" --db "$W/std.db" show std::filter | grep -q 'fn std::filter\[T\]' && echo "ok   the library is one line of the index and is shown by name" || { echo "FAIL library listing"; fail=1; }

load order
{ cat tests/order.out; echo "exit 0"; } > "$W/want"
export CAUDLE_RC_CHECK=1
check order /dev/null "$W/want" "an argument keeps its value when a later one changes its variable"

load lambda
{ cat tests/lambda.out; echo "exit 0"; } > "$W/want"
check lambda /dev/null "$W/want" "functions written in place, with the variables around them copied in"

load unit
{ cat tests/unit.out; echo "exit 0"; } > "$W/want"
check unit /dev/null "$W/want" "a result with no value: ok(), ?, match"

load matchlit
{ cat tests/matchlit.out; echo "exit 0"; } > "$W/want"
check matchlit /dev/null "$W/want" "match on numbers and text"

load option
{ cat tests/option.out; echo "exit 0"; } > "$W/want"
check option /dev/null "$W/want" "option[T]: some, none, match, ==, in structs and lists"

load lambda2
{ cat tests/lambda2.out; echo "exit 0"; } > "$W/want"
check lambda2 /dev/null "$W/want" "functions written in place inside functions with type parameters"

load fixes3
{ cat tests/fixes3.out; echo "exit 0"; } > "$W/want"
check fixes3 /dev/null "$W/want" "recursion from a function written in place, arm names over definitions, items in a match mut arm"

load apply
{ cat tests/apply.out; echo "exit 0"; } > "$W/want"
check apply /dev/null "$W/want" "calling what a field, an item or a call gives"
load append
{ cat tests/append.out; echo "exit 0"; } > "$W/want"
CAUDLE_RC_CHECK=1 check append /dev/null "$W/want" "adding to a text in place leaves other holders alone"
load armstmt
{ cat tests/armstmt.out; echo "exit 0"; } > "$W/want"
CAUDLE_RC_CHECK=1 check armstmt /dev/null "$W/want" "lets and calls before the value of a match arm"
"$T" --db "$W/armstmt.db" show --all | "$T" --db "$W/armstmt2.db" put | grep -q '^checked' && echo "ok   arms with lets read back" || { echo "FAIL arms with lets read back"; fail=1; }
load retparam
{ cat tests/retparam.out; echo "exit 0"; } > "$W/want"
CAUDLE_RC_CHECK=1 check retparam /dev/null "$W/want" "a type parameter settled by the wanted result"
load rangeloop
{ cat tests/rangeloop.out; echo "exit 0"; } > "$W/want"
CAUDLE_RC_CHECK=1 check rangeloop /dev/null "$W/want" "a loop over range counts without making a list"
load arms
{ cat tests/arms.out; echo "exit 0"; } > "$W/want"
CAUDLE_RC_CHECK=1 check arms /dev/null "$W/want" "one arm for several variants"
"$T" --db "$W/arms.db" show kind | grep -q 'Add(_, _), Sub(_, _) {' && echo "ok   arms with the same body are shown as one" || { echo "FAIL arms shown as one"; fail=1; }
load lamtry
{ cat tests/lamtry.out; echo "exit 0"; } > "$W/want"
CAUDLE_RC_CHECK=1 check lamtry /dev/null "$W/want" "? inside a function written in place"
load alias
{ cat tests/alias.out; echo "exit 0"; } > "$W/want"
CAUDLE_RC_CHECK=1 check alias /dev/null "$W/want" "arguments lent from a variable stay as they were"
load lib3
{ cat tests/lib3.out; echo "exit 0"; } > "$W/want"
CAUDLE_RC_CHECK=1 check lib3 /dev/null "$W/want" "add_to, from_bytes and bytes"
load lift
{ cat tests/lift.out; echo "exit 0"; } > "$W/want"
CAUDLE_RC_CHECK=1 check lift /dev/null "$W/want" "lists a loop only indexes: length and items read once"
load small
{ cat tests/small.out; echo "exit 0"; } > "$W/want"
CAUDLE_RC_CHECK=1 check small /dev/null "$W/want" "an enum value held in its word: every size of number, match mut, equality, sharing"

load wide
{ cat tests/wide.out; echo "exit 0"; } > "$W/want"
CAUDLE_RC_CHECK=1 check wide /dev/null "$W/want" "lists of structs of numbers: every list operation, sharing, fields changed in place"

load nums
{ cat tests/nums.out; echo "exit 0"; } > "$W/want"
CAUDLE_RC_CHECK=1 check nums /dev/null "$W/want" "structs of numbers held as the numbers: variables, parameters, results, fields, options, maps, lambdas"

load gstruct
{ cat tests/gstruct.out; echo "exit 0"; } > "$W/want"
CAUDLE_RC_CHECK=1 check gstruct /dev/null "$W/want" "structs with type parameters: made, read, changed, compared, in lists, maps, options and functions for any type"
load genum
{ cat tests/genum.out; echo "exit 0"; } > "$W/want"
CAUDLE_RC_CHECK=1 check genum /dev/null "$W/want" "enums with type parameters: trees, either, matched in functions for any type, compared, changed in place"
load numtuple
{ cat tests/numtuple.out; echo "exit 0"; } > "$W/want"
CAUDLE_RC_CHECK=1 check numtuple /dev/null "$W/want" "a tuple of numbers: returned, taken apart, changed, compared, in lists the runtime makes, structs, options, maps"
load floatenum
{ cat tests/floatenum.out; echo "exit 0"; } > "$W/want"
CAUDLE_RC_CHECK=1 check floatenum /dev/null "$W/want" "floats in enum values: round ones kept in the word, others in blocks, equal either way"
load ownfacts
{ cat tests/ownfacts.out; echo "exit 0"; } > "$W/want"
CAUDLE_RC_CHECK=1 check ownfacts /dev/null "$W/want" "a block made this code's own is not asked about again, until something else could hold it"
load sorts
{ cat tests/sorts.out; echo "exit 0"; } > "$W/want"
CAUDLE_RC_CHECK=1 check sorts /dev/null "$W/want" "sort, order, unique and sort_by_key: order kept among equals, zeros, not-a-number, the ends of the int range, long equal starts of texts"
load queue
{ cat tests/queue.out; echo "exit 0"; } > "$W/want"
CAUDLE_RC_CHECK=1 check queue /dev/null "$W/want" "a list taken from at the front and pushed at the back: the same in every way of running"
load layers
{ cat tests/layers.out; echo "exit 0"; } > "$W/want"
CAUDLE_RC_CHECK=1 check layers /dev/null "$W/want" "long maps held by a list of earlier states and changed: the same as when every copy is whole (the expected output was made with CAUDLE_MAP_WHOLE=1)"
load fields2
{ cat tests/fields2.out; echo "exit 0"; } > "$W/want"
CAUDLE_RC_CHECK=1 check fields2 /dev/null "$W/want" "two different fields of one variable as two mut arguments, with copies of the whole held meanwhile"
load keys
{ cat tests/keys.out; echo "exit 0"; } > "$W/want"
CAUDLE_RC_CHECK=1 check keys /dev/null "$W/want" "maps keyed by tuples, enums, structs, options and lists"
load strany
{ cat tests/strany.out; echo "exit 0"; } > "$W/want"
CAUDLE_RC_CHECK=1 check strany /dev/null "$W/want" "str of lists, maps, tuples, structs, enums, options and results"
load genkeys
{ cat tests/genkeys.out; echo "exit 0"; } > "$W/want"
CAUDLE_RC_CHECK=1 check genkeys /dev/null "$W/want" "functions and structs written for any map key type; group_by, count_by, entries, lookup with any key"
load tageq
{ cat tests/tageq.out; echo "exit 0"; } > "$W/want"
CAUDLE_RC_CHECK=1 check tageq /dev/null "$W/want" "== against a variant that holds nothing, for every shape of enum"
load fnname
{ cat tests/fnname.out; echo "exit 0"; } > "$W/want"
CAUDLE_RC_CHECK=1 check fnname /dev/null "$W/want" "built-ins and functions with type parameters named where a function is wanted"
load sortin
{ cat tests/sortin.out; echo "exit 0"; } > "$W/want"
CAUDLE_RC_CHECK=1 check sortin /dev/null "$W/want" "sort_by with the function written in place, on variables, fields, items and mut parameters"
load flatrefs1
{ cat tests/flatrefs1.out; echo "exit 0"; } > "$W/want"
CAUDLE_RC_CHECK=1 check flatrefs1 /dev/null "$W/want" "structs with texts and lists held as their fields: made, changed through mut, compared, sorted, popped"
load flatrefs2
{ cat tests/flatrefs2.out; echo "exit 0"; } > "$W/want"
CAUDLE_RC_CHECK=1 check flatrefs2 /dev/null "$W/want" "such structs in maps, options, results, closures, keys, nested lists and struct fields"
load flatrefs3
{ cat tests/flatrefs3.out; echo "exit 0"; } > "$W/want"
CAUDLE_RC_CHECK=1 check flatrefs3 /dev/null "$W/want" "a let read out of a parameter, another let or a loop item is lent what it holds"
load flatrefs4
{ cat tests/flatrefs4.out; echo "exit 0"; } > "$W/want"
CAUDLE_RC_CHECK=1 check flatrefs4 /dev/null "$W/want" "such structs swapped, copied and replaced in loops over lists that hold their fields"
load flatrefs5
{ cat tests/flatrefs5.out; echo "exit 0"; } > "$W/want"
CAUDLE_RC_CHECK=1 check flatrefs5 /dev/null "$W/want" "a let read out of a let that owns its value is not lent it: the first lets go after its last use"
load flatrefs6
{ cat tests/flatrefs6.out; echo "exit 0"; } > "$W/want"
CAUDLE_RC_CHECK=1 check flatrefs6 /dev/null "$W/want" "a part read out of a block about to be let go of is taken hold of first"
load flatrefs7
{ cat tests/flatrefs7.out; echo "exit 0"; } > "$W/want"
CAUDLE_RC_CHECK=1 check flatrefs7 /dev/null "$W/want" "loop items and lets out of parameters are lent, whatever they hold"
load flatrefs8
{ cat tests/flatrefs8.out; echo "exit 0"; } > "$W/want"
CAUDLE_RC_CHECK=1 check flatrefs8 /dev/null "$W/want" "a list of tuples of numbers holds their parts"
load flatrefs9
{ cat tests/flatrefs9.out; echo "exit 0"; } > "$W/want"
CAUDLE_RC_CHECK=1 check flatrefs9 /dev/null "$W/want" "tuples that hold texts, lists and structs are held as their parts, in variables and lists"
load tupleord
{ cat tests/tupleord.out; echo "exit 0"; } > "$W/want"
CAUDLE_RC_CHECK=1 check tupleord /dev/null "$W/want" "tuples in order, a heap of tuples, pop_front"
load printmany
{ cat tests/printmany.out; echo "exit 0"; } > "$W/want"
CAUDLE_RC_CHECK=1 check printmany /dev/null "$W/want" "print of several values, and of whole values"
load par
{ cat tests/par.out; echo "exit 0"; } > "$W/want"
CAUDLE_RC_CHECK=1 check par /dev/null "$W/want" "par_map: shared lists and maps, contexts, nesting, output in order"
load where
{ cat tests/where.out; echo "exit 0"; } > "$W/want"
CAUDLE_RC_CHECK=1 check where /dev/null "$W/want" "where: functions found by name for built-in types and beside a struct, passed on, given"
load numenum
{ cat tests/numenum.out; echo "exit 0"; } > "$W/want"
CAUDLE_RC_CHECK=1 check numenum /dev/null "$W/want" "an enum whose variants hold numbers: made, matched, compared, changed in place, in lists, structs, options, maps"
load mutnum
{ cat tests/mutnum.out; echo "exit 0"; } > "$W/want"
CAUDLE_RC_CHECK=1 check mutnum /dev/null "$W/want" "a struct of numbers given to a mut parameter from a variable, a list, a field, a context, a function value"

load consts
{ cat tests/consts.out; echo "exit 0"; } > "$W/want"
CAUDLE_RC_CHECK=1 check consts /dev/null "$W/want" "constants, and match on them"
"$T" --db "$W/consts.db" show --all | "$T" --db "$W/consts2.db" put | grep -q '^checked' && printf 'const max_depth: int = 5\n' | "$T" --db "$W/consts.db" put | grep -q 'FAIL\|failing' && printf 'fn f() {\n  with max_depth = 2 { print(1) }\n}\n' | "$T" --db "$W/consts.db" put 2>&1 | grep -q 'is a constant' && echo "ok   a constant reads back, reruns its users when changed, and is never set" || { echo "FAIL constants"; fail=1; }
load infer
{ cat tests/infer.out; echo "exit 0"; } > "$W/want"
check infer /dev/null "$W/want" "none, [] and err typed by what comes after; character arms"

load leave
{ cat tests/leave.out; echo "exit 0"; } > "$W/want"
check leave /dev/null "$W/want" "return and fault as arms and branches of a value"

load open
{ cat tests/open.out; echo "exit 0"; } > "$W/want"
check open /dev/null "$W/want" "match mut changes a variant's fields where they are"
unset CAUDLE_RC_CHECK

# The library's modules, each with the tests its author wrote for it.
for m in core fmt date random json csv; do
  out=$(CAUDLE_STD_DEV=1 "$T" --db "$W/lib_$m.db" put "tests/std/$m.cdl" 2>&1)
  echo "$out" | grep -q '^tests: .* pass$' && ! echo "$out" | grep -q 'FAIL\|^error' && echo "ok   std::$m passes its tests" || { echo "FAIL std::$m"; echo "$out" | grep 'FAIL\|^error' | head -3; fail=1; }
done

load scopes
{ cat tests/scopes.out; echo "exit 0"; } > "$W/want"
check scopes /dev/null "$W/want" "scopes: nearest name wins, :: for the top, built-ins taken over in one scope"

load context
{ cat tests/context.out; echo "exit 0"; } > "$W/want"
check context /dev/null "$W/want" "contexts: with sets, every way out restores, defaults outside"

load tries
{ cat tests/tries.out; echo "exit 0"; } > "$W/want"
check tries /dev/null "$W/want" "? anywhere in an expression stops the rest of it"

load enums
{ cat tests/enums.out; echo "exit 0"; } > "$W/want"
check enums /dev/null "$W/want" "enums, match, sort_by, value-if, heap"
printf 'enum E { A, B(n: int) }\nfn f(e: E) -> int {\n  match e {\n    A { return 1 }\n  }\n}\n' | "$T" --db "$W/enums.db" put 2>&1 | grep -q 'does not cover B' \
  && echo "ok   a match must cover every variant" || { echo "FAIL exhaustiveness"; fail=1; }

load wide
{ cat tests/wide.out; echo "exit 0"; } > "$W/want"
check wide /dev/null "$W/want" "floats, big integers, tuples, results and ?"

load fnvals
{ cat tests/fnvals.out; echo "exit 0"; } > "$W/want"
check fnvals /dev/null "$W/want" "functions as values"
"$T" --db "$W/fnvals.db" mv add plus_fn > /dev/null
"$T" --db "$W/fnvals.db" run --no-warm | cmp -s - tests/fnvals.out && echo "ok   renaming a function follows its uses as a value" || { echo "FAIL rename of a function value"; fail=1; }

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

# A fault names the function and shows the source line, interpreted or compiled.
echo 7 > "$W/in"
want='  at pick, line 2 of `caudle show pick`: return xs[i]'
for flags in "--interp --no-warm" "--no-warm"; do
  "$T" --db "$W/faults.db" run $flags < "$W/in" 2>&1 | grep -qxF "$want" || { echo "FAIL fault location [$flags]"; fail=1; }
done
echo "ok   faults report the function and source line"

# One write reports every independent error in a definition, not just the first.
printf 'fn bad(n: int) -> int {\n  let a = n + "x"\n  let b = a + 1\n  nope(n)\n  let c: text = 5\n  return c\n}\n' > "$W/bad.cdl"
n=$("$T" --db "$W/faults.db" put "$W/bad.cdl" 2>&1 | grep -c '^error in fn')
[ "$n" = 3 ] && echo "ok   a write reports all errors in a definition" || { echo "FAIL expected 3 errors, got $n"; fail=1; }

load orderbook
for in in tests/orderbook/*.in; do
  { cat "${in%.in}.out"; echo "exit 0"; } > "$W/want"
  check orderbook "$in" "$W/want" "orderbook $(basename "$in" .in)"
done

# The stored form must be accepted back unchanged, and the write rules must hold.
"$T" --db "$W/semantics.db" show --all > "$W/all.cdl"
"$T" --db "$W/round.db" put "$W/all.cdl" > /dev/null
"$T" --db "$W/round.db" show --all | cmp -s - "$W/all.cdl" && echo "ok   stored form round-trips" || { echo "FAIL round-trip"; fail=1; }
"$T" --db "$W/round.db" run --interp --no-warm | cmp -s - tests/semantics.out && echo "ok   round-tripped program runs the same" || { echo "FAIL round-trip run"; fail=1; }
before=$(cat "$W"/round.db/defs/* | cksum)
printf 'fn three(a: int, b: int) -> int {\n  return a + b\n}\n' | "$T" --db "$W/round.db" put > /dev/null 2>&1 && { echo "FAIL breaking write was accepted"; fail=1; }
"$T" --db "$W/round.db" rm note > /dev/null 2>&1 && { echo "FAIL rm of a used definition was accepted"; fail=1; }
[ "$before" = "$(cat "$W"/round.db/defs/* | cksum)" ] && echo "ok   rejected writes change nothing" || { echo "FAIL rejected write changed the database"; fail=1; }
"$T" --db "$W/semantics.db" mv note record > /dev/null
"$T" --db "$W/semantics.db" status | grep -q "15 functions, 15 with current" && echo "ok   rename recompiles nothing" || { echo "FAIL rename invalidated compiled code"; fail=1; }
"$T" --db "$W/semantics.db" run --no-warm | cmp -s - tests/semantics.out || { echo "FAIL run after rename"; fail=1; }

# A definition may share a name with a built-in. Code stored before it exists
# keeps meaning the built-in, including after a show/put round trip.
D="$W/shadow.db"
printf 'fn count(xs: list[int]) -> int {\n  return len(xs) + find("abc", "c")\n}\nfn main() {\n  print(count([1, 2]))\n}\n' | "$T" --db "$D" put > /dev/null
printf 'fn len(xs: list[int]) -> int {\n  return 100\n}\nfn find(a: int) -> int {\n  return a\n}\n' | "$T" --db "$D" put > /dev/null
"$T" --db "$D" show count | "$T" --db "$D" put > /dev/null
a=$("$T" --db "$D" run --interp --no-warm)
printf 'fn main() {\n  print(len([1, 2]) + @len([1, 2]) + find(5))\n}\n' | "$T" --db "$D" put > /dev/null
b=$("$T" --db "$D" run --interp --no-warm)
[ "$a" = 4 ] && [ "$b" = 107 ] && echo "ok   definitions can share names with built-ins" || { echo "FAIL shadowing: $a $b"; fail=1; }

# ---- Regressions: bugs found by building applications in Caudle ----
D="$W/reg.db"; t() { "$T" --db "$D" "$@"; }
reg() { if [ "$1" = 0 ]; then echo "ok   $2"; else echo "FAIL $2"; fail=1; fi; }

# Renaming a type follows it into inferred `let` types.
printf 'struct P { x: int }\nfn make() -> (P, int) {\n  return (P { x: 1 }, 2)\n}\nfn user() -> int {\n  let t = make()\n  return t.1\n}\n' | t put > /dev/null
t mv P Point > /dev/null; t check > /dev/null 2>&1; reg $? "renaming a type follows inferred let types"

# A rename that a local variable would capture is refused.
printf 'fn sq(n: int) -> int {\n  return n * n\n}\nfn cube(n: int) -> int {\n  return n * n * n\n}\nfn pick() -> int {\n  let g = sq\n  let f = cube\n  return f(2) + g(1)\n}\n' | t put > /dev/null
t mv cube g > "$W/o" 2>&1; grep -q 'has a variable called `g`' "$W/o"; reg $? "a rename that a local would capture is refused"

# Inputs that used to be stored in a form that could not be read back.
printf 'fn f() -> float {\n  return 1e400\n}\n' | t put > "$W/o" 2>&1; grep -q 'too large for a float' "$W/o"; reg $? "a float literal that overflows is refused"
printf 'fn f() -> int {\n  let o = (7,)\n  return 1\n}\n' | t put > "$W/o" 2>&1; grep -q 'two or more parts' "$W/o"; reg $? "a one-part tuple is refused"
printf 'fn nxt(mut c: list[int]) -> int {\n  push(c, 1)\n  return len(c)\n}\nfn f() {\n  var xs = [0, 0, 0]\n  var c: list[int] = []\n  xs[nxt(c)] += 5\n}\n' | t put > "$W/o" 2>&1
grep -q 'evaluated twice' "$W/o"; reg $? "a compound assignment whose target has a call is refused"
printf 'fn f() -> int {\n  let xs = [1]\n  push(xs, 2)\n  return len(xs)\n}\n' | t put > "$W/o" 2>&1; grep -q 'declared with `let`, so it never changes; declare it with `var`' "$W/o"; reg $? "changing a let is refused, with the fix"
printf 'fn f(xs: list[int]) {\n  push(xs, 2)\n}\n' | t put > "$W/o" 2>&1; grep -q 'declare it `mut xs: list\[int\]`' "$W/o"; reg $? "changing a parameter is refused, with the fix"
printf 'struct P { n: int }\nfn f(mut ps: list[P]) {\n  for p in ps { p.n = 0 }\n}\n' | t put > "$W/o" 2>&1; grep -q '`p` is a copy of the item' "$W/o"; reg $? "changing a loop variable is refused"
printf 'fn make() -> list[int] {\n  return [1]\n}\nfn f() {\n  push(make(), 2)\n}\n' | t put > "$W/o" 2>&1; grep -q 'a change to it would be lost' "$W/o"; reg $? "changing a value that has no name is refused"
printf 'fn two(mut a: list[int], mut b: list[int]) {\n  push(a, len(b))\n}\nfn f() {\n  var xs = [1]\n  two(xs, xs)\n}\n' | t put > "$W/o" 2>&1; grep -q 'twice as something it changes' "$W/o"; reg $? "one variable cannot be changed through two parameters"
printf 'fn inc(mut n: int) {\n  n += 1\n}\nfn f() -> int {\n  let n = 1\n  inc(n)\n  return n\n}\n' | t put > "$W/o" 2>&1; grep -q '`inc` changes its argument 1' "$W/o"; reg $? "a mut argument must be changeable, and the message says which function wants it"
printf 'struct B { xs: list[int] }\nfn f(mut b: B) -> int {\n  var xs = b.xs\n  push(xs, 1)\n  return 0\n}\n' | t put > "$W/o" 2>&1; grep -q '`xs` is a copy of `b.xs`' "$W/o" && grep -q 'b.xs = xs' "$W/o"; reg $? "a copy that is changed and then dropped gets a note"
printf 'struct B { xs: list[int] }\nfn g(mut b: B) -> int {\n  var xs = b.xs\n  push(xs, 1)\n  b.xs = xs\n  return len(xs)\n}\n' | t put > "$W/o" 2>&1; ! grep -q 'is a copy of' "$W/o"; reg $? "and no note when it is written back"
printf 'struct Ix { size: int }\nstruct H { m: map[text, Ix] }\nfn h(mut h: H) {\n  var ix = Ix { size: 0 }\n  h.m["a"] = ix\n  ix.size += 1\n}\n' | t put > "$W/o" 2>&1; grep -q '`ix` is stored here' "$W/o"; reg $? "a value stored and then changed gets a note"
printf 'fn make() -> list[int] {\n  return [1]\n}\nfn k() {\n  push(make(), 2)\n}\n' | t put > "$W/o" 2>&1; grep -q 'What a function returns is a value of its own' "$W/o"; reg $? "and the refusal for a call says what a call returns"
printf 'struct P { f: fn(int) -> int }\nfn same(a: P, b: P) -> bool {\n  return a == b\n}\n' | t put > "$W/o" 2>&1; grep -q 'cannot be compared with `==`: it holds a function' "$W/o"; reg $? "equality is refused on a type that holds a function"
printf 'context limit: int = 3\nfn raise() {\n  limit = 4\n}\n' | t put > "$W/o" 2>&1; grep -q 'declare it `context mut limit' "$W/o"; reg $? "a plain context cannot be changed, and the refusal says how to declare one that can"
printf 'fn pick[T](a: int) -> list[T] {\n  return []\n}\nfn user() -> int {\n  let x = pick(1)\n  return len(x)\n}\n' | t put > "$W/o" 2>&1; grep -q 'says what `T` is' "$W/o"; reg $? "a type parameter no argument settles is refused"
printf 'fn first[T](xs: list[T]) -> T {\n  return xs[0]\n}\nfn use() -> int {\n  let f = first\n  return 1\n}\n' | t put > "$W/o" 2>&1; grep -q 'has type parameters, and a function used as a value cannot' "$W/o"; reg $? "a function with type parameters is not a value"
printf 'fn first[T](xs: list[T]) -> T {\n  return xs[0]\n}\nfn use() -> int {\n  return first(["a"])\n}\n' | t put > "$W/o" 2>&1; grep -q 'must be int, found text' "$W/o"; reg $? "the type chosen for a type parameter is checked where the result is used"
printf 'enum E { A, B(n: int) }\nfn f(e: E) -> int {\n  return match e { A { 0 } B(n) { "x" } }\n}\n' | t put > "$W/o" 2>&1; grep -q 'must all be int' "$W/o"; reg $? "the arms of a match used as a value must agree"
printf 'fn f[T](a: int) -> int {\n  return a\n}\n' | t put > "$W/o" 2>&1; grep -q 'must appear in the type of a parameter' "$W/o"; reg $? "a type parameter no parameter mentions is refused where it is defined"
printf 'fn lp() {\n  for i in 0..3 { i = 2 }\n}\n' | t put > "$W/o" 2>&1; grep -q "is the loop's counter" "$W/o"; reg $? "assigning to a loop's counter is refused as what it is"
printf 'struct B { xs: list[int] }\nfn cp(b: B) -> int {\n  var xs = b.xs\n  push(xs, 1)\n  return 0\n}\n' | t put > "$W/o" 2>&1; ! grep -q 'is a copy of' "$W/o"; reg $? "a changed copy of something that cannot change gets no note"
printf 'enum E { A(xs: list[int]), B }\nfn f(mut e: E) {\n  match mut e {\n    A(xs) {\n      e = E.B\n      push(xs, 1)\n    }\n    B { }\n  }\n}\n' | t put > "$W/o" 2>&1; grep -q 'is open in a `match mut`' "$W/o"; reg $? "what a match mut has open cannot be changed by its own name in the arm"
printf 'enum E { A(xs: list[int]), B }\nfn f(mut es: list[E]) {\n  var i = 0\n  match mut es[i] {\n    A(xs) { push(xs, 1) }\n    B { }\n  }\n}\n' | t put > "$W/o" 2>&1; grep -q 'must be a number, a text, or a name that cannot change' "$W/o"; reg $? "match mut wants an index that cannot change"
printf 'enum I { X(n: int), Y }\nenum E { A(inner: I), B }\nfn f(mut e: E) {\n  match mut e {\n    A(inner) {\n      match mut inner {\n        X(n) {\n          inner = I.Y\n          n = 5\n        }\n        Y { }\n      }\n    }\n    B { }\n  }\n}\n' | t put > "$W/o" 2>&1; grep -q 'is open in a `match mut`' "$W/o"; reg $? "an outer arm's name cannot be replaced while an inner match mut has it open"
printf 'enum E { A(xs: list[int]), B }\nfn f(e: E) {\n  match mut e {\n    A(xs) { push(xs, 1) }\n    B { }\n  }\n}\n' | t put > "$W/o" 2>&1; grep -q 'is a parameter, and a function does not change' "$W/o"; reg $? "match mut needs something that can be changed"
printf 'enum E { A(xs: list[int]), B }\ncontext mut ce: E = E.B\nfn f() {\n  match mut ce {\n    A(xs) { push(xs, 1) }\n    B { }\n  }\n}\n' | t put > "$W/o" 2>&1; grep -q 'cannot open a context directly' "$W/o"; reg $? "match mut on a context says what to do instead"
printf 'fn c(xs: list[int]) -> list[int] {\n  var seen: list[int] = []\n  return filter(xs, |x| push(seen, x))\n}\n' | t put > "$W/o" 2>&1; grep -q "is the function's own" "$W/o"; reg $? "a function written in place cannot change the variables around it"
printf 'fn a() -> int {\n  let f = |x| x + 1\n  return f(1)\n}\n' | t put > "$W/o" 2>&1; grep -q 'nothing here says what `x` is' "$W/o"; reg $? "a parameter with nothing to say its type is asked for one"
printf 'fn d(ts: list[text]) -> result[list[int]] {\n  return ok(map(ts, |t| try_int(t)?))\n}\n' | t put > "$W/o" 2>&1; grep -q 'must itself give a result' "$W/o"; reg $? "? inside a function written in place needs it to give a result"
printf 'fn big() -> int {\n  let z = 1\n  let f = |a: int, b: int, c: int, d: int, e: int, f: int, g: int, h: int, i: int, j: int, k: int, l: int, m: int, n: int, o: int, p: int| a + z\n  return 0\n}\n' | t put > "$W/o" 2>&1; grep -q 'can be at most 16' "$W/o"; reg $? "a function written in place with 17 values in all is refused"
t check > /dev/null 2>&1; reg $? "none of those refusals damaged the database"

# A number read before a later operand changes its variable, in compiled code too.
ND="$W/num.db"; nt() { "$T" --db "$ND" "$@"; }
printf 'fn chg(mut n: int) -> int {\n  n = n + 100\n  return n\n}\nfn first(a: int, b: int) -> int {\n  return a\n}\nfn both(mut m: int) -> int {\n  return m + chg(m)\n}\nfn main() {\n  var n = 1\n  print(first(n, chg(n)))\n  print(n + chg(n))\n  let t = (n, chg(n))\n  print(t.0)\n  print(both(n))\n  let xs = [[], [1]]\n  print(len(xs + []))\n  print(0x8000000000000000 == -9223372036854775807 - 1)\n  print(min([parse_float("1.5"), 0.5]))\n}\n' | nt put > /dev/null
CAUDLE_RC_CHECK=1 nt build -o "$W/nump" > /dev/null 2>&1; nt warm > /dev/null 2>&1
a=$(nt run --interp --no-warm 2>&1 | tr '\n' ' '); b=$(CAUDLE_RC_CHECK=1 "$W/nump" 2>&1 | tr '\n' ' '); c=$(nt run 2>&1 | tr '\n' ' ')
[ "$a" = "$b" ] && [ "$a" = "$c" ] && [ "$a" = '1 302 201 702 2 true 0.5 ' ] && nt show --all | "$T" --db "$W/num2.db" put > /dev/null 2>&1; reg $? "a number is read before a later operand changes it; [] among list items; the smallest int"

# Tuples named in a `for`, and numbers parsed without faulting.
PD="$W/pair.db"; pt() { "$T" --db "$PD" "$@"; }
printf 'fn total(ts: list[text]) -> result[int] {\n  var n = 0\n  for (i, t) in enumerate(ts) {\n    n += try_int(t)? * (i + 1)\n  }\n  return ok(n)\n}\nfn main() {\n  for (k, v) in entries({"a": 1, "b": 2}) { print(k + str(v)) }\n  for (_, v) in zip([1, 2], ["x", "y"]) { print(v) }\n  match total(["1", "2", "3"]) { ok(n) { print(n) } err(e) { print(e) } }\n  match total(["1", "2x"]) { ok(n) { print(n) } err(e) { print(e) } }\n  match try_float("2.5e1") { ok(x) { print(x) } err(e) { print(e) } }\n}\n' | pt put > /dev/null
CAUDLE_RC_CHECK=1 pt build -o "$W/pairp" > /dev/null 2>&1
a=$(pt run --interp --no-warm 2>&1 | tr '\n' ' '); b=$(CAUDLE_RC_CHECK=1 "$W/pairp" 2>&1 | tr '\n' ' ')
[ "$a" = "$b" ] && [ "$a" = 'a1 b2 x y 14 not a whole number: "2x" 25.0 ' ] && pt show total | grep -q 'for (i, t) in enumerate(ts)' && pt show --all | "$T" --db "$W/pair2.db" put > /dev/null 2>&1; reg $? "for (a, b) in a list of tuples; try_int and try_float"

# A context reached through a `mut` parameter cannot also be used by name in that call.
LD="$W/lend.db"; lt() { "$T" --db "$LD" "$@"; }
printf 'context mut ls: list[list[int]] = []\ncontext fl: float = -2.5\nfn g(mut v: list[int]) {\n  ls = []\n  push(v, 1)\n}\nfn add(mut v: list[int], n: int) {\n  push(v, n)\n}\nfn main() {\n  print(fl)\n  with ls = [[2]] {\n    add(ls[0], 7)\n    print(len(ls[0]))\n    g(ls[0])\n  }\n}\n' | lt put > /dev/null
CAUDLE_RC_CHECK=1 lt build -o "$W/lendp" > /dev/null 2>&1
a=$(lt run --interp --no-warm 2>&1 | grep -v '^  at ' | tr '\n' ' '); b=$(CAUDLE_RC_CHECK=1 "$W/lendp" 2>&1 | grep -v '^  at ' | tr '\n' ' ')
[ "$a" = "$b" ] && echo "$a" | grep -q '^-2.5 2 fault: a context was used by its name while a call was changing it'; reg $? "a context lent to a mut parameter cannot be used by name meanwhile; a negative float default"

# A context whose default is an empty map or list is read, with no `with`, in every mode.
CD="$W/ctx.db"; ct() { "$T" --db "$CD" "$@"; }
printf 'context mut params: map[text, int] = {}\ncontext mut seen: list[text] = []\nfn peek() -> int {\n  return len(params) * 10 + len(seen)\n}\nfn main() {\n  print(peek())\n  with params = {"a": 1}, seen = [] {\n    params["b"] = 2\n    push(seen, "x")\n    print(peek())\n  }\n  print(get(params, "zz", 7))\n}\n' | ct put > /dev/null
ct build -o "$W/ctxp" > /dev/null 2>&1
[ "$(ct run --interp --no-warm | tr '\n' ' ')" = "0 21 7 " ] && [ "$(ct run --no-warm | tr '\n' ' ')" = "0 21 7 " ] && [ "$("$W/ctxp" | tr '\n' ' ')" = "0 21 7 " ]; reg $? "a context defaulting to an empty map or list reads as one in every mode"


# Small syntax points.
printf 'struct S {\n  a: int,\n  b: int // last\n}\nenum E {\n  A,\n  B // last\n}\nfn one() -> int {\n  let _ = 1\n  let _ = "two"\n  return 1\n} // trailing\nfn two() -> int {\n  return 2\n}\n' | t put > "$W/o" 2>&1
[ $? = 0 ] && ! t show two | grep -q trailing; reg $? "comments after a last field and after a closing brace; let _ twice"
printf 'fn cr() -> int {\n  return len("a\\rb") + '"'"'\\r'"'"'\n}\n' | t put > /dev/null 2>&1; t show cr | t put > /dev/null 2>&1; reg $? "the \\r escape reads back"

# `m[k] = f()?` is accepted, reads back, and behaves the same every way.
printf 'fn half(n: int) -> result[int] {\n  if n %% 2 == 1 { return err("odd " + str(n)) }\n  return ok(n / 2)\n}\nfn fill(mut m: map[text, int], n: int) -> result[int] {\n  m["h"] = half(n)?\n  return ok(m["h"])\n}\nfn main() {\n  var m: map[text, int] = {}\n  match fill(m, 8) { Ok(v) { print(v) } Err(e) { print(e) } }\n  match fill(m, 7) { Ok(v) { print(v) } Err(e) { print(e) } }\n  var i = 0\n  let xs = [1]\n  while xs[i] > 0 {\n    i = i + 1\n  }\n}\n' | t put > /dev/null
t check > /dev/null 2>&1 && t warm > /dev/null && [ "$(t run --interp --no-warm 2>/dev/null | tr '\n' ' ')" = "4 odd 7 " ] && [ "$(t run --no-warm 2>/dev/null | tr '\n' ' ')" = "4 odd 7 " ]
reg $? "map assignment with ? is stored, read back and run"

# A fault in a `while` condition names the `while` line, after the body has run.
a=$(t run --interp --no-warm 2>&1 | grep -c 'while xs\[i\] > 0'); b=$(t run --no-warm 2>&1 | grep -c 'while xs\[i\] > 0')
[ "$a" = 1 ] && [ "$b" = 1 ]; reg $? "a fault in a while condition is reported on the while line"

# A definition file changed outside the tool is noticed: no stale compiled code.
printf 'fn answer() -> int {\n  return 41\n}\nfn main() {\n  print(answer())\n}\n' | t put > /dev/null; t warm > /dev/null
f=$(grep -l 'return 41' "$D"/defs/*.cdl); sleep 1; sed -i.bak 's/return 41/return 42/' "$f"; rm -f "$f.bak"
[ "$(t run --no-warm)" = 42 ] && [ "$(t run --interp --no-warm)" = 42 ]; reg $? "an edit made outside the tool is not hidden by old compiled code"

# Scopes as the tool sees them.
SD="$W/scopes.db"; st() { "$T" --db "$SD" "$@"; }
st index | grep -q '^  sort::    (3 definitions)$' && st index geo::sort | grep -q '^  fn biggest(mut shapes: list\[Shape\]) -> Shape$'; reg $? "index shows scopes as a tree, names as written from inside"
[ "$(st find --reaches area | wc -l | tr -d ' ')" = 5 ] && st find --reaches geo::area | grep -q 'fn main()' && st find --in geo --text 'area(' | grep -q 'return ::area(w, h)'; reg $? "find by what is reached and by text"
st show geo:: > "$W/geo.cdl" && [ "$(grep -c '^fn \|^enum ' "$W/geo.cdl")" = 6 ] && st put "$W/geo.cdl" | grep -q '6 definition(s) submitted are the same as stored'; reg $? "a scope shown and put back is unchanged"
cp -R "$SD/defs" "$W/defs.before"
st mv geo::sort:: ranking:: > /dev/null && [ "$(diff -r "$W/defs.before" "$SD/defs" | grep -c '^diff')" = 3 ] && [ "$(st run --interp --no-warm | head -1)" = "lens 4 of 3" ] && st show ranking::biggest | grep -q 'area += len(s)'; reg $? "moving a scope rewrites only the moved definitions"
st show ranking::before | grep -q 'geo::area(a) > geo::area(b)'; reg $? "after the move, names are written as the new scope needs"
st show --all | st put | grep -q '11 definition(s) submitted are the same as stored'; reg $? "everything shown and put back is unchanged after the move"
st mv ranking:: :: 2>&1 | grep -q 'is taken'; reg $? "a scope move that would collide is refused"
st rm ranking:: 2>&1 | grep -q 'still used by: main'; reg $? "removing a scope something uses is refused"
printf 'fn f(a::b: int) -> int {\n  return 1\n}\n' | st put 2>&1 | grep -q "only a definition's name may have"; reg $? "a variable cannot be a path"
printf 'scope Geo\nfn f() -> int {\n  return 1\n}\n' | st put 2>&1 | grep -q 'starts with a lower-case letter'; reg $? "a scope name must be lower case"

# Changes stated as commands: a new parameter threaded through callers, and
# the same text edit in many definitions.
TD="$W/thread.db"; tt() { "$T" --db "$TD" "$@"; }
tt put tests/thread.cdl > /dev/null
tt add-param 'mode: int' percent --from Order.rounding 2>&1 | grep -q 'uses `before` as a value' && tt show percent | grep -q '^fn percent(total: int, p: int) -> int'; reg $? "add-param is refused, whole, when a function gaining it is used as a value"
tt rm before > /dev/null 2>&1; printf 'fn main() {\n  print(rules::total(Order { qty: 3, price: 250, rounding: 1 }))\n  print(report(99))\n}\n' | tt put > /dev/null && tt rm before > /dev/null
tt add-param 'mode: int' percent --from Order.rounding 2>&1 | grep -q 'give --default EXPR'; reg $? "add-param says when main has nothing to pass"
tt add-param 'mode: int' percent --from Order.rounding --default 0 --dry-run | grep -q '4 function(s) gain' && tt show fee | grep -q '^fn fee(total: int) -> int'; reg $? "add-param --dry-run reports and changes nothing"
tt add-param 'mode: int' percent --from Order.rounding --default 0 > "$W/o" && grep -q '1 function(s) pass a value they already have (`o.rounding`)' "$W/o" && grep -q '7 call(s) changed' "$W/o" \
  && tt show rules::total | grep -q 'discount(start, 2, o.rounding) + fee(start, o.rounding)' && tt show main | grep -q 'report(99, 0)' && [ "$(tt run --interp --no-warm | head -1)" = 734 ] && tt check > /dev/null; reg $? "add-param threads a parameter up to where the value is"
tt add-param 'mode: text' fee 2>&1 | grep -q 'already has a parameter called'; reg $? "add-param refuses a name already taken"
tt replace 'total * p / 100' '(total * p + mode) / 100' --dry-run | grep -q 'dry run' && tt replace 'total * p / 100' '(total * p + mode * 50) / 100' | grep -q '1 line(s) in 1 definition' && [ "$(tt run --interp --no-warm | head -1)" = 732 ]; reg $? "replace edits text in place and the result is checked"
tt replace 'mode * 50' 'nope * 50' 2>&1 | grep -q 'nothing was changed' && [ "$(tt run --no-warm | head -1)" = 732 ]; reg $? "a replace that does not check changes nothing"

# Contexts refused where they make no sense.
CD="$W/context.db"; ct() { "$T" --db "$CD" "$@"; }
printf 'fn f() -> int {\n  with nothere = 1 {\n    return 1\n  }\n}\n' | ct put 2>&1 | grep -q 'there is no context named `nothere`'; reg $? "with on something that is not a context is refused"
printf 'context c: int = len("ab")\n' | ct put 2>&1 | grep -q 'must be a literal'; reg $? "a context default must be a literal"
printf 'fn f() -> int {\n  with rounding = "x" {\n    return 1\n  }\n}\n' | ct put 2>&1 | grep -q 'the value for `rounding` must be int'; reg $? "with checks the type of the value"
printf 'context rounding: text = "x"\n' | ct put 2>&1 | grep -q 'error in fn `percent` (stored'; reg $? "changing a context type rechecks its readers"
ct rm rounding 2>&1 | grep -q 'still used by'; reg $? "a context in use cannot be removed"
ct find --reaches rounding | grep -q 'fn pricing::fee'; reg $? "find --reaches a context lists everything that depends on it"

# Tests are definitions; a write reruns only those it could affect.
XD="$W/tests.db"; xt() { "$T" --db "$XD" "$@"; }
cat > "$W/tests.cdl" <<'XEOF'
struct Order { qty: int, price: int }
context rounding: int = 0
fn percent(total: int, p: int) -> int {
  if rounding == 1 { return (total * p + 50) / 100 }
  return total * p / 100
}
fn fee(total: int) -> int {
  return 5 + percent(total, 3)
}
fn label(o: Order) -> text {
  if o.qty > 100 { return "bulk " + str(o.qty) }
  return "x" + str(o.qty)
}
fn total(o: Order) -> int {
  return o.qty * o.price
}
fn main() {
  print(fee(100))
}
test percent_rounds { expect percent(150, 3) == 4 }
test fee_adds_five { expect fee(150) == 9 }
test label_small {
  let o = Order { qty: 3, price: 2 }
  expect label(o) == "x3"
  expect total(o) == 6
}
test off_the_end {
  let xs = [1, 2]
  expect xs[5] == 0
}
test wrong { expect label(Order { qty: 200, price: 1 }) == "bulk" }
XEOF
xt put "$W/tests.cdl" > "$W/o"; grep -q 'tests: 0 unaffected, 5 rerun in .* ms: 3 pass, 2 FAIL' "$W/o" && grep -q 'FAIL off_the_end: list index 5 is out of range' "$W/o" && grep -q 'left:  "bulk 200"' "$W/o"; reg $? "a write runs new tests and reports failures with both sides of the comparison"
printf 'fn total(o: Order) -> int {\n  return o.qty * o.price + 0\n}\n' | xt put | grep -q 'tests: 4 unaffected.*, 1 rerun in .* ms: 1 pass'; reg $? "a change reruns only the test that ran the changed function"
printf 'fn label(o: Order) -> text {\n  if o.qty > 100 { return "bulk" }\n  return "x" + str(o.qty)\n}\n' | xt put > "$W/o"; grep -q 'tests: 3 unaffected.*, 2 rerun in .* ms: 2 pass' "$W/o" && grep -q 'still failing off_the_end' "$W/o"; reg $? "a fix turns a failing test green and names what still fails"
printf 'fn main() {\n  print(fee(200))\n}\n' | xt put | grep -q 'tests: 5 unaffected'; reg $? "a change nothing tests reruns nothing"
printf 'context rounding: int = 1\n' | xt put | grep -q '2 rerun in .* ms: 0 pass, 2 FAIL'; reg $? "changing a context reruns the tests that read it"
printf 'context rounding: int = 0\n' | xt put > /dev/null; xt mv percent pct | grep -q 'tests: 5 unaffected'; reg $? "a rename reruns nothing"
xt show total > "$W/total.cdl"; printf 'fn total(o: Order) -> int {\n  return o.qty * o.price * 1\n}\n' | xt put | grep -q '1 rerun' && xt put "$W/total.cdl" | grep -q 'tests: 5 unaffected'; reg $? "putting a change back finds the earlier results and runs nothing"
xt test > "$W/o" 2>&1; [ $? = 1 ] && grep -q 'tests are failing' "$W/o"; reg $? "caudle test exits non-zero while a test fails"
xt test --all 2>&1 | grep -q '0 unaffected, 5 rerun'; reg $? "caudle test --all reruns everything"
printf 'fn f() -> int {\n  expect 1 == 1\n  return 1\n}\n' | xt put 2>&1 | grep -q 'belongs in a test'; reg $? "expect outside a test is refused"
[ "$(xt run --no-warm)" = 11 ] && xt build -o "$W/tprog" > /dev/null && [ "$("$W/tprog")" = 11 ]; reg $? "tests are no part of the program that runs or is built"
xt show --all | xt put | grep -q 'submitted are the same as stored'; reg $? "tests read back from their shown form"

# Runs and background compiles overlapping writes: a program is either the
# old one or the new one, never a mixture, and compiled code is never stale.
RD="$W/overlap.db"; rr() { "$T" --db "$RD" "$@"; }
printf 'fn part(a: int) -> int {\n  return a + 1\n}\nfn main() {\n  print(part(1))\n}\n' > "$W/v1.cdl"
printf 'fn part(a: int, b: int) -> int {\n  return a + b + 10\n}\nfn main() {\n  print(part(1, 2))\n}\n' > "$W/v2.cdl"
rr put "$W/v1.cdl" > /dev/null
( i=0; while [ $i -lt 30 ]; do rr put "$W/v2.cdl" > /dev/null 2>&1; rr put "$W/v1.cdl" > /dev/null 2>&1; i=$((i + 1)); done ) &
writer=$!
bad=0; i=0
while [ $i -lt 60 ]; do
  out=$(rr run 2>&1)
  case "$out" in 2|13) ;; *) bad=$((bad + 1)); echo "  unexpected: $out" ;; esac
  i=$((i + 1))
done
wait $writer
sleep 1; rr warm > /dev/null 2>&1
[ $bad = 0 ] && [ "$(rr run --no-warm)" = 2 ] && [ "$(rr run --interp --no-warm)" = 2 ]; reg $? "runs overlapping writes see one whole program or the other"

# A pipeline from the database back into it must not wait on itself.
( i=0; while [ $i -lt 40 ]; do t show --all | t put > /dev/null 2>&1; i=$((i + 1)); done; echo finished > "$W/piped" ) &
i=0; while [ $i -lt 60 ] && [ ! -f "$W/piped" ]; do sleep 1; i=$((i + 1)); done
[ -f "$W/piped" ]; reg $? "show piped into put never deadlocks"

# Found by developers working in a large program.
ID="$W/iface.db"; it() { "$T" --db "$ID" "$@"; }
printf 'struct s::K { a: int }\nfn s::mk(n: int) -> K {\n  print("making " + str(n))\n  return K { a: n }\n}\nfn s::user() -> int {\n  return mk(1).a\n}\ntest s::made { expect mk(5).a == 6 }\n' | it put > "$W/o"
grep -q 'left:  5' "$W/o" && [ "$(grep -c 'making 5' "$W/o")" = 1 ] && grep -q 'printed before failing' "$W/o"; reg $? "a failing test shows what it printed, apart from why it failed, with each side evaluated once"
printf 'fn s::mk(n: int) -> K {\n  print("making " + str(n))\n  return K { a: n + 1 }\n}\n' | it put > "$W/o"; grep -q 'interface unchanged' "$W/o" && ! grep -q rechecked "$W/o"; reg $? "a body edit in a scope is not taken for an interface change"
it show s::mk | it put > "$W/o"; grep -q 'same as stored' "$W/o" && ! grep -q 'rechecked\|rerun' "$W/o"; reg $? "putting back what show printed rechecks and reruns nothing"
it test --list | grep -q '^pass    s::made$'; reg $? "test --list says where each test stands"
it find --makes s::K | grep -q '3 | return K { a: n + 1 }'; reg $? "find --makes lists where a struct is constructed"
it replace '  return K { a: n + 1 }' '  let m = n + 1
  return K { a: m }' --dry-run > "$W/o"; grep -q '+ let m = n + 1' "$W/o" && grep -q '+ return K { a: m }' "$W/o"; reg $? "replace shows every line that goes and comes"
printf 'fn table() -> list[(text, int)] {\n  return [("alpha alpha alpha alpha alpha", 1), ("beta beta beta beta beta beta", 2), ("gamma gamma gamma gamma gamma", 3)]\n}\n' | it put > /dev/null && [ "$(it show table | wc -l | tr -d ' ')" = 7 ] && it show table | it put | grep -q 'same as stored'; reg $? "a long list is shown one item to a line and reads back"

# Habits from other languages, and what the second round of developers hit.
HD="$W/habits.db"; hb() { "$T" --db "$HD" "$@"; }
printf 'fn half(n: int) -> int {\n  return n // 2\n}\n' | hb put 2>&1 | grep -q 'whole-number division is written'; reg $? "a Python floor division is not silently taken for a comment"
printf 'fn half(n: int) -> int {\n  return n / 2 // rounds down\n}\n' | hb put > /dev/null 2>&1; reg $? "a real trailing comment is still accepted"
printf 'fn last(xs: list[int]) -> int {\n  return xs[-1]\n}\n' | hb put 2>&1 | grep -q 'cannot be negative'; reg $? "a negative literal index is refused when written"
printf 'fn f(a: bool, b: bool) -> bool {\n  return a and not b\n}\n' | hb put 2>&1 | grep -q '`and` is written `&&`'; reg $? "and/or/not are explained"
printf 'fn f(t: text) -> list[text] {\n  return t.split(" ")\n}\n' | hb put 2>&1 | grep -q 'values have no methods'; reg $? "a method call is explained"
printf 'fn num(t: text) -> result[int] {\n  if !is_digits(t) { return err("not a number: " + t) }\n  return ok(parse_int(t))\n}\nscope lex\nfn a() -> text {\n  return pad_right("ab", 5, ".") + "\\x01\\0|"\n}\nfn b() -> int {\n  return 1\n}\ntest lex::good { expect num("12")? == 12 }\ntest bad { expect num("x")? == 12 }\nscope\nfn main() {\n  print(lex::a())\n  print(len(read_all()))\n}\n' | hb put > "$W/o" 2>&1
grep -q 'FAIL lex::bad: `?` met an error: not a number: x' "$W/o" && grep -q 'reran: lex::bad, lex::good' "$W/o"; reg $? "? in a test fails the test with the error, and the tests rerun are named"
[ "$(printf 'ab\r\ncd' | hb run --interp --no-warm | od -An -tx1 | tr -d ' \n')" = "61622e2e2e01007c0a360a" ] && hb show lex::a | hb put | grep -q 'same as stored'; reg $? "read_all keeps every byte; pad_right and the new escapes work and read back"
hb mv lex::a lex::b util:: | grep -q 'moved 2 definition(s) into `util`' && hb mv util::a util::render | grep -q '1 definition(s) that use it'; reg $? "several definitions move into a scope at once, and a rename says how many users it has"
hb test --help | grep -q 'every test: pass, FAIL or pending'; reg $? "a command explains itself with --help"
( mkdir "$W/nodb" && cd "$W/nodb" && "$T" --version > /dev/null 2>&1; [ -z "$(ls)" ] ); reg $? "an unknown command creates nothing"

# From the second round.
VD="$W/round2.db"; r2() { "$T" --db "$VD" "$@"; }
printf 'fn f(xs: list[int]) -> int {\n  if len(xs) == 0 { return 0 }\n  return xs[5]\n}\n\ntest t {\n  expect f([1]) == 1\n}\n' | r2 put | grep -q 'line 5 of `caudle show f`: return xs\[5\]'; reg $? "a test that faults during a write is reported at the right line"
printf 'context a: int = 0\ncontext b: int = 0\nfn g() -> int {\n  with a = 3, b = bit_xor(6, 3) {\n    return a * 10 + b + shift_left(1, 4) + bit_and(12, 10) + shift_right(-8, 1) + bit_or(1, 2)\n  }\n}\nfn main() {\n  print(g())\n  print(a + b)\n}\n' | r2 put > /dev/null
[ "$(r2 run --interp --no-warm | tr '\n' ' ')" = "58 0 " ] && r2 warm > /dev/null && [ "$(r2 run --no-warm | head -1)" = 58 ] && r2 show g | r2 put | grep -q 'same as stored'; reg $? "several contexts in one with; bit operations"
printf 'test many {\n  expect q(1) == 1\n  expect q(2) == 1\n  expect q(3) == 1\n  expect q(4) == 1\n  expect q(5) == 1\n  expect q(6) == 1\n  expect q(7) == 1\n  expect q(8) == 1\n}\n' | r2 put > "$W/o" 2>&1; grep -q 'and 2 more error(s)' "$W/o" && grep -q 'put a stub of the function in the same write' "$W/o"; reg $? "errors left out are counted, and a test written first is told how"
printf 'fn one() -> int {\n  return 1\n}\n' > "$W/fa.cdl"; printf 'fn two() -> int {\n  return nope\n}\n' > "$W/fb.cdl"; r2 put "$W/fa.cdl" "$W/fb.cdl" 2>&1 | grep -q 'fb.cdl line 2: unknown variable'; reg $? "with several files an error names the file and its line"

# Found by a tester trying to break the structural commands and tests.
AD="$W/adv"; mkdir "$AD"; av() { db=$1; shift; "$T" --db "$AD/$db.db" "$@"; }
printf 'context zone: text = "UTC"\nfn g(t: int) -> text { return str(t) }\nfn f(t: int) -> text { return g(t) + " " + zone }\nfn main() { with zone = "EST" { print(f(1)) } }\n' | av b1 put > /dev/null
av b1 add-param 'zone: text' g --default '"PST"' 2>&1 | grep -q 'would hide there' && [ "$(av b1 run --interp --no-warm)" = "1 EST" ]; reg $? "add-param refuses a name that would hide a context a function on the way reads"
printf 'fn foo(n: int) -> int { return n + 1 }\nfn bar(n: int) -> int { return n * 100 }\nfn main() { print(foo(1)); print(bar(1)) }\n' | av b2 put > /dev/null
av b2 replace 'fn foo' 'fn bar' 2>&1 | grep -q 'edits definitions in place' && av b2 replace 'n + 1' 'n + 1 }  fn evil() -> int { return 9' 2>&1 | grep -q 'nothing was changed' && [ "$(av b2 run --interp --no-warm | tr '\n' ' ')" = "2 100 " ]; reg $? "replace cannot rename, overwrite or create a definition"
echo 'fn f() -> int { return 1 }' | av b3 put > /dev/null; av b3 rm f f > /dev/null 2>&1; reg $? "rm of a name given twice does not crash"
printf 'fn a::x() -> int { return 1 }\n' | av b3 put > /dev/null; av b3 rm a 2>&1 | grep -q 'write `a::`' && av b3 ls | grep -q 'a::x'; reg $? "rm of a bare scope name asks for the scope to be written as one"
printf 'fn spin() -> int {\n  var i = 0\n  while i >= 0 { i = i + 0 }\n  return i\n}\ntest a_loop { expect spin() == 0 }\n' | av b4 put > /dev/null
printf 'test b_fail { expect 1 == 2 }\n' | av b4 put | grep -q '1 FAIL, 1 pending' && av b4 test --list | grep -q '^FAIL    b_fail'; reg $? "a test that loops does not keep other tests from running on later writes"
printf 'context zone: text = "UTC"\nstruct P { x: int }\nfn mk(zone: text) -> P { return P { x: len(zone) } }\nfn main() { print(mk("ABCD").x) }\n' | av b5 put > /dev/null
av b5 add-field P 'z: text' --default 'zone' 2>&1 | grep -q 'would mean the variable'; reg $? "a default that a local variable would capture is refused"
printf 'context zone: text = "UTC"\nfn h(zone: text) -> int {\n  with zone = "X" { return 1 }\n}\n' | av b6 put 2>&1 | grep -q 'here is a variable'; reg $? "with on a name that is a variable there is refused"

# From the third round.
KD="$W/round3.db"; r3() { "$T" --db "$KD" "$@"; }
printf 'fn f(n: int) -> int {\n  // why: doubles\n  let unused = 3\n  let m = n * 2 // twice n\n  if m > 3 {\n    // big\n    return m\n  }\n  return 0\n  // never\n}\ntest t {\n  // 2 doubled is 4\n  expect f(2) == 4\n  expect trim_right("  a  ") + trim_left("  b ") == "  ab "\n}\nfn main() {\n  print(f(5))\n}\n' | r3 put > "$W/o"
grep -q 'note: in `f`, line 3: `unused` is set but never used' "$W/o" && [ "$(r3 show f t | grep -c '//')" = 5 ] && r3 show --all | r3 put | grep -q '3 definition(s) submitted are the same' && [ "$(r3 run --interp --no-warm)" = 10 ] && r3 warm > /dev/null && [ "$(r3 run --no-warm)" = 10 ]; reg $? "comments inside bodies are kept and read back; an unused variable is noted"
printf 'fn leaf(n: int, cur: text) -> text {\n  return str(n)\n}\nfn mid(n: int, cur: text) -> text {\n  return leaf(n, cur) + leaf(n + 1, cur)\n}\nfn walk(n: int, cur: text) -> int {\n  if n == 0 { return 0 }\n  return 1 + walk(n - 1, cur)\n}\nfn main() {\n  print(mid(1, "GBP"))\n  print(walk(3, "x"))\n}\n' | r3 put > /dev/null
r3 rm-param mid cur 2>&1 | grep -q 'still uses `cur`' && r3 rm-param leaf cur | grep -q '2 call(s) no longer pass it' && r3 rm-param mid cur > /dev/null && r3 rm-param walk cur > /dev/null && [ "$(r3 run --interp --no-warm | tr '\n' ' ')" = "12 3 " ]; reg $? "rm-param removes a parameter and its argument everywhere, and refuses while it is used"
r3 mv mid middle --dry-run | grep -q '1 definition(s) use it' && r3 show mid > /dev/null; reg $? "mv --dry-run says who uses a name and changes nothing"
r3 test --uncovered | grep -q 'of 4 function(s) are not called by any passing test'; reg $? "test --uncovered lists functions no passing test ran"
r3 find --text walk | grep -q '5 | return 1 + walk(n - 1)' && ! r3 find --text walk | grep -q '1 | fn walk'; reg $? "find --text searches bodies, not first lines"
[ "$(r3 index f leaf 2> /dev/null | wc -l | tr -d ' ')" != 0 ] || r3 index nosuch 2>&1 | grep -q 'no scope'; reg $? "index takes several scopes"

# Found by the third round's tester.
YD="$W/adv3"; mkdir "$YD"; a3() { db=$1; shift; "$T" --db "$YD/$db.db" "$@"; }
printf 'context kx: int = 3\nfn g(x: int) -> int {\n  return x + kx\n}\nfn main() {\n  print(g(1))\n}\n' | a3 1 put > /dev/null
a3 1 add-param 'kx: int' g --default 0 2>&1 | grep -q 'would hide there' && [ "$(a3 1 run --interp --no-warm)" = 4 ]; reg $? "add-param refuses a name that hides a context in the function named"
printf 'struct P { a: int }\nfn mk() -> P { return P { a: 1 } }\nfn leaf(x: int) -> int {\n  return x\n}\nfn main() {\n  print(leaf(2))\n}\n' | a3 2 put > /dev/null
a3 2 add-param 'q: int' leaf --default 'leaf(1)' 2>&1 | grep -q 'is gaining the parameter' && a3 2 add-field P 'c: list[P]' --default '[P{a:2}]' 2>&1 | grep -q 'would itself need the new field'; reg $? "a default that needs what is being added is refused, not a crash"
printf 'fn forever() -> int {\n  var i = 0\n  while true { i += 1 }\n  return i\n}\ntest inf { expect forever() == 1 }\ntest fast { expect 1 == 1 }\n' | a3 3 put | grep -q 'tests: 0 unaffected, 1 rerun in .* ms: 1 pass, 1 pending'; reg $? "a test that loops is pending, and a quick test in the same write still runs"
printf 'fn main(q: int) {\n  print(q)\n}\n' | a3 4 put 2>&1 | grep -q 'takes no parameters'; reg $? "a main that could not be run is refused when written"
printf 'fn main() {\n  for l in input() { print(pow(parse_float(l), 0.5)) }\n}\n' | a3 5 put > /dev/null; a3 5 build -o "$YD/p5" > /dev/null
[ "$(echo 5e-301 | a3 5 run --interp --no-warm)" = "$(echo 5e-301 | "$YD/p5")" ]; reg $? "pow gives the same answer built as interpreted"
printf 'fn f() -> int {\n  return 1\n}\ntest t { expect f() == 1 }\n' | a3 7 put > /dev/null; printf 'fn f() -> int {\n  return 2\n}\n' | a3 7 put > /dev/null
printf 'fn f() -> int {\n  return 1\n}\n' | a3 7 put | grep -q 't is passing again' && cp -R "$YD/7.db" "$YD/8.db" && a3 8 test --list | grep -q '^pass    t'; reg $? "a result restored by putting code back is announced; a copied database keeps its results"
a3 7 mv f f 2>&1 | grep -q 'already called that' && a3 7 replace x x 2>&1 | grep -q 'nothing to replace'; reg $? "no-op renames and replacements are refused"

# Two functions with the same text in different scopes are compiled apart.
printf 'fn a::twice(x: int) -> int {\n  return x * 2\n}\nfn b::twice(x: int) -> int {\n  return x * 2\n}\nfn main() {\n  print(a::twice(2) + b::twice(3))\n}\n' | "$T" --db "$W/twins.db" put > /dev/null
"$T" --db "$W/twins.db" warm > "$W/o" 2>&1 && "$T" --db "$W/twins.db" run --no-warm --stats 2> "$W/e" | grep -q '^10$' && grep -q '3 compiled, 0 interpreted' "$W/e"; reg $? "identical functions in different scopes both compile and link"

# Small things a developer trips on.
UD="$W/ux.db"; ux() { "$T" --db "$UD" "$@"; }
printf 'struct Doc { text: text, list: list[int] }\nfn first(d: Doc) -> int {\n  let map = {"a": 1}\n  let text = d.text\n  return d.list[0] + map["a"] + len(text)\n}\nfn main() {\n  print(first(Doc { text: "ab", list: [5] }))\n}\n' | ux put > /dev/null && [ "$(ux run --interp --no-warm)" = 8 ]; reg $? "text, list and map can be the names of variables and fields"
printf 'fn cfg::get(key: text) -> text {\n  return key\n}\n' | ux put | grep -q 'note: `cfg::get` now takes the place of the built-in `get` in `cfg`'; reg $? "a write says when a new function takes a built-in's place"
printf 'fn cfg::size(m: map[text, int]) -> int {\n  return get(m, "a", 0)\n}\n' | ux put 2>&1 | grep -q 'write `@get(...)` to call the built-in'; reg $? "a call that hits the definition by mistake is explained"
ux add-field Doc 'pages: int' 2>&1 | grep -q 'give --default EXPR' && ux add-field Doc 'pages: int' --default 1 | grep -q '1 place(s) that make one' && ux show main | grep -q 'pages: 1' && [ "$(ux run --interp --no-warm)" = 8 ]; reg $? "add-field updates the struct and every place one is made"

# Recursion that is too deep is a fault, with earlier output kept, and a
# release build has the same room as `caudle run`.
printf 'fn deep(n: int) -> int {\n  if n == 0 { return 0 }\n  let below = deep(n - 1)\n  return below + 1\n}\nfn main() {\n  print("before")\n  print(deep(parse_int(input()[0])))\n}\n' | t put > /dev/null
echo 50000000 | t run --interp --no-warm > "$W/o" 2>&1; grep -q '^before$' "$W/o" && grep -q 'fault: recursion is too deep' "$W/o"; reg $? "interpreted recursion that is too deep faults and keeps its output"
t warm > /dev/null; echo 50000000 | t run --no-warm > "$W/o" 2>&1; # (A C compiler may make a loop of this recursion; then the answer is right.)
grep -q '^before$' "$W/o" && grep -q 'fault: recursion is too deep\|^50000000$' "$W/o"; r=$?; [ $r = 0 ] || { echo "  got: $(head -c 400 "$W/o")"; }; reg $r "compiled recursion that is too deep faults and keeps its output"
t build -o "$W/deep" > /dev/null && [ "$(echo 1000000 | "$W/deep" | tail -1)" = 1000000 ]; reg $? "a release build recurses a million deep"
t run --mix 2 > "$W/o" 2>&1; grep -q 'does not take' "$W/o"; reg $? "an unknown run flag is refused"

# Definitions refer to each other by id, so a rename changes one file: the one
# holding the name. Its users' files stay byte for byte the same.
D="$W/ids.db"; t put tests/orderbook.cdl > /dev/null
order=$(grep -l '^struct Order' "$D"/defs/*.cdl); before=$(cat $(ls "$D"/defs/*.cdl | grep -v "$order") | cksum)
t mv Order RestingOrder > "$W/o"; after=$(cat $(ls "$D"/defs/*.cdl | grep -v "$order") | cksum)
[ "$before" = "$after" ] && grep -q 'one file was rewritten' "$W/o" && t show place | grep -q 'RestingOrder' && t check > /dev/null
reg $? "a rename rewrites only the renamed definition"
rm "$D/index"; t check > /dev/null 2>&1 && t run --interp --no-warm < tests/orderbook/t3_small.in | cmp -s - tests/orderbook/t3_small.out
reg $? "the index is rebuilt from files that refer by id"
# Whatever is stored must read back: checked on every write, for every program here.
for f in semantics features enums wide fnvals; do "$T" --db "$W/$f.db" show --all | "$T" --db "$W/rt-$f.db" put > /dev/null 2>&1 || { echo "FAIL $f does not read back"; fail=1; }; done
echo "ok   every test program reads back from its shown form"

# Crash safety. A write killed before its journal is in place changes nothing;
# one killed after that point is finished by the next command, whatever it is.
D="$W/crash.db"
"$T" --db "$D" put tests/semantics.cdl > /dev/null
before=$(cat "$D"/defs/* "$D/index" | cksum)
"$T" --db "$D" show --all | sed 's/a \* 100 + b \* 10 + c/a * 1000 + b * 10 + c/; s/push(log, v)/push(log, v + 0)/' > "$W/edit.cdl"
CAUDLE_CRASH=before_journal "$T" --db "$D" put "$W/edit.cdl" > /dev/null 2>&1
[ "$before" = "$(cat "$D"/defs/* "$D/index" | cksum)" ] && "$T" --db "$D" check > /dev/null \
  && echo "ok   crash before the journal changes nothing" || { echo "FAIL crash before journal"; fail=1; }
"$T" --db "$W/whole.db" put tests/semantics.cdl > /dev/null
"$T" --db "$W/whole.db" put "$W/edit.cdl" > /dev/null
want=$(cat "$W"/whole.db/defs/* "$W/whole.db/index" | cksum)
for point in after_journal mid_apply; do
  rm -rf "$D"; "$T" --db "$D" put tests/semantics.cdl > /dev/null
  CAUDLE_CRASH=$point "$T" --db "$D" put "$W/edit.cdl" > /dev/null 2>&1
  [ -f "$D/journal" ] || { echo "FAIL no journal left after crash at $point"; fail=1; }
  "$T" --db "$D" ls > /dev/null
  [ ! -f "$D/journal" ] && [ "$want" = "$(cat "$D"/defs/* "$D/index" | cksum)" ] && "$T" --db "$D" check > /dev/null \
    && echo "ok   crash at $point is finished by the next command" || { echo "FAIL recovery after $point"; fail=1; }
done
# The index is derived: deleting it loses nothing.
rm "$D/index"; "$T" --db "$D" ls > /dev/null
[ "$want" = "$(cat "$D"/defs/* "$D/index" | cksum)" ] && echo "ok   index is rebuilt from defs/" || { echo "FAIL index rebuild"; fail=1; }
# Twenty writers at once: every write lands and the database still checks.
D="$W/race.db"; "$T" --db "$D" put tests/semantics.cdl > /dev/null
for i in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20; do
  printf 'fn extra%s(n: int) -> int {\n  return three(n, %s, n)\n}\n' $i $i | "$T" --db "$D" put > /dev/null &
done
wait
[ "$("$T" --db "$D" ls extra | wc -l | tr -d ' ')" = 20 ] && "$T" --db "$D" check > /dev/null \
  && echo "ok   concurrent writers all land" || { echo "FAIL concurrent writers"; fail=1; }

rm -rf "$W"
# The two large programs written against the language still load, with
# their own tests passing.
for big in quiver depot; do
  out=$("$T" --db "$W/big_$big.db" put "eval/$big/built/$big.cdl" 2>&1)
  echo "$out" | grep -q '^checked ' && ! echo "$out" | grep -q 'FAIL\|^error\|^syntax'; reg $? "the $big program loads and passes its tests"
done

# Round four.
# (A plain `run` just before may still be compiling in the background, into
# the directory being removed: wait for it and remove again.)
r4() { rm -rf "$W/r4.db" 2> /dev/null || { sleep 1; rm -rf "$W/r4.db"; }; printf '%b' "$1" | "$T" --db "$W/r4.db" put 2>&1; }
r4 'fn helper(x: int) -> int { return x + 1 }\nfn s::helper(x: int) -> int { return x * 100 }\nfn s::f(x: int) -> int { return ::helper(x) }\nfn main() { print(s::f(1)) }\n' > /dev/null
"$T" --db "$W/r4.db" show s::f --stored | "$T" --db "$W/r4.db" put > /dev/null; [ "$("$T" --db "$W/r4.db" run --interp --no-warm)" = 2 ]; reg $? "the stored form keeps a name written from the top"
r4 'fn none() -> int { return 1 }\nfn main() { print(value_or(find_first([1], |x| x > 0), 0) + none()) }\n' > /dev/null
"$T" --db "$W/r4.db" check 2>&1 | grep -q '^ok: all' && [ "$("$T" --db "$W/r4.db" run --interp --no-warm)" = 2 ]; reg $? "a function called none does not change what none means as a value"
r4 'fn f(x: int) -> option[int] {\n  if x > 100 { return none }\n  return some(x)\n}\nfn s::none() -> int { return 7 }\nfn main() { print(value_or(f(1), -9)) }\n' > /dev/null
"$T" --db "$W/r4.db" mv f s:: > /dev/null && "$T" --db "$W/r4.db" show s::f | "$T" --db "$W/r4.db" put | grep -q '^checked'; reg $? "a moved definition that uses none reads back"
r4 'struct Cfg { tag: text, n: int }\nfn helper(x: int) -> int { return x + 1 }\nfn user2(c: Cfg, d: Cfg) -> int {\n  let g = |c: Cfg| helper(c.n)\n  return g(d)\n}\nfn main() { print(user2(Cfg { tag: "a", n: 1 }, Cfg { tag: "b", n: 5 })) }\n' > /dev/null
"$T" --db "$W/r4.db" add-param 'tag: text' helper --from Cfg.tag 2>&1 | grep -q 'would be passed there instead'; reg $? "add-param refuses where an in-place function's parameter would be passed"
r4 'fn g(a: int, b: int) -> int { return a }\nfn main() {\n  let z = 0\n  print(g(1, 5 / z))\n}\n' > /dev/null
"$T" --db "$W/r4.db" rm-param g b 2>&1 | grep -q 'would then not happen'; reg $? "rm-param refuses to drop an argument that could stop the program"
r4 'fn std::first(xs: list[int]) -> int { return 1 }\n' | grep -q 'cannot be changed'; reg $? "put refuses a definition in std"
r4 'fn dbl(x: int) -> int { return x * 2 }\nfn main() { print(dbl(1)) }\n' > /dev/null
"$T" --db "$W/r4.db" mv dbl std::dbl 2>&1 | grep -q 'cannot be changed' && "$T" --db "$W/r4.db" rm std::first 2>&1 | grep -q 'cannot be changed'; reg $? "mv and rm refuse to change std"
r4 'fn nada() { }\nfn main() {\n  let ys = map([1], |x| nada())\n  print(len(ys))\n}\n' | grep -q 'gives nothing'; reg $? "a type parameter cannot be nothing"
out=$(r4 'test a { expect "b" < "a" }\ntest b { expect [big(10) * big(10)] == [big(99)] }\ntest c { expect [1] != [1] }\ntest d { expect (chr(200) + "x", 0.0 / 0.0) == ("", 1.0) }\ntest e { expect repeat(7, 1000) == [] }\ntest f { exit(0)\n expect false }\nfn main() { }\n')
echo "$out" | grep -q 'left:  "b"' && echo "$out" | grep -q 'left:  \[100\]' && echo "$out" | grep -q 'right: \[1\]' && printf '%s\n' "$out" | grep -q 'xc8x", nan)' && [ "$(echo "$out" | grep -o '\.\.\.' | wc -l)" -le 2 ] && echo "$out" | grep -q 'FAIL f: the test called `exit`'; reg $? "a failed expect shows texts in order, bigs, bytes, nan, one cut; exit fails a test"
r4 'fn main() {\n  print(round_to(1.0, -400))\n  print(round_to(0.0 / 0.0, 2))\n}\n' > /dev/null; [ "$("$T" --db "$W/r4.db" run --interp --no-warm | tr '\n' ' ')" = "0.0 nan " ]; reg $? "round_to at the edges"
python3 -c "print('fn f(x: int) -> int {\n  var r = 0\n  match x {' + ' '.join('%d { r = %d }' % (i, 2*i) for i in range(3000)) + ' else { r = -1 } }\n  return r\n}\nfn main() { print(f(2999)) }')" > "$W/deep.cdl"
rm -rf "$W/r4.db"; "$T" --db "$W/r4.db" put "$W/deep.cdl" > /dev/null && "$T" --db "$W/r4.db" warm > /dev/null && [ "$(ls -l "$W"/r4.db/c/*.c 2>/dev/null | awk '{s+=$5} END {print (s < 20000000) ? "small" : "big"}')" != big ] && [ "$("$T" --db "$W/r4.db" run)" = 5998 ]; reg $? "a 3000-arm match compiles to C of a sensible size"

r4 'scope old\nfn twice(n: int) -> int { return n * 2 }\nscope\nfn main() { print(old::twice(4)) }\n' > /dev/null
"$T" --db "$W/r4.db" mv old:: new:: --dry-run | grep -q '`old::twice` would become `new::twice`' && "$T" --db "$W/r4.db" mv old::twice :: --dry-run | grep -q 'would become `twice`' && "$T" --db "$W/r4.db" mv old::twice :: | grep -q 'into the top level: twice'; reg $? "mv --dry-run for scopes says the new names"
r4 'fn expect(n: int) -> result { return ok() }\nfn check() -> result {\n  expect(2)?\n  return ok()\n}\nfn main() { }\n' | grep -q 'not a call of a function called `expect`'; reg $? "a function called expect: the message says why the line is refused"
r4 'fn ready() -> bool { return true }\nfn main() { print(ready()) }\n' > /dev/null
printf 'fn ready() -> result { return ok() }\n' | "$T" --db "$W/r4.db" put 2>&1 | grep -q '`print` does not accept (result)'; reg $? "a refused built-in is named as written"

r4 'enum E { A(n: int), B }\nfn f(e: E) -> int {\n  let v = match e {\n    A(n) { for i in range(0, n) { print(i) }\n n }\n    B { 0 }\n  }\n  return v\n}\nfn main() { print(f(E.B)) }\n' | grep -q 'may be `let` lines and calls, not `for`'; reg $? "a loop before an arm's value is refused with the way out"
r4 'enum E { A(n: int), B }\nfn f(e: E) -> int {\n  let v = match e {\n    A(n) { n + 1\n n }\n    B { 0 }\n  }\n  return v\n}\nfn main() { print(f(E.B)) }\n' | grep -q 'the last line is the value'; reg $? "a stray value before an arm's value is refused"

# Round five.
r4 'fn helper(n: int) -> int { return n + 1 }\nfn a::helper(n: int) -> int { return n + 100 }\ncontext zone: text = "TOP"\ncontext a::zone: text = "A"\nfn a::deep(n: int) -> int {\n  let f = |helper: int| helper * 2\n  for helper in 0..1 { print(helper) }\n  return f(n) + helper(n)\n}\nfn a::f() -> text {\n  let g = |zone: text| zone + "!"\n  return g("x") + zone\n}\nfn main() {\n  print(a::deep(2))\n  print(a::f())\n}\n' > /dev/null
[ "$("$T" --db "$W/r4.db" run --interp --no-warm | tr '\n' ' ')" = "0 106 x!A " ] && "$T" --db "$W/r4.db" show --all | "$T" --db "$W/r5.db" put > /dev/null && [ "$("$T" --db "$W/r5.db" run --interp --no-warm | tr '\n' ' ')" = "0 106 x!A " ]; reg $? "a variable hides a definition only where it is in scope"
rm -rf "$W/r5.db"
r4 'fn other(n: int) -> text { return "other" }\nfn fmt(t: int) -> text { return str(t) }\nfn main() { print(fmt(3)) }\n' > /dev/null
"$T" --db "$W/r4.db" add-param 'str: fn(int) -> text' fmt --default other 2>&1 | grep -q 'calls the built-in `str`'; reg $? "add-param refuses a name that would hide a built-in the function calls"
"$T" --db "$W/r4.db" rm :: 2>&1 | grep -q 'would remove every definition' && [ "$("$T" --db "$W/r4.db" run --interp --no-warm)" = 3 ]; reg $? "rm :: is refused"
"$T" --db "$W/r4.db" mv other map | grep -q 'renamed' ; reg $? "a definition may be renamed to map"
r4 'fn f(a: int, b: int) -> int {\n  let g = |b: int| b * 10\n  return a + g(1)\n}\nfn main() { print(f(1, 2)) }\n' > /dev/null
"$T" --db "$W/r4.db" rm-param f b > /dev/null 2>&1 && [ "$("$T" --db "$W/r4.db" run --interp --no-warm)" = 11 ]; reg $? "rm-param sees that an in-place parameter is not the function's"
r4 'fn same[T](a: T, b: T) -> bool { return a == b }\nfn main() {\n  let xs = [some(3)]\n  print(none == some(1))\n  print(xs == [none])\n  print(len([[none], [some(1)]]))\n  print(len([(1, none), (2, some(1))]))\n  print(same([none], [some(1)]))\n  print(len({1: none, 2: some(1)}))\n  print(len({1: [], 2: [1]}))\n}\n' > /dev/null
[ "$("$T" --db "$W/r4.db" run --interp --no-warm | tr '\n' ' ')" = "false false 2 2 false 2 2 " ]; reg $? "none and [] typed one level down and in map literals"
out=$(r4 'test a { expect [chr(200), chr(0), chr(127)] == [] }\ntest b { expect (1e300 * 10.0, -1e-7) == (0.0, 0.0) }\ntest c { exit(3) }\nfn main() { }\n')
printf '%s\n' "$out" | grep -q 'x00", "\\x7f"' && printf '%s\n' "$out" | grep -q '(1e+301, -1e-07)' && printf '%s\n' "$out" | grep -q 'called `exit(3)`'; reg $? "a failed expect writes escapes and floats as a program does; exit(3) is named"
r4 'fn main() {\n  let xs = [str(1), "b"]\n  print(join(xs, ","))\n  exit(0)\n}\n' > /dev/null
CAUDLE_RC_CHECK=1 "$T" --db "$W/r4.db" build -o "$W/r4.db/p" > /dev/null && ! CAUDLE_RC_STATS=1 "$W/r4.db/p" 2>&1 | grep -q 'never freed'; reg $? "exit does not count what is live as leaked"

# Round six.
both() { [ "$("$T" --db "$W/r4.db" run --interp --no-warm 2>&1 | tr '\n' ' ')" = "$1" ] && rm -rf "$W/r6.db" "$W/r7.db" && "$T" --db "$W/r4.db" show --all | "$T" --db "$W/r6.db" put > /dev/null && [ "$("$T" --db "$W/r6.db" run --interp --no-warm 2>&1 | tr '\n' ' ')" = "$1" ] && "$T" --db "$W/r4.db" show --all --stored | "$T" --db "$W/r7.db" put > /dev/null && [ "$("$T" --db "$W/r7.db" run --interp --no-warm 2>&1 | tr '\n' ' ')" = "$1" ]; }
r4 'enum E { A(n: int), D }\nconst n: int = 1000\nfn main() {\n  let n = 5\n  let f = |pp: int| match E.A(pp) { A(q) { let s = n; let (a, b) = (n, s); a - b + s + q } D { 0 } }\n  print(f(1))\n}\n' > /dev/null
both "6 "; reg $? "a function written in place copies in what an arm's let lines read"
r4 'const t1: int = 100\ncontext zone: int = 7\nfn g() {\n  let t1 = 5\n  let zone = 1\n  print(::t1 + t1 + ::zone + zone)\n}\nfn main() { g() }\n' > /dev/null
both "113 "; reg $? "::name is the top-level constant or context where a variable has the name"
r4 'const t1: text = "top"\nconst sc::t1: text = "inner"\nconst c: int = 7\nconst sc::c: int = 8\nfn sc::g() -> text {\n  if true { let t1 = 5\n    print(t1) }\n  return ::t1 + str(c + ::c)\n}\nfn main() { print(sc::g()) }\n' > /dev/null
both "5 top15 "; reg $? "show and show --stored keep :: where a nearer definition has the name"
r4 'const k: int = 3\nfn g(x: int) -> text {\n  let k = 9\n  return match x { k { "k" } else { "-" } }\n}\nfn main() { print(g(3)) }\n' | grep -q '^error'; reg $? "an arm naming a variable is not taken for the constant it hides"
r4 'const op::add: int = 1\nconst op::halt: int = 0\nfn step(code: int, acc: int) -> int {\n  match code {\n    op::add { return acc + 1 }\n    op::halt { return acc }\n    else { return -1 }\n  }\n}\nfn main() { print(step(1, 2) + step(0, 0) + step(9, 9)) }\n' > /dev/null
both "2 "; reg $? "arms may name constants in another scope"
r4 'const x: int = 1 + 2\n' | grep -q "a constant's value must be a literal"; reg $? "a constant that is not a literal: the message is about constants"
r4 'fn fail[T](m: text) -> result[T] { return err(m) }\nfn empty[T]() -> list[T] { return [] }\nfn nothing[T]() -> option[T] { return none }\nfn main() {\n  let r = [fail("x"), ok(1)]\n  print(is_ok(r[0]))\n  let s = if true { empty() } else { [1] }\n  print(len(s))\n  print(nothing() == some(3))\n  print(value_or(nothing(), 3))\n}\n' > /dev/null
both "false 0 false 3 "; reg $? "a call typed only by its result waits for a neighbour, as none and [] do"
r4 'fn main() {\n  var n = 0\n  for i in range(0, 9000000000000000000) {\n    n += 1\n    if n == 5 { break }\n  }\n  print(n)\n}\n' > /dev/null
[ "$("$T" --db "$W/r4.db" run --interp --no-warm)" = 5 ]; reg $? "the interpreter counts a loop over range"

r4 'fn fail[T](msg: text) -> result[T] {\n  return err("oops: " + msg)\n}\nfn check(n: int) -> result {\n  if n < 0 { return fail("negative") }\n  return ok()\n}\nfn main() { print(is_ok(check(1)) && !is_ok(check(-1))) }\n' > /dev/null
both "true "; reg $? "a result-only type parameter may be nothing, for a plain result"
r4 'fn chunks_of(xs: list[int]) -> list[list[int]] {\n  var out: list[list[int]] = []\n  var cur: list[int] = []\n  for x in xs {\n    if x == 0 {\n      push(out, cur)\n      cur = []\n    } else {\n      push(cur, x)\n    }\n  }\n  return out\n}\nfn main() { print(len(chunks_of([1, 0, 2, 0]))) }\n' | grep -q 'is stored here'; [ $? = 1 ]; reg $? "no stored-then-changed note for a variable started again"
r4 'struct Db { rows: list[int] }\nfn main() {\n  var db = Db { rows: [] }\n  for i in 0..300 {\n    let t = db\n    push(db.rows, i + len(t.rows))\n  }\n  print(len(db.rows))\n}\n' > /dev/null
CAUDLE_COPY_STATS=1 "$T" --db "$W/r4.db" run --interp --no-warm 2>&1 | grep -q '^\[copies\] 600 values'; reg $? "CAUDLE_COPY_STATS reports what was copied before a change"

r4 'fn f() -> int { return 1 }\nconst k: int = 5\nfn main() {\n  let f = |x: int| x + 10\n  let k = 2\n  print(::f() + f(1) + ::k + k)\n}\n' > /dev/null
both "19 "; reg $? "::f() where a variable holds a function named f reads back"
"$T" --db "$W/r4.db" mv f g > /dev/null && "$T" --db "$W/r4.db" mv k kk > /dev/null && "$T" --db "$W/r4.db" show main | grep -q '::g() + f(1) + ::kk + k' && both "19 "; reg $? "a rename reaches uses written ::name"

# Round seven.
r4 '// about a\nconst a: int = a\n\nfn main() {\n  print(a)\n}\n' | grep -q "a constant's value must be a literal"; reg $? "a constant that names itself is refused, not followed"
r4 'fn helper(x: int) -> int {\n  var tmp = x + 1\n  return tmp\n}\nfn main() {\n  print(helper(1))\n}\n' > /dev/null
"$T" --db "$W/r4.db" add-param 'tmp: int' helper --default 5 --dry-run 2>&1 | grep -q 'already a parameter' && "$T" --db "$W/r4.db" add-param 'lim: int' helper --default 5 --dry-run | grep -q 'dry run: nothing was changed' && "$T" --db "$W/r4.db" show helper | grep -q '^fn helper(x: int)'; reg $? "add-param --dry-run refuses what the write would, and writes nothing"
"$T" --db "$W/r4.db" replace 'x + 1' 'x + q' --dry-run 2>&1 | grep -q 'unknown variable'; reg $? "replace --dry-run checks the result"

r4 'context mut cnt: int = 0\ncontext zone: text = "UTC"\nfn f(zone: text) {\n  with ::zone = "Z" { print(zone + ::zone) }\n}\nfn main() {\n  with cnt = 0 {\n    let cnt = 7\n    ::cnt = 3\n    print(::cnt + cnt)\n  }\n  f("p")\n}\n' > /dev/null
both "10 pZ "; reg $? "a context hidden by a variable is set and changed as ::name"
r4 'fn main() {\n  let c = true\n  let x = if c { ok([]) } else { ok([1]) }\n  let y = [some([]), some([2])]\n  print(is_ok(x) && len(y) == 2)\n}\n' > /dev/null
both "true "; reg $? "[] inside ok(...) or some(...) takes its type from a neighbour"
r4 'fn main() {\n  var xs: list[list[int]] = []\n  var row = [0]\n  for i in range(1, 5) {\n    push(xs, row)\n    push(row, i)\n  }\n  print(len(xs))\n}\nfn f(c: bool) -> list[list[int]] {\n  var xs: list[list[int]] = []\n  var row = [1]\n  if c {\n    push(xs, row)\n    return xs\n  }\n  push(row, 1)\n  return xs\n}\n' | grep -q 'is stored here'; [ $? = 1 ]; reg $? "no stored-then-changed note in a loop, or before a return"
r4 'fn f() -> list[list[int]] {\n  var xs: list[list[int]] = []\n  var row = [1]\n  push(xs, row)\n  push(row, 1)\n  return xs\n}\n' | grep -q 'is stored here'; reg $? "the stored-then-changed note is still given in a straight line"
r4 'const a: int = 1\nfn main() {\n  let n = 1\n  if true {\n    let a = 5\n    print(a)\n  }\n  match n {\n    a { print(1) }\n    else { print(3) }\n  }\n}\n' | grep -q 'which hides it'; reg $? "an arm that a variable keeps from being a constant: the message says so"
r4 'struct B { x: float, y: float, n: int }\nfn main() {\n  var bs = [B { x: 1.0, y: 2.0, n: 0 }, B { x: 3.0, y: 4.0, n: 0 }]\n  let keep = bs\n  for j in 0..2 {\n    bs[j].x = bs[j].x + 1.5\n    bs[j].y = bs[j].y * bs[j].x\n    bs[j].n = j + 7\n  }\n  var b = bs[0]\n  b.x = 9.0\n  if b.x > 1.0 { b.y = 1.0 }\n  b.n = 3\n  print(str(bs[0].x) + " " + str(bs[1].y) + " " + str(bs[1].n) + " " + str(keep[1].y) + " " + str(b.y) + " " + str(b.n) + " " + str(bs[0].n))\n}\n' > /dev/null
CAUDLE_RC_CHECK=1 "$T" --db "$W/r4.db" build -o "$W/r4p" > /dev/null && [ "$(CAUDLE_RC_CHECK=1 "$W/r4p")" = "2.5 18.0 8 4.0 1.0 3 7" ] && both "2.5 18.0 8 4.0 1.0 3 7 "; reg $? "adjacent field writes sharing one ownership check"

r4 'fn main() {\n  let n = 0.0 / 0.0\n  var xs = [1, 2, 3]\n  let ys = xs\n  clear(xs)\n  print(str(min(n, 1.0)) + " " + str(min(1.0, n)) + " " + str(max(n, 1.0)) + " " + str(max(2.0, 1.0)) + " " + str(len(xs)) + str(len(ys)))\n}\n' > /dev/null
both "nan nan nan 2.0 03 "; reg $? "min and max with nan give nan; clear empties a list where it is"

r4 'struct P { a: int, b: int }\nfn bump(mut i: int) -> int {\n  i += 1\n  return 1\n}\nfn main() {\n  var xs = [P { a: 0, b: 0 }, P { a: 0, b: 0 }]\n  var i = 0\n  xs[i].a = bump(i)\n  xs[i].b = 7\n  print(str(xs[0].a) + str(xs[0].b) + str(xs[1].a) + str(xs[1].b))\n}\n' > /dev/null
want="$("$T" --db "$W/r4.db" run --interp --no-warm)"; CAUDLE_RC_CHECK=1 "$T" --db "$W/r4.db" build -o "$W/r4p" > /dev/null && [ "$("$W/r4p")" = "$want" ] && "$T" --db "$W/r4.db" warm > /dev/null 2>&1 && [ "$("$T" --db "$W/r4.db" run)" = "$want" ]; reg $? "a field write after one whose value changed the index goes to the new item"

# Round eight.
r4 'fn g(ps: list[int]) -> result[list[int]] {\n  return reduce(ps, ok([]), |acc: result[list[int]], t: int| ok(acc? + [t]))\n}\nfn main() {\n  print(len(ok_or(g([1, 2, 3]), [])))\n}\n' > /dev/null
both "3 "; reg $? "ok([]) as a generic argument reads back"
"$T" --db "$W/r4.db" replace 'acc? + [t]' 'acc? + + (t' 2>&1 | grep -q 'does not parse'; reg $? "replace that leaves text that does not parse says so"
r4 'const k::a: int = 1\nconst k::b: int = 2\nfn f(x: int) -> int {\n  match x {\n    k::a, k::b {\n      let y = x * 10\n      return y + 1\n    }\n    else { return 0 }\n  }\n}\nfn main() { print(f(1) + f(2) + f(3)) }\n' > /dev/null
"$T" --db "$W/r4.db" show f | grep -q 'x == k::a || x == k::b' && both "32 "; reg $? "one arm naming several constants is stored as one test"

r4 'struct inner::P { x: int, y: int, tag: text }\nfn inner::mk(n: int) -> inner::P { return inner::P { x: n, tag: "t", y: n * 2 } }\nfn main() {\n  let p = inner::mk(3)\n  print(p.x + p.y)\n}\n' > /dev/null
"$T" --db "$W/r4.db" rm-field inner::P y 2>&1 | grep -q 'has no field `y`' && "$T" --db "$W/r4.db" rm-field inner::P tag --dry-run | grep -q 'dry run' && "$T" --db "$W/r4.db" show inner::P | grep -q 'tag: text' && "$T" --db "$W/r4.db" rm-field inner::P tag > /dev/null && ! "$T" --db "$W/r4.db" show inner::P inner::mk | grep -q 'tag' && both "9 "; reg $? "rm-field takes a field and its values away, and is refused while the field is read"

# Round nine.
r4 'fn main() {\n  print(down(3))\n}\nfn down(n: int) -> int {\n  if n == 0 {\n    return 0\n  }\n  return down(n - 1)\n}\n' > /dev/null
"$T" --db "$W/r4.db" add-param 'k: int' down --default 1 > /dev/null 2>&1 && "$T" --db "$W/r4.db" show down | grep -q 'return down(n - 1, k)'; reg $? "add-param on a function that calls itself passes the argument on"
"$T" --db "$W/r4.db" replace 'return 0' 'return 5' > /dev/null 2>&1 && [ "$("$T" --db "$W/r4.db" run --interp --no-warm)" = 5 ]; reg $? "replace leaves the library alone"
r4 'struct S { a: int, b: int }\nfn mk() -> S {\n  return S { a: 1, b: 2 }\n}\n// Reads b.\nfn g(s: S) -> int {\n  let q = 1\n  return s.b + q\n}\nfn main() { print(g(mk())) }\n' > /dev/null
"$T" --db "$W/r4.db" rm-field S b --dry-run 2>&1 | grep -q 'line 4 of `caudle show g`'; reg $? "a command's refusal gives the line of the definition's own listing"
r4 'fn main() {\n  for v in [0.1, 100.0, 1e15, 1e16, 1e-5, 1e-6, 123456.789, 0.30000000000000004, 5e-324, 1234567890123456.0, 1e22, -2.5] { print(v) }\n}\n' > /dev/null
both "0.1 100.0 1000000000000000.0 1e+16 0.00001 1e-06 123456.789 0.30000000000000004 5e-324 1234567890123456.0 1e+22 -2.5 "; reg $? "floats print as the shortest text that reads back"

r4 'fn main() {\n  let xs = [5.0, 1.0, 9.0, 3.0, 7.0, 2.0]\n  let ps = percentiles(xs, [0.0, 50.0, 95.0, 100.0])\n  print(ps[0] == percentile(xs, 0.0) && ps[1] == percentile(xs, 50.0) && ps[2] == percentile(xs, 95.0) && ps[3] == percentile(xs, 100.0))\n}\n' > /dev/null
both "true "; reg $? "percentiles gives what percentile gives for each"

r4 'struct P { a: int }\nenum K { H(p: P), N }\nfn mk() -> P { return P { a: 1 } }\nfn main() { print(K.N == K.N) }\n' > /dev/null
printf 'struct P { a: int, f: fn(int) -> int }\nfn mk() -> P { return P { a: 1, f: |x: int| x } }\n' | "$T" --db "$W/r4.db" put 2>&1 | grep -q 'cannot be compared' && "$T" --db "$W/r4.db" check | grep -q '^ok'; reg $? "a type that stops being comparable is refused where a type holding it is compared"
r4 'struct P { a: int, g: int, h: fn(int) -> int }\nfn go(n: int, k: int) -> int { return n }\nfn main() {\n  let xs = [1]\n  let p = P { a: 1, g: xs[5], h: |x: int| x + 4 }\n  print(p.a + go(1, if p.a == 0 { return } else { 1 }))\n}\n' > /dev/null
"$T" --db "$W/r4.db" rm-field P g 2>&1 | grep -q 'an index' && "$T" --db "$W/r4.db" rm-param go k 2>&1 | grep -q 'return' && "$T" --db "$W/r4.db" rm-field P h | grep -q '^checked'; reg $? "rm-field and rm-param keep a value that could fault or leave, and drop a function written in place"
"$T" --db "$W/r4.db" add-field P 'w: int' --default '"x"' --dry-run > /dev/null 2>&1; [ $? != 0 ]; reg $? "add-field --dry-run refuses what the write would"

# Round ten.
r4 'fn main() {\n  let a = args()\n  match read_file(a[0]) { ok(t) { print(len(t)) } err(m) { print(m) } }\n  match read_file("/dev/null") { ok(t) { print(len(t)) } err(m) { print(m) } }\n  var xs = [1]\n  let ys = xs\n  extend(xs, [2, 3])\n  print(len(xs) * 10 + len(ys))\n}\n' > /dev/null
head -c 300000 /dev/urandom > "$W/blob"; [ "$("$T" --db "$W/r4.db" run --interp --no-warm -- "$W/blob" | tr '\n' ' ')" = "300000 0 31 " ]; reg $? "read_file of an ordinary file and of an empty device; extend"
r4 'fn f(t: text) -> int { return len(t) }\nfn main() { print(f([])) }\n' | grep -q 'this must be text, found an empty list'; reg $? "[] where a text is wanted: the message says what is wanted"

r4 'const mask: int = 0xffffffff\nfn k() -> list[int] {\n  return [0x428a2f98, 0b1010, 0xFFFFFFFFFFFFFFFF, 17]\n}\nfn main() {\n  var t = 0\n  for v in k() { t += bit_and(v, mask) }\n  print(t + 0x10 * 2 - -0x1)\n}\n' > /dev/null
"$T" --db "$W/r4.db" show k mask | grep -c '0x428a2f98, 0b1010, 0xffffffffffffffff, 17\|= 0xffffffff$' | grep -q 2 && both "5411319763 "; reg $? "hex and binary literals are shown as written and read back"

r4 'fn main() {\n  let inf = 1.0 / 0.0\n  print(median([1.0, 2.0, inf]))\n  print(percentile([-1e308, 1e308], 50.0))\n  print(percentile([1.0, 2.0, 4.0, 8.0], 25.0))\n}\n' > /dev/null
both "2.0 0.0 1.75 "; reg $? "percentile on a value itself, and between two far apart"
r4 'struct P { a: int, o: option[int], h: fn(int) -> int }\nfn g(x: int) -> int { return x }\nfn main() {\n  let p = P { a: 1, o: some(1), h: |x: int| g(x) }\n  print(p.a)\n}\n' > /dev/null
"$T" --db "$W/r4.db" rm-field P o | grep -q '^checked' && "$T" --db "$W/r4.db" rm-field P h | grep -q '^checked'; reg $? "rm-field drops a wrapped value and a function written in place"

r4 'struct A { x: int }\nstruct B { x: A }\nfn pr(b: B) {\n  print(b.x.x)\n  print(str(b.x.x) + "!")\n}\nfn main() { pr(B { x: A { x: 1 } }) }\n' > /dev/null
printf 'struct A { x: bool }\nfn main() { pr(B { x: A { x: true } }) }\n' | "$T" --db "$W/r4.db" put > /dev/null 2>&1 && both "true true! "; reg $? "a field's type changes under a stored print and str"

r4 'fn main() {\n  let a = 0b1100\n  let b = 0b1010\n  var m = 5\n  m |= 8\n  m &= 12\n  m ^= 1\n  let f = |x: int| x | 1\n  print(str(a & b) + " " + str(a | b << 2 & 0xff) + " " + str(1 << 4 + 1) + " " + str(-16 >> 2) + " " + str(a & b == 8) + " " + str(a - (b - 1) & 3) + " " + str(a ^ (b | 1) ^ 2) + " " + str(m) + " " + str(f(4)) + " " + str(bit_and(a, 6) + 1))\n}\n' > /dev/null
"$T" --db "$W/r4.db" show main | grep -q 'print(a & b, a | b << 2 & 0xff, 1 << 4 + 1' && "$T" --db "$W/r4.db" show main | grep -q ', (a & 6) + 1)' && "$T" --db "$W/r4.db" show main | "$T" --db "$W/r4.db" put 2>&1 | grep -q unchanged && both "8 44 32 -4 true 3 5 13 5 5 "; reg $? "bit operators: precedence as Rust and Python, shown as operators, read back"

r4 'const primes: list[int] = [2, 3, 5, 0x7, -11]\nconst names: list[text] = ["zero", "one", "two"]\nconst halves: list[float] = [0.5, -1.5]\nconst none_yet: list[int] = []\nfn main() {\n  var t = 0\n  for r in range(0, 100) {\n    for i in range(0, len(primes)) { t += primes[i] }\n  }\n  var mine = primes\n  push(mine, 13)\n  mine[0] = 100\n  print(str(t) + " " + str(len(mine)) + " " + str(len(primes)) + " " + str(primes[0]) + " " + names[2] + " " + str(halves[1]) + " " + str(len(none_yet)))\n}\n' > /dev/null
both "600 6 5 2 two -1.5 0 "; reg $? "constant lists: made once, read everywhere, copied to change"
CAUDLE_RC_CHECK=1 CAUDLE_RC_STATS=1 "$T" --db "$W/r4.db" run --mix 1 2>&1 | grep -q ' 0 never freed'; reg $? "a constant list is not counted as never freed"
printf 'fn main() { push(primes, 1) }\n' | "$T" --db "$W/r4.db" put 2>&1 | grep -q 'is a constant, which nothing changes'; reg $? "changing a constant list is refused, saying how to copy it"
printf 'const bad: list[int] = [1, 2 + 3]\n' | "$T" --db "$W/r4.db" put 2>&1 | grep -q "or a list of those"; reg $? "a constant list holds literals only"

r4 '// ---- helpers ----\n\n// Doubles.\n// Really.\nfn dbl(x: int) -> int { return x * 2 }\n\nfn main() { print(dbl(2)) }\n' > "$W/apart.txt"
grep -q 'the comment on line 1 is not directly above a definition' "$W/apart.txt" && [ "$("$T" --db "$W/r4.db" show dbl | head -3 | tr '\n' ' ')" = "// Doubles. // Really. fn dbl(x: int) -> int { " ] && both "4 "; reg $? "a comment set apart by a blank line is no definition's documentation"

r4 'fn main() {\n  var t = 0\n  for i in range_step(0, 10, 3) { t = t * 10 + i }\n  for i in range_step(5, 0, -2) { t = t * 10 + i }\n  for i in range_step(0, 4, -1) { t = -1 }\n  let st = 4\n  for i in range_step(0, 9, st) { t = t * 10 + i }\n  var xs = [1, 2, 3]\n  let ys = xs\n  swap(xs, 0, 2)\n  print(str(t) + " " + str(sum(range_step(10, 0, -4))) + " " + str(xs[0] * 10 + ys[0]))\n}\n' > /dev/null
both "369531048 18 31 "; reg $? "range_step counts up and down, with a written or a worked-out step; swap"

r4 'const m: int = -0x10\ncontext c: int = -0b1\nfn main() {\n  var v = [1, 2, 3]\n  if len(v) > 0 {\n    let held = v\n    print(len(held))\n  }\n  for r in range(0, 2) {\n    push(v, r)\n    let loc = v\n    print(len(loc))\n  }\n  print(len(v) + m + c + (-0x8000000000000000 + 0x7fffffffffffffff))\n}\n' > /dev/null
CAUDLE_COPY_STATS=1 "$T" --db "$W/r4.db" run --interp --no-warm 2>&1 | grep -q ' 0 values were copied' && "$T" --db "$W/r4.db" view main | grep -q 'print(len(v) + m + c + (-0x8000000000000000 + 0x7fffffffffffffff))' && both "3 4 5 -13 "; reg $? "a block's variables end with it when interpreted; negative hex constants; view prints hex"

r4 'struct User { name: text, boss: option[int] }\nfn who(users: list[User], id: int) -> option[User] {\n  if id < 0 || id >= len(users) { return none }\n  return some(users[id])\n}\nfn boss_name(users: list[User], id: int) -> option[text] {\n  let u = who(users, id)?\n  let b = who(users, u.boss?)?\n  return some(b.name + "!" + who(users, 0)?.name)\n}\nfn main() {\n  let users = [User { name: "ann", boss: none }, User { name: "bob", boss: some(0) }, User { name: "cy", boss: some(9) }]\n  print(value_or(boss_name(users, 1), "-") + value_or(boss_name(users, 0), "-") + value_or(boss_name(users, 2), "-") + value_or(boss_name(users, 7), "-"))\n}\n' > /dev/null
"$T" --db "$W/r4.db" show boss_name | grep -q 'let b: User = who(users, u.boss?)?' && both "ann!ann--- "; reg $? "? on an option: the value, or none returned; shown as ? and read back"
CAUDLE_RC_CHECK=1 CAUDLE_RC_STATS=1 "$T" --db "$W/r4.db" run --mix 1 2>&1 | grep -q ' 0 never freed'; reg $? "? on an option leaks nothing when it leaves"
printf 'fn f(users: list[User]) -> int {\n  let u = who(users, 0)?\n  return 1\n}\n' | "$T" --db "$W/r4.db" put 2>&1 | grep -q 'must itself return an option'; reg $? "? on an option needs a function that returns an option"

r4 'fn scale(mut out: list[int], a: list[int], from: int, to: int) {\n  for i in range(from, to) { out[i] = a[i] + out[i] }\n}\nfn main() {\n  var out = [0, 0, 0, 0]\n  let kept = out\n  scale(out, [1, 2, 3, 4], 5, 5)\n  scale(out, [1, 2, 3, 4], 0, 4)\n  print(out[3] + kept[3])\n  scale(out, [1, 2, 3, 4], 2, 6)\n}\n' > /dev/null
CAUDLE_RC_CHECK=1 "$T" --db "$W/r4.db" build -o "$W/lift2" > /dev/null 2>&1; CAUDLE_COPY_STATS=1 "$W/lift2" > "$W/lift2.out" 2>&1; grep -q '^4$' "$W/lift2.out" && grep -q 'list index 4 is out of range (length 4)' "$W/lift2.out" && grep -q ' 1 values were copied' "$W/lift2.out"; reg $? "a counted loop over lists: one copy, none for an empty range, the fault at the first index outside"

r4 'fn a::f(x: int) -> int {\n  match x & 3 {\n    0 { return 10 }\n    1 { return 11 }\n    else { return x << 1 >> 1 }\n  }\n}\nfn main() {\n  let big = 0x7fffffffffffffff\n  let small = -big - 1\n  var n = 0\n  for i in range_step(big - 3, big, 5) { n += 1 }\n  for i in range_step(big - 20, big, 7) { n += 10 }\n  for i in range_step(small + 3, small, -5) { n += 100 }\n  for i in range_step(small + 20, small, -7) { n += 1000 }\n  let st = 7\n  print(n + len(range_step(big - 20, big, st)) * 10000 + len(range_step(small + 20, small, -st)) * 100000)\n  var m = 3\n  m <<= 4\n  m >>= 1\n  print(m + a::f(4) + a::f(5) + a::f(7))\n  print(sum(range_step(0, 10, 3)) + sum(range_step(5, 0, -2)))\n}\n' > /dev/null
both "333131 52 27 "; reg $? "range_step ends at the int limits; bit operators in a match subject; <<= and >>="
r4 '// heads the scope\nscope a\n// kept\nfn f() -> int { return 1 }\nscope\nfn main() { print(a::f()) }\n// the end\n' > "$W/apart.txt"
grep -q '^note: 2 comments (line 1, line 7) are not directly above a definition' "$W/apart.txt" && "$T" --db "$W/r4.db" show a::f | grep -q '^// kept'; reg $? "comments above a scope line and at the end of the input are reported, not lost silently"

r4 '// doc\nfn c() -> int { return 3 } // why\nconst k: int = 4 // four\nfn main() { print(c() + k) }\n' > /dev/null
[ "$("$T" --db "$W/r4.db" show c k | grep -c '^// ')" = 3 ] && both "7 "; reg $? "a comment at the end of a one-line definition is kept, above it"

r4 'const big: list[int] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20]\nfn a() -> int { return big[19] }\nfn b() -> int { return big[0] + len(big) }\nfn main() { print(a() + b()) }\n' > /dev/null
both "41 " && CAUDLE_RC_STATS=1 "$T" --db "$W/r4.db" run --mix 1 2>&1 | grep -q ' 0 never freed' && CAUDLE_RC_STATS=1 "$T" --db "$W/r4.db" run --interp --no-warm 2>&1 | grep -q ' 0 never freed'; reg $? "a long constant list used by two functions is not reported as never freed"

r4 'fn oi(x: int) -> option[int] {\n  if x == 0 { return none }\n  return some(x)\n}\nfn g(c: bool, o: option[int]) -> option[int] {\n  let a = (if c { o } else { none })?\n  let e = (match oi(a) { some(v) { oi(v - 1) } none { none } })?\n  let none = 5\n  let z = oi(e - 1)?\n  return some(a + e + z + none)\n}\nfn main() {\n  print(value_or(g(true, some(9)), -1))\n  print(value_or(g(true, some(2)), -1))\n  print(value_or(g(false, some(9)), -1))\n}\n' > /dev/null
both "29 -1 -1 "; reg $? "? on an option: a variable named none does not stand in for it; a match or if before it keeps its brackets"
r4 'struct Box { items: list[int] }\nfn main() {\n  var a = [1, 2, 3, 4, 5]\n  let h = a\n  var bx = Box { items: [7, 4, 9] }\n  let hb = bx\n  for i in 2..0 { bx.items[i] = 1 }\n  var t = 0\n  for i in 0..3 {\n    let f = |q: int| q * 2\n    t += f(a[i])\n  }\n  print(t + hb.items[0] + bx.items[0])\n  for i in 0..4 {\n    if i == 0 { fault("early") }\n    a[i] = 9\n  }\n  print(h[0])\n}\n' > /dev/null
CAUDLE_RC_CHECK=1 "$T" --db "$W/r4.db" build -o "$W/lift3" > /dev/null 2>&1; CAUDLE_COPY_STATS=1 "$W/lift3" > "$W/lift3.out" 2>&1; grep -q '^26$' "$W/lift3.out" && grep -q 'fault: early' "$W/lift3.out" && grep -q ' 0 values were copied' "$W/lift3.out"; reg $? "a counted loop: a function written in place builds; no copy for an empty range or before a fault"

r4 'fn main() {\n  var xs = ["a", "b", "c", "d"]\n  let held = xs\n  truncate(xs, 2)\n  push(xs, "z")\n  var ns = [1, 2, 3]\n  clear(ns)\n  push(ns, 9)\n  print(join(xs, "") + join(held, "") + str(len(ns)) + str(ns[0]))\n}\n' > /dev/null
both "abzabcd19 "; reg $? "truncate and clear keep a list's first items where it is, and leave what else holds it alone"
r4 'fn main() {\n  print(1)\n  exit(3)\n}\n' > /dev/null
CAUDLE_RC_STATS=1 "$T" --db "$W/r4.db" run --interp --no-warm 2>&1 | grep -q 'not counted: the program ended by `exit`'; reg $? "a program ended by exit says its blocks were not counted"

r4 'struct P { x: int, y: int }\nfn main() {\n  var ps = [P { x: 1, y: 2 }]\n  let held = ps\n  for i in 0..3 {\n    ps[i].y = 7\n    print(ps[i].y + held[0].y)\n  }\n}\n' > /dev/null
CAUDLE_RC_CHECK=1 "$T" --db "$W/r4.db" build -o "$W/wide2" > /dev/null 2>&1; CAUDLE_COPY_STATS=1 "$W/wide2" > "$W/wide2.out" 2>&1; grep -q '^9$' "$W/wide2.out" && grep -q 'list index 1 is out of range (length 1)' "$W/wide2.out" && grep -q ' 1 values were copied' "$W/wide2.out"; reg $? "a list of structs of numbers: one copy when shared, the fault at the first index outside"

r4 'enum Bag { Items(xs: list[int]), Empty }\nfn add(mut b: Bag, x: int) {\n  match mut b {\n    Items(xs) { push(xs, x) }\n    Empty {}\n  }\n}\nfn main() {\n  var b = Bag.Items([])\n  for i in 0..50 { add(b, i) }\n  match b {\n    Items(xs) { print(len(xs)) }\n    Empty {}\n  }\n}\n' > /dev/null
CAUDLE_RC_CHECK=1 "$T" --db "$W/r4.db" build -o "$W/lent" > /dev/null 2>&1; CAUDLE_COPY_STATS=1 "$W/lent" > "$W/lent.out" 2>&1; grep -q '^50$' "$W/lent.out" && grep -q ' 0 values were copied' "$W/lent.out"; reg $? "an enum variable changed through a mut parameter is not copied in a built program"
r4 'fn main() {\n  let a = -9223372036854775808\n  print(str(a) + " " + str(5 - 9223372036854775808) + " " + str(a - 1))\n}\n' > /dev/null
both "-9223372036854775808 -9223372036854775803 9223372036854775807 "; reg $? "the smallest int can be written"

r4 'struct Slot[T] { label: text, held: option[T] }\nfn fill[T](mut s: Slot[T], x: T) { s.held = some(x) }\nfn main() {\n  var s: Slot[list[int]] = Slot { label: "c", held: none }\n  fill(s, [4, 5])\n  let t = Slot { label: "c", held: some([4, 5]) }\n  print(str(s == t) + s.label)\n}\n' > /dev/null
both "truec "; reg $? "a struct with a type parameter reads back from show and show --stored"
r4 'struct Slot[T] { label: text, held: option[T] }\nfn f(s: Slot) -> int { return 1 }\nfn main() { print(1) }\n' | grep -q '`Slot` takes 1 type: write it with a type, like `Slot\[int\]`'; reg $? "a struct with type parameters named without them: the fix"
r4 'struct Bad[T] { n: int }\nfn main() { print(1) }\n' | grep -q 'no field of `Bad` uses the type parameter `T`'; reg $? "an unused type parameter of a struct"

r4 'struct P {\n  // across\n  x: int,\n}\nfn add(a: int, b: int) -> int { return a + b }\nfn main() {\n  let x = add(\n    1, // the first\n    2\n  )\n  let y = 1 +\n    // why two\n    2\n  if x > y {\n    print(1)\n  }\n  // before else\n  else {\n    print(2)\n  }\n  match x {\n    // about three\n    3 { print(3) }\n    else {}\n  }\n}\n' > /dev/null
[ "$("$T" --db "$W/r4.db" show --all | grep -c -e '// across' -e '// the first' -e '// why two' -e '// before else' -e '// about three')" = 5 ] && both "2 3 "; reg $? "comments in the middle of a statement or definition are kept, above it"

r4 'fn main() {\n  var xs: list[int] = []\n  push(xs, 1)\n  var n = 1\n  n += 2\n  var ok = 0\n  ok += 1\n  let f = || ok\n  print(f())\n}\n' > "$W/ro.out"
[ "$(grep -c 'is changed but never read' "$W/ro.out")" = 2 ] && grep -q '`xs` is changed but never read' "$W/ro.out" && grep -q '`n` is changed but never read' "$W/ro.out"; reg $? "a variable that is only ever changed is noted; one a function written in place reads is not"

r4 'const head: text = """\n  name,qty // kept\n    "pear",2 { \\\\ }\n  """\nfn main() {\n  if true {\n    let t = """\n      one line here\n\n        two """ + "x"\n      """ + "!"\n    print(head + "|" + t)\n  }\n}\n' > /dev/null
both 'name,qty // kept   "pear",2 { \ }|one line here    two """ + "x"! '; reg $? "a text of several lines: indentation taken off, // and quotes plain, the same from show and show --stored"
"$T" --db "$W/r4.db" show main | grep -q '^    let t: text = """$' && "$T" --db "$W/r4.db" ls | grep -q '^const head: text = "name,qty // kept\\n'; reg $? "show prints a long text of several lines as a block, and a signature keeps it on one line"
r4 'fn main() {\n  let t = """\n    one\n  two\n    """\n}\n' | grep -q 'line 4: a line of this text starts left of its closing'; reg $? "a line of a text block left of its closing line"

r4 'fn inc(x: int) -> int { return x + 1 }\nfn dbl(x: int) -> int { return x * 2 }\nfn none0() -> int { return 7 }\nfn callit(mut f: fn(int) -> int, mut g: fn() -> int) {\n  print(f(5) + g())\n  f = dbl\n  print(f(5))\n}\nfn main() {\n  var fi = inc\n  var z = none0\n  callit(fi, z)\n  print(fi(1))\n}\n' > /dev/null
"$T" --db "$W/r4.db" warm > /dev/null 2>&1; [ "$("$T" --db "$W/r4.db" run 2>&1 | tr '\n' ' ')" = "13 10 2 " ] && CAUDLE_RC_CHECK=1 "$T" --db "$W/r4.db" build -o "$W/mutf" > /dev/null 2>&1 && [ "$("$W/mutf" | tr '\n' ' ')" = "13 10 2 " ] && both "13 10 2 "; reg $? "a function held in a mut parameter is called, and changed for the caller, in compiled code"

r4 'fn s::fill(n: int) -> list[list[int]] {\n  var out: list[list[int]] = []\n  for i in 0..n {\n    push(out, [i, 2])\n  }\n  return out\n}\nfn main() { print(len(s::fill(50000))) }\n' > /dev/null
"$T" --db "$W/r4.db" run --no-warm --lines > "$W/lines.out" 2> "$W/lines.err"; grep -q '^50000$' "$W/lines.out" && grep -q 'blocks made (500[0-9][0-9] in all)' "$W/lines.err" && grep -q ' 500[0-9][0-9]  s::fill, line 4: push(out, \[i, 2\])' "$W/lines.err" && grep -q '^  time:' "$W/lines.err"; reg $? "run --lines: the line that makes the blocks, named as show prints it"
r4 'fn s::h(x: int) -> int { return x }\nfn s::g(xs: list[int]) -> int { return h(xs[3]) }\nfn main() { print(s::g([1])) }\n' > /dev/null
"$T" --db "$W/r4.db" run --no-warm 2>&1 | grep -q 'at s::g, line 2 of `caudle show s::g`: return h(xs\[3\])'; reg $? "a fault's line is printed with the names show uses"

r4 'struct P { x: int, y: int }\nfn main() {\n  var xs: list[int] = [1]\n  reserve(xs, 1000)\n  let held = xs\n  for i in 0..1000 { push(xs, i) }\n  var ps: list[P] = []\n  reserve(ps, 500)\n  for i in 0..600 { push(ps, P { x: i, y: 1 }) }\n  var ts: list[text] = []\n  reserve(ts, 0)\n  push(ts, "a")\n  print(str(len(xs)) + " " + str(len(held)) + " " + str(ps[599].x) + ts[0])\n}\n' > /dev/null
CAUDLE_RC_CHECK=1 "$T" --db "$W/r4.db" build -o "$W/resv" > /dev/null 2>&1; [ "$("$W/resv" 2>&1 | tr '\n' ' ')" = "1001 1 599a " ] && both "1001 1 599a "; reg $? "reserve makes room and changes nothing else, built and interpreted"

r4 'fn main() { print(1 + 2) }\n' > /dev/null
CAUDLE_RC_CHECK=1 "$T" --db "$W/r4.db" build -o "$W/noblk" > /dev/null 2>&1; CAUDLE_RC_STATS=1 "$W/noblk" 2>&1 | grep -q '^\[rc\] 0 blocks made, 0 never freed'; reg $? "a built program that makes no block says so"

r4 'enum Tree[T] { Leaf, Node(left: Tree[T], value: T, right: Tree[T]) }\nfn main() {\n  let t: Tree[text] = Tree.Node(Tree.Leaf, "a", Tree.Leaf)\n  match t {\n    Leaf { print("leaf") }\n    Node(_, v, _) { print(v) }\n  }\n}\n' > /dev/null
"$T" --db "$W/r4.db" show --all > "$W/ge.show"; "$T" --db "$W/r4.db" show --all --stored > "$W/ge.stored"; rm -rf "$W/ge2.db" "$W/ge3.db"; "$T" --db "$W/ge2.db" put "$W/ge.show" > /dev/null 2>&1 && "$T" --db "$W/ge3.db" put "$W/ge.stored" > /dev/null 2>&1 && "$T" --db "$W/ge2.db" show --all | cmp -s - "$W/ge.show" && "$T" --db "$W/ge3.db" show --all | cmp -s - "$W/ge.show" && grep -q '^enum Tree\[T\] {' "$W/ge.show" && both "a "; reg $? "an enum with a type parameter reads back from both forms"
printf 'enum Tree[T] { Leaf, Node(v: T) }\nfn main() {\n  let x = Tree.Leaf\n}\n' | "$T" --db "$W/r4.db" put 2>&1 | grep -q 'nothing here says what `T` is for `Tree.Leaf`: say the type where the value goes, like `let x: Tree\[int\] = Tree.Leaf`'; reg $? "a variant that cannot tell its type asks for a written one"
printf 'enum Tree[T, U] { Leaf, Node(v: T) }\n' | "$T" --db "$W/r4.db" put 2>&1 | grep -q 'no variant of `Tree` holds a value of the type parameter `U`; take it out'; reg $? "an unused type parameter of an enum is refused"

# Round eighteen.
r4 'struct Entry[K, V] { key: K, value: V }\nstruct Wrap[T] { e: Entry[T, int] }\nfn main() {\n  let w = Wrap { e: Entry { key: "a", value: 2 } }\n  print(w.e.key)\n}\n' > /dev/null
"$T" --db "$W/r4.db" mv Entry T 2>&1 | grep -q '`Wrap` has a type parameter called `T`, which would hide the renamed definition there'; r=$?; both "a "; reg $(($? + r)) "a rename onto a user's type parameter is refused and the database still works"
"$T" --db "$W/r4.db" rm-field Entry key 2>&1 | grep -q 'is the only field of `Entry` that uses its type parameter `K`'; reg $? "rm-field says why it will not take out a type parameter's only field"
"$T" --db "$W/r4.db" view Entry | grep -q '^class Entry\[K, V\]:'; reg $? "view prints a struct's type parameters"
r4 'enum E { A(n: int), B }\nfn main() {\n  let e = E.A(1)\n  let r = match e { A(n) { "first line that is long enough\\nsecond line that is long enough" } B { "" } }\n  print(r)\n}\n' > /dev/null
both "first line that is long enough second line that is long enough "; reg $? "a text of several lines as the value of a match arm"
r4 'struct W[T] { s: list[T], n: T }\nstruct S[T] { f: option[T] }\nfn main() {\n  let w = W { s: [], n: 1 }\n  let x = S { f: some(1) }\n  let zs = [S { f: none }, x]\n  print(len(w.s) + len(zs))\n  print(x == S { f: none })\n  print(contains([x], S { f: none }))\n}\n' > /dev/null
both "2 false false "; reg $? "a field that says no type waits for the others; a struct holding one takes its type from the other side"
r4 'fn main() {\n  var xs: list[int] = []\n  for i in 0..300000 { push(xs, i) }\n  print(len(xs))\n  exit(0)\n}\n' > /dev/null
"$T" --db "$W/r4.db" run --no-warm --lines 2>&1 | grep -q '^  blocks made'; r=$?; "$T" --db "$W/r4.db" run --interp --no-warm --lines 2>&1 | grep -q '^  blocks made'; reg $(($? + r)) "run --lines reports when the program ends by exit"
r4 'const k: text = """\n  abc\n  def and more of it here\n  """ // tail-of-k\nfn main() {\n  let s = """\n    abc\n    def and more of it here\n    """ // about-s\n  print(s == k)\n}\n' > /dev/null
"$T" --db "$W/r4.db" show k | grep -q '^// tail-of-k' && "$T" --db "$W/r4.db" show main | grep -B1 'let s' | grep -q '// about-s' && both "true "; reg $? "a comment after the closing line of a text block stays with its statement"
r4 'struct W[T] { v: T }\nfn nest[T](x: T, n: int) -> int {\n  if n == 0 { return 0 }\n  return 1 + nest(W { v: x }, n - 1)\n}\nfn main() { print(nest(1, 40)) }\n' > /dev/null
both "40 "; reg $? "a function that calls itself with ever deeper types builds at once"
printf 'fn main() {\n  let s = """abc\n}\n' | "$T" --db "$W/r4.db" put 2>&1 | grep -q 'starts a text of several lines and must end its line'; reg $? "a text block opened mid-line says how one is written"

r4 'enum L { End, Cons(v: int, rest: L) }\nfn build(n: int) -> L {\n  var l: L = L.End\n  for i in 0..n { l = L.Cons(i, l) }\n  return l\n}\nfn find(l: L, x: int) -> bool {\n  match l {\n    End { return false }\n    Cons(v, rest) {\n      if v == x { return true }\n      return find(rest, x)\n    }\n  }\n}\nfn main() {\n  let l = build(200)\n  var m: map[int, int] = {}\n  var hits = 0\n  for i in 0..150000 {\n    m[i] = i\n    if find(l, -1) { hits += 1 }\n  }\n  print(hits + len(m))\n}\n' > /dev/null
"$T" --db "$W/r4.db" warm > /dev/null 2>&1; "$T" --db "$W/r4.db" run --lines 2>&1 | grep -A1 '^  time:' | tail -1 | grep -q ' find, line '; reg $? "run --lines puts the time on the lines that take it, not on one that touches new memory"

# Round twenty.
r4 'enum Chain[T] { End, Link(first: T, rest: Chain[T]) }\nenum Pair[T] { Two(a: T, b: T), No }\nstruct Both[T] { a: option[T], b: option[T] }\nfn same[T](a: T, b: T) -> bool { return a == b }\nfn main() {\n  let l = [Chain.End, Chain.Link(1, Chain.End)]\n  let r = Pair.Two(some(Chain.End), some(Chain.Link(2.5, Chain.End)))\n  let s = Both { a: some(Chain.End), b: some(Chain.Link("x", Chain.End)) }\n  let i = if len(l) > 5 { Chain.End } else { Chain.Link(7, Chain.End) }\n  print(str(Chain.End == Chain.Link(2, Chain.End)) + " " + str(same(Chain.End, l[0])) + " " + str(r == Pair.No) + " " + str(s.a == s.b) + " " + str(i == l[0]))\n}\n' > /dev/null
both "false true false false false "; reg $? "a variant with no fields takes its type from whichever neighbour says more, first or not"
r4 'enum Nest[T] { Flat(v: T), Deep(inner: Nest[(T, T)]) }\nfn depth[T](n: Nest[T]) -> int {\n  match n {\n    Flat(v) { return 0 }\n    Deep(inner) { return 1 + depth(inner) }\n  }\n}\nfn main() {\n  let n: Nest[int] = Nest.Deep(Nest.Deep(Nest.Flat(((1, 2), (3, 4)))))\n  print(depth(n))\n}\n' > /dev/null
both "2 " && CAUDLE_RC_CHECK=1 "$T" --db "$W/r4.db" build -o "$W/nest" > /dev/null 2>&1 && [ "$("$W/nest")" = 2 ]; reg $? "a function whose types grow at each call of itself builds, and at once"
W2=$(mktemp -d); printf 'struct Slot[T] { label: text, held: option[T] }\nfn main() {\n  let s = Slot { label: "a", held: none }\n  print(s.label)\n}\n' | "$T" --db "$W2/d" put 2>&1 | grep -q 'let x: Slot\[int\] = Slot'; reg $? "a struct no field of which says its type parameter: the message shows the struct written with its type"

r4 'struct P { x: int, y: float }\nenum Mv { Go(dx: int, dy: int), Turn(by: float), Stop }\nfn cnt[T](xs: list[T], v: T) -> int {\n  var n = 0\n  for x in xs { if x == v { n += 1 } }\n  return n\n}\nfn main() {\n  var ps: list[P] = []\n  var ms: list[Mv] = []\n  for i in 0..300 {\n    push(ps, P { x: i % 3, y: if i % 2 == 0 { 0.0 } else { -0.0 } })\n    push(ms, if i % 3 == 0 { Mv.Go(i % 2, 1) } else if i % 3 == 1 { Mv.Turn(0.5) } else { Mv.Stop })\n  }\n  print(str(cnt(ps, P { x: 1, y: 0.0 })) + " " + str(cnt(ms, Mv.Go(1, 1))) + " " + str(cnt(ms, Mv.Stop)) + " " + str(cnt([(1, 2), (1, 3), (1, 2)], (1, 2))) + " " + str(ps[0] == ps[6]) + " " + str(ps[0] == ps[3]))\n}\n' > /dev/null
both "50 50 100 2 true false " && CAUDLE_RC_CHECK=1 "$T" --db "$W/r4.db" build -o "$W/eqn" > /dev/null 2>&1 && [ "$("$W/eqn")" = "50 50 100 2 true false" ] && [ "$(CAUDLE_RC_STATS=1 "$W/eqn" 2>&1 >/dev/null | sed 's/\[rc\] \([0-9]*\) blocks.*/\1/')" -lt 60 ]; reg $? "== of values kept as numbers compares the numbers, in a function for any type too, and makes no blocks"

r4 'enum Pr[A, B] { Both(a: A, b: B), Left(a: A), Neither }\nstruct Two[X, Y] { x: X, y: Y }\nfn id[T](x: T) -> T { return x }\nfn tw[X, Y](x: X, y: Y) -> Two[X, Y] { return Two { x: x, y: y } }\nfn first[T](xs: list[T], or: T) -> T { return if len(xs) > 0 { xs[0] } else { or } }\nfn give() -> list[text] { return id([]) }\nfn main() {\n  let a: list[int] = id([])\n  let o: option[float] = id(none)\n  var n: Two[Pr[int, int], Pr[int, text]] = tw(Pr.Both(1, 2), Pr.Left(5))\n  let k: Pr[int, text] = first([], Pr.Neither)\n  print(str(len(a)) + " " + str(o == none) + " " + str(n.y == Pr.Left(5)) + " " + str(k == Pr.Neither) + " " + str(len(give())))\n}\n' > /dev/null
both "0 true true true 0 "; reg $? "what a call is wanted to give settles its type parameters where the arguments say nothing"

r4 'struct S { me: S }\n' | grep -q 'no `S` could ever be made: field `me`'; reg $? "a struct that needs itself to exist first is refused, with what to hold it in"
r4 'struct A { b: B }\nstruct B { a: A }\n' | grep -q 'no `A` could ever be made'; reg $? "so are two structs that need each other"
r4 'enum Lp[T] { Only(me: Lp[T], v: T) }\n' | grep -q 'Add a variant that holds none'; reg $? "an enum with no variant that can be made first is refused"
r4 'struct N { next: option[N], kids: list[N] }\nenum L { End, Cons(v: int, rest: L) }\nstruct A { b: (int, B) }\nstruct B { a: list[A] }\nenum E { X(a: A), Y(e: E) }\nfn main() { print(len(N { next: none, kids: [] }.kids)) }\n' > /dev/null
both "0 "; reg $? "types that hold themselves through an option, a list or another variant are fine"

r4 'fn half(n: int) -> option[int] { return if n % 2 == 0 { some(n / 2) } else { none } }\ntest evens {\n  let x = half(4)?\n  expect x == 2\n  expect half(8)? == 4\n}\ntest odd {\n  let x = half(3)?\n  expect x == 2\n}\n' > /dev/null
"$T" --db "$W/r4.db" test 2>&1 | tr '\n' ' ' | grep -q '1 of them failing.*still failing odd: `?` on an option that is `none`' && "$T" --db "$W/r4.db" show odd | grep -q 'let x: int = half(3)?'; reg $? "in a test, ? on an option that is none fails the test, and is shown as ? again"

r4 'fn pick(n: int) -> int {\n  if n > 0 {\n    return n * 2\n  }\n  print("bad")\n  exit(3)\n}\nfn name(n: int) -> text {\n  let t: text = if n == 1 { "one" } else { exit(4) }\n  return match n { 1 { t } else { exit(5) } }\n}\nfn main() {\n  print(name(1) + str(pick(2)))\n  print(pick(0))\n}\n' > /dev/null
"$T" --db "$W/r4.db" run --interp --no-warm > "$W/o" 2>&1; a=$?; CAUDLE_RC_CHECK=1 "$T" --db "$W/r4.db" build -o "$W/exi" > /dev/null 2>&1; "$W/exi" > "$W/o2" 2>&1; [ "$a $?" = "3 3" ] && [ "$(tr '\n' ' ' < "$W/o")" = "one4 bad " ] && cmp -s "$W/o" "$W/o2"; reg $? "exit ends a function that returns a value, and stands where a value is wanted"

r4 'fn rep(n: int) -> text {\n  var s = ""\n  for i in 0..n { s = s + "ab" }\n  return s\n}\ntest long { expect rep(400) + "x" + rep(300) == rep(400) + "y" + rep(300) }\ntest short { expect [1, 2] == [1, 3] }\n' > "$W/o" 2>&1
grep -q 'they first differ at character 802' "$W/o" && grep -q 'bababx.*(1403 characters in all)' "$W/o" && grep -q 'left:  \[1, 2\]' "$W/o" && [ "$(grep 'left:' "$W/o" | wc -c)" -lt 600 ]; reg $? "a failed expect shows long values around where they first differ"

r4 'struct Ix { entries: map[text, list[int]] }\nstruct G { ixs: map[text, Ix], n: int, seen: int }\nfn add(mut g: G, name: text, key: text, id: int) {\n  let ix = g.ixs[name]\n  let old = get(ix.entries, key, [])\n  g.ixs[name].entries[key] = old + [id]\n  g.n += 1\n}\nfn add_held(mut g: G, name: text, key: text, id: int) {\n  let ix = g.ixs[name]\n  g.ixs[name].entries[key] = [id]\n  g.seen += len(ix.entries)\n}\nfn main() {\n  var g = G { ixs: {"a": Ix { entries: {} }}, n: 0, seen: 0 }\n  for i in 0..3000 { add(g, "a", "k" + str(i % 1000), i) }\n  let f = |x: int| x + g.n\n  let h = f\n  print(str(g.n) + " " + str(f(1)) + " " + str(len(g.ixs["a"].entries["k7"])))\n  if args() == ["held"] {\n    for i in 0..600 { add_held(g, "a", "h" + str(i), i) }\n    print(g.seen)\n  }\n  print(h(2))\n}\n' > /dev/null
both "3000 3001 3 3002 "; a=$?
CAUDLE_RC_CHECK=1 "$T" --db "$W/r4.db" build -o "$W/early" > /dev/null 2>&1; "$T" --db "$W/r4.db" warm > /dev/null 2>&1
CAUDLE_RC_CHECK=1 CAUDLE_RC_STATS=1 CAUDLE_COPY_STATS=1 "$W/early" > "$W/o" 2>&1; CAUDLE_COPY_STATS=1 "$T" --db "$W/r4.db" run > "$W/o2" 2>&1
[ $a = 0 ] && grep -q '^\[copies\] 0 values' "$W/o" && grep -q ' 0 never freed' "$W/o" && grep -q '^\[copies\] 0 values' "$W/o2"; reg $? "a local is let go after the last line that names it: a leftover one copies nothing"
CAUDLE_MAP_WHOLE=1 "$T" --db "$W/r4.db" run --lines -- held > "$W/o" 2>&1
grep -q 'items copied because a value about to be changed was held somewhere else too' "$W/o" && sed -n '/items copied/,$p' "$W/o" | sed -n 2p | grep -q 'add_held, line 3: g.ixs\[name\].entries\[key\] = \[id\]'; reg $? "run --lines names the line that copied the most"

r4 'struct P { n: int, s: text }\nfn main() {\n  var t = 0\n  var p = P { n: 1, s: "" }\n  var m = 5\n  var xs = [4, 5]\n  for x in xs {\n    t += x\n    t = t - x - 1\n    t = x + t\n    p.n *= x + 1\n    p.s += "a"\n    m |= 8\n    m = m % 3\n    t = t - (x - 1)\n  }\n  xs[0] -= 2\n  print(str(t) + " " + str(p.n) + p.s + " " + str(m) + " " + str(xs[0]))\n}\n' > /dev/null
"$T" --db "$W/r4.db" show main > "$W/o"; both "0 30aa 0 2 " && grep -q '^    t += x$' "$W/o" && grep -q '^    t = t - x - 1$' "$W/o" && grep -q '^    t = x + t$' "$W/o" && grep -q '^    p.n \*= x + 1$' "$W/o" && grep -q '^    p.s += "a"$' "$W/o" && grep -q '^    m |= 8$' "$W/o" && grep -q '^    m %= 3$' "$W/o" && grep -q '^    t -= x - 1$' "$W/o" && grep -q '^  xs\[0\] -= 2$' "$W/o"; reg $? "a compound assignment is shown as one, and only what is one"
"$T" --db "$W/r4.db" replace 'var t = 0' 'var t = 1' > "$W/o" 2>&1; a=$?; "$T" --db "$W/r4.db" replace 'zzz' 'y' > "$W/o2" 2>&1
[ "$a $?" = "1 1" ] && grep -q 'the line most like it is in `main`' "$W/o" && grep -q '^    var t: int = 0$' "$W/o" && ! grep -q 'most like' "$W/o2" && "$T" --db "$W/r4.db" replace 't += x' 't += x * 1' | grep -q '+ t += x \* 1'; reg $? "replace that finds nothing fails and shows the nearest line as show prints it"

r4 'fn helper_one(x: int) -> int { return x }\nfn main() {\n  print(helper_on(2))\n}\n' > "$W/o" 2>&1; r4 'fn main() { print(trim_end("a ") + fmt::fixd(1.5, 1)) }\n' > "$W/o2" 2>&1; r4 'fn main() { print(zzzz(1)) }\n' > "$W/o3" 2>&1
grep -q 'unknown function `helper_on`; did you mean `helper_one`?' "$W/o" && grep -q 'unknown function `trim_end`; here that is `trim_right(t)`' "$W/o2" && grep -q 'unknown function `zzzz`$' "$W/o3"; reg $? "an unknown function is answered with the name it has here, or one a letter away"
r4 'fn main() { print(fmt::fixd(1.5, 1)) }\n' | grep -q 'unknown function `fmt::fixd`; did you mean `fmt::fixed`?'; reg $? "a near name in the library is offered as it is written"

r4 'struct P { var: int, for: text, if: list[int] }\nenum E { Var(var: text, in: int), Lit(n: int) }\nfn name(e: E) -> text {\n  return match e { Var(v, i) { v + str(i) } Lit(n) { str(n) } }\n}\nfn main() {\n  var p = P { var: 1, for: "a", if: [2] }\n  p.var += 1\n  p.for = p.for + "b"\n  push(p.if, 3)\n  print(str(p.var) + p.for + str(len(p.if)) + name(E.Var("x", 4)))\n}\n' > /dev/null
both "2ab2x4 "; a=$?; "$T" --db "$W/r4.db" add-field P 'while: int' --default 7 > /dev/null 2>&1 && "$T" --db "$W/r4.db" show main | grep -q 'if: \[2\], while: 7 }' && [ $a = 0 ] && printf 'fn bad(var: int) -> int { return var }\n' | "$T" --db "$W/r4.db" put 2>&1 | grep -q 'found `var`, which is a reserved word'; reg $? "a reserved word can name a field, and still not a variable"

r4 'fn f() -> (int, int) { return (1, 2) }
fn main() {
  var a = 0
  var b = 0
  (a, b) = f()
}' > "$W/out" 2>&1
grep -q "several variables cannot be assigned at once" "$W/out"
reg $? "assigning to a tuple of variables is refused with what to write instead"
r4 'struct P { x: int, name: text }
fn main() {
  var m: map[text, int] = {}
  var n: map[text, int] = {}
  m["a"] = 1
  m["b"] = 2
  n["b"] = 2
  n["a"] = 1
  let lo = -9223372036854775807 - 1
  var c: map[text, list[P]] = {}
  for w in split("x y x z y x", " ") {
    if has(c, w) { c[w] = c[w] + [P { x: len(c[w]), name: w }] } else { c[w] = [P { x: 0, name: w }] }
    if has(c, w) { remove(c, w); c[w] = [P { x: 7, name: w + w }] }
  }
  var k: map[int, int] = {}
  for i in 0..2000 { if has(k, i % 7) { k[i % 7] = k[i % 7] + i } else { k[i % 7] = 1 }; if i % 500 == 3 { remove(k, 3) } }
  print(str(m == n) + " " + str(abs(lo) == lo) + " " + str(lo / -1 == lo) + " " + str(lo % -1) + " " + str(len(c)) + c["x"][0].name + " " + str(k[3]) + " " + str(k[0]) + " " + str(has(k, 9)))
}' > /dev/null
both "true true true 0 3xx 122956 285286 false "
reg $? "map equality ignores order; the lowest int wraps under abs and / -1; a key asked for again after a removal or a change is found afresh"
r4 'struct Acct { cents: int }\nfn total(a: Acct) -> int { return a.cents + 0 }\nfn fee(a: Acct) -> int { return a.cents / 100 }\ntest sums { expect total(Acct { cents: 500 }) + fee(Acct { cents: 500 }) == 505 }\n' > /dev/null
"$T" --db "$W/r4.db" replace 'a.cents / 100' 'a.cents / 50' 'a.cents + 0' 'a.cents + 5' '== 505' '== 515' > "$W/out" 2>&1
grep -q "3 definition(s)" "$W/out" && grep -q "1 pass" "$W/out" && "$T" --db "$W/r4.db" show fee | grep -q "a.cents / 50" && "$T" --db "$W/r4.db" show total | grep -q "a.cents + 5"
reg $? "replace with three pairs is one write: the test that needs all of them passes, once"
"$T" --db "$W/r4.db" replace 'a.cents / 50' 'a.cents / 25' 'no such text' 'x' > "$W/out" 2>&1
[ $? = 1 ] && grep -q "pair 2 of 2" "$W/out" && "$T" --db "$W/r4.db" show fee | grep -q "a.cents / 50"
reg $? "replace with a pair that matches nothing changes nothing and says which pair"
r4 'enum Cmd { Add(n: int), Skip }\nfn main() {\n  var table: list[int] = []\n  for i in 0..50000 { push(table, i) }\n  match some(1) {\n    some(v) {\n      let before = table\n      print(len(before))\n      push(table, v)\n    }\n    none { }\n  }\n  for x in [1, 2] {\n    let before2 = table\n    print(len(before2))\n    push(table, x)\n  }\n  for c in [Cmd.Add(4), Cmd.Skip] {\n    match c {\n      Add(n) {\n        let held = table\n        let k = len(held) + n\n        push(table, k)\n      }\n      else {\n        let held2 = table\n        print(len(held2))\n        push(table, 0)\n      }\n    }\n  }\n  var m: map[text, int] = {}\n  m["k"] = 1\n  m["k"] += 2\n  m["k"] = m["k"] * 3\n  print(len(table) + m["k"])\n}\n' > /dev/null
both "50000 50001 50002 50004 50014 "; a=$?
CAUDLE_RC_CHECK=1 "$T" --db "$W/r4.db" build -o "$W/early2" > /dev/null 2>&1
CAUDLE_RC_CHECK=1 CAUDLE_RC_STATS=1 CAUDLE_COPY_STATS=1 "$W/early2" > "$W/o" 2>&1
[ $a = 0 ] && grep -q '^\[copies\] 0 values' "$W/o" && grep -q ' 0 never freed' "$W/o" && "$T" --db "$W/r4.db" show main | grep -q 'm\["k"\] += 2' && "$T" --db "$W/r4.db" show main | grep -q 'm\["k"\] \*= 3'
reg $? "a local in a for-each body or a match arm is let go after its last use too; m[k] += v is shown as written"
r4 'test far {\n  var a: list[int] = []\n  for i in 0..900 { push(a, i) }\n  var b = a\n  b[899] = 0\n  expect a == b\n}\n' > "$W/o" 2>&1
grep -q "both sides begin: \[0, 1, 2" "$W/o" && grep -q "expect on smaller parts" "$W/o" && ! grep -q "first differ at character" "$W/o"
reg $? "a failed expect whose sides differ past what is written out says so, not where"
r4 'struct Ix { rows: list[int] }\nstruct Tb { ixs: list[Ix] }\nfn put(mut t: Tb, x: int) {\n  let p = t.ixs[0]\n  if len(p.rows) > 1000000 { return }\n  push(t.ixs[0].rows, x)\n}\nfn main() {\n  var t = Tb { ixs: [Ix { rows: [] }] }\n  for i in 0..3000 { put(t, i) }\n  print(len(t.ixs[0].rows))\n}\n' > /dev/null
CAUDLE_COPY_STATS=1 "$T" --db "$W/r4.db" run --interp --no-warm > "$W/o" 2>&1
grep -q '^3000$' "$W/o" && grep -q '^\[copies\] 0 values' "$W/o"
reg $? "the interpreter lets a local go after its last use too: no copies where compiled code makes none"
r4 'struct P { a: list[int], b: list[int] }\nfn f(mut x: list[int], mut y: P) { push(x, 1) }\nfn g(mut x: list[int], mut y: list[int]) { push(x, 1) }\nfn main() {\n  var p = P { a: [], b: [] }\n  var ps = [p]\n  f(p.a, p)\n  g(p.a, p.a)\n  g(ps[0].a, ps[0].b)\n}\n' > "$W/o" 2>&1
[ "$(grep -c 'twice as something it changes' "$W/o")" = 3 ]
reg $? "a field and its whole, the same field twice, and fields of a list item are still refused as two mut arguments"
r4 'fn show(p: option[(int, text)]) -> text {\n  match p {\n    some(q) { return str(q.0) + q.1 }\n    none { return "-" }\n  }\n}\nfn main() {\n  var m: sorted::Map[text] = sorted::new()\n  var x = 5\n  for i in 0..3000 {\n    x = (x * 1103515245 + 12345) % 2147483648\n    sorted::set(m, x % 5000, "v" + str(i % 7))\n    if i % 3 == 0 { sorted::remove(m, (x / 7) % 5000) }\n  }\n  let held = m\n  sorted::set(m, -1, "low")\n  sorted::remove(m, sorted::keys(m)[5])\n  let ks = sorted::keys(m)\n  var ok = sorted::size(m) == len(ks) && len(sorted::values(m)) == len(ks)\n  for i in 1..len(ks) { if ks[i - 1] >= ks[i] { ok = false } }\n  var t: sorted_text::Map[int] = sorted_text::new()\n  for w in split("pear fig apple fig kiwi", " ") { sorted_text::set(t, w, sorted_text::get(t, w, 0) + 1) }\n  print(str(ok) + " " + show(sorted::first(m)) + " " + show(sorted::first(held)) + " " + str(sorted::size(held) - sorted::size(m)) + " " + str(len(sorted::range(m, 100, 200)) == len(filter(ks, |k| k >= 100 && k < 200))) + " " + show(sorted::at_or_after(m, 5001)) + " " + str(sorted::has(m, -1)) + str(sorted::has(held, -1)) + " " + join(sorted_text::keys(t), ",") + " " + str(value_or(sorted_text::find(t, "fig"), 0)))\n}\n' > /dev/null
both "true -1low 5v4 0 true - truefalse apple,fig,kiwi,pear 2 "
reg $? "sorted maps: keys in order, range, nearest, a held copy unchanged; text keys"
r4 'fn main() {\n  let b = float_bits(1.5)\n  let z = float_bits(-0.0)\n  print(str(b) + " " + str(bits_float(b)) + " " + str(z == float_bits(0.0)) + " " + str(bits_float(z) == 0.0) + " " + str(bits_float(float_bits(0.1) + 1) > 0.1) + " " + str(float_bits(bits_float(9218868437227405312)) == 9218868437227405312))\n}\n' > /dev/null
both "4609434218613702656 1.5 false true true true "
reg $? "float_bits and bits_float give a float's bits and take them back"
r4 'struct T { cells: map[int, text] }\nfn read(t: T, k: int) -> text { return t.cells[k] + "!" }\nfn main() {\n  var t = T { cells: {} }\n  t.cells[0] = "a"\n  print(read(t, 0))\n}\n' > /dev/null
r4x() { printf '%b' "$1" | "$T" --db "$W/r4.db" put 2>&1; }
r4x 'struct T { cells: list[text] }\nfn main() {\n  var t = T { cells: ["z"] }\n  t.cells[0] = "a"\n  print(read(t, 0))\n}\n' > "$W/o" 2>&1
grep -q "rechecked 1 dependent" "$W/o" && [ "$("$T" --db "$W/r4.db" run 2>&1)" = "a!" ]
reg $? "a stored definition that only its stored form makes wrong (m[k] on what is now a list) is read again as written"
r4 'fn main() {\n  var m: sorted::Map[text] = sorted::new()\n  for i in 0..500 { sorted::set(m, i * 3, "v" + str(i)) }\n  var p = sorted::seek(m, 100)\n  var n = 0\n  var t = 0\n  while sorted::more(m, p) && sorted::key(m, p) < 400 {\n    n += 1\n    t += sorted::key(m, p) + len(sorted::value(m, p))\n    sorted::step(m, p)\n  }\n  var all = 0\n  var q = sorted::start(m)\n  while sorted::more(m, q) { all += 1; sorted::step(m, q) }\n  var e: sorted_text::Map[int] = sorted_text::new()\n  print(str(n) + " " + str(t) + " " + str(all) + " " + str(sorted::more(m, sorted::seek(m, 5000))) + str(sorted_text::more(e, sorted_text::start(e))) + " " + str(len(sorted::range(m, 100, 400))))\n}\n' > /dev/null
both "100 25384 500 falsefalse 100 "
reg $? "walking a sorted map from a key with a place"
r4 'fn main() {\n  var a: sorted::Map[int] = sorted::new()\n  var b: sorted::Map[int] = sorted::new()\n  for i in 0..300 { sorted::set(a, i, i * 2) }\n  for i in 0..300 { sorted::set(b, 299 - i, (299 - i) * 2) }\n  var c = b\n  sorted::set(c, 7, 0)\n  print(str(sorted::same(a, b)) + " " + str(sorted::same(a, c)))\n}\n' > /dev/null
both "true false "
reg $? "sorted::same compares what two sorted maps hold, however they were filled"
printf 'fn main() {\n  var a: sorted::Map[int] = sorted::new()\n  let b = a\n  print(a == b)\n}\n' > "$W/sq.cdl"
rm -rf "$W/sq.db"; "$T" --db "$W/sq.db" put "$W/sq.cdl" 2>&1 | grep -q "sorted::same(a, b)"
reg $? "== on a sorted map is refused, naming sorted::same"
r4 'fn alpha(x: int) -> int {\n  return x + 1\n}\nfn main() {\n  print(alpha(1))\n}\n' > /dev/null
"$T" --db "$W/r4.db" replace 'x + 1' 'x + 2' 'x + 2' 'x + 1' > "$W/o" 2>&1
grep -q "a later pair puts back" "$W/o" && [ "$("$T" --db "$W/r4.db" run 2>&1)" = "2" ]
reg $? "replace pairs that undo each other say so and change nothing"
"$T" --db "$W/r4.db" replace 'zzz1' 'a' 'zzz2' 'b' > "$W/o" 2>&1
grep -q "pair 1 of 2; no pair matched anything" "$W/o"
reg $? "replace with no pair matching says so"
printf 'fn main() {\n  var m: map[float, int] = {}\n  print(len(m))\n}\n' > "$W/kf.cdl"
rm -rf "$W/kf.db"; "$T" --db "$W/kf.db" put "$W/kf.cdl" 2>&1 | grep -q "float_bits(x)"
reg $? "a float as a map key is refused, naming float_bits"
printf 'fn main() {\n  var m: map[(int, map[int, int]), int] = {}\n  print(len(m))\n}\n' > "$W/kf.cdl"
rm -rf "$W/kf.db"; "$T" --db "$W/kf.db" put "$W/kf.cdl" 2>&1 | grep -q "is or holds a map"
reg $? "a key that holds a map is refused"
printf 'enum Color { Red, Green }\nfn main() {\n  let c = Red\n  print(1)\n}\n' > "$W/kf.cdl"
rm -rf "$W/kf.db"; "$T" --db "$W/kf.db" put "$W/kf.cdl" 2>&1 | grep -q 'written with its enum, `Color.Red`'
reg $? "a bare variant with no fields names the form with its enum"
r4 'struct P { x: int, y: int }\nfn show_all(ps: list[P]) -> text {\n  return str(ps)\n}\nfn main() {\n  print(show_all([P { x: 1, y: 2 }]))\n}\n' > /dev/null
both "[P { x: 1, y: 2 }] "
reg $? "str of a list of structs"
"$T" --db "$W/r4.db" add-field P 'z: int' --default 7 > "$W/o" 2>&1
[ "$("$T" --db "$W/r4.db" run 2>&1)" = "[P { x: 1, y: 2, z: 7 }]" ] && [ "$("$T" --db "$W/r4.db" run --interp --no-warm 2>&1)" = "[P { x: 1, y: 2, z: 7 }]" ] && "$T" --db "$W/r4.db" show show_all | grep -q "return str(ps)"
reg $? "str of a struct follows a field added later, and show prints it as written"
printf 'fn main() {\n  print([1, 2])\n}\n' > "$W/kf.cdl"
rm -rf "$W/kf.db"; "$T" --db "$W/kf.db" put "$W/kf.cdl" > /dev/null 2>&1 && [ "$("$T" --db "$W/kf.db" run 2>&1)" = "[1, 2]" ]
reg $? "print of a list writes it as str does"
printf 'fn main() {\n  print(1, main)\n}\n' > "$W/kf.cdl"
rm -rf "$W/kf.db"; "$T" --db "$W/kf.db" put "$W/kf.cdl" 2>&1 | grep -q 'cannot write a value of type fn()'
reg $? "print of a function is refused"
printf 'fn main() {\n  let n = 2\n  print("a" + " " + str(n), [n])\n}\n' > "$W/kf.cdl"
rm -rf "$W/kf.db"; "$T" --db "$W/kf.db" put "$W/kf.cdl" > /dev/null 2>&1 && "$T" --db "$W/kf.db" show main | grep -qF 'print("a", n, [n])' && "$T" --db "$W/kf.db" show main | "$T" --db "$W/kf.db" put 2>&1 | grep -q "unchanged"
reg $? "print of several values is shown as written and reads back"
printf 'fn main() {\n  let f = |x: int| x + 1\n  print(str([f]))\n}\n' > "$W/kf.cdl"
rm -rf "$W/kf.db"; "$T" --db "$W/kf.db" put "$W/kf.cdl" 2>&1 | grep -q 'it holds a function'
reg $? "str of a value holding a function is refused"
r4 'struct S { a: int, b: float }\nenum E { X(v: int, w: int), Y }\nfn main() {\n  var m: map[S, int] = {}\n  for i in 0..40 { m[S { a: i, b: 0.5 }] = i }\n  var n: map[E, int] = {E.X(1, 2): 3, E.Y: 4, E.X(5, 6): 7}\n  var t = 0\n  for k in keys(m) { t += k.a + m[k] }\n  var u = 0\n  for k in keys(n) { u += n[k] }\n  print(str(t) + " " + str(u) + " " + str(keys(m)[3]) + " " + str(keys(n)))\n}\n' > /dev/null
both "1560 14 S { a: 3, b: 0.5 } [E.X(1, 2), E.Y, E.X(5, 6)] "
reg $? "keys of a map keyed by structs of numbers alone"
r4 'enum Tag { Plain, Num(n: int) }\nstruct Key { t: Tag, name: text }\nfn count(m: map[Key, int]) -> int { return len(m) }\nfn main() {\n  let m: map[Key, int] = {}\n  print(count(m))\n}\n' > /dev/null
r4x 'enum Tag { Plain, Num(n: big) }\n' > "$W/o" 2>&1
grep -q "error in fn .count." "$W/o" && grep -q "nothing was changed" "$W/o" && "$T" --db "$W/r4.db" check 2>&1 | grep -q "^ok"
reg $? "a type inside a map key changed into what cannot be a key is refused, naming the users of the map"
r4 'enum E1 { N, I(v: int) }\nstruct Box[T] { v: T }\nfn main() {\n  let b = Box { v: E1.N }\n  print(b == Box { v: E1.I(1) })\n}\n' > /dev/null
both "false "
reg $? "a variant with no fields of a plain enum says the type of a struct's field"
r4 'fn main() {\n  var m: map[option[int], int] = {some(1): 1}\n  m[some(1)] += 5\n  let o: option[int] = none\n  m[o] = 2\n  m[o] *= 4\n  print(str(m))\n}\n' > /dev/null
both "{some(1): 6, none: 8} "
reg $? "compound assignment to a map item whose key is written some(x)"
r4 'struct P { x: int, y: int }\nfn at(g: map[(int, int), int], x: int, y: int) -> int {\n  if has(g, (x, y)) { return g[(x, y)] }\n  return -1\n}\nfn main() {\n  var g: map[(int, int), int] = {}\n  var ps: map[P, text] = {}\n  for i in 0..60 {\n    g[(i, -i)] = i\n    ps[P { x: i, y: 1 }] = "p" + str(i)\n  }\n  let k = (7, -7)\n  let q = P { x: 9, y: 1 }\n  var t = 0\n  for i in 0..70 { t += at(g, i, -i) }\n  print(str(t) + " " + str(g[k]) + " " + str(has(g, k)) + str(has(g, (7, 7))) + " " + ps[q] + " " + str(has(ps, P { x: 60, y: 1 })) + " " + ps[P { x: 0, y: 1 }])\n}\n' > /dev/null
both "1760 7 truefalse p9 false p0 "
reg $? "lookups by a key of numbers alone (made without a block in built programs)"
r4 'struct Leaf { t: text }\nfn mk() -> list[Leaf] { return [Leaf { t: "a" }] }\nfn g() -> text { return str(mk()) }\nfn main() { print(g()) }\n' > /dev/null
"$T" --db "$W/r4.db" warm > /dev/null 2>&1
r4x 'struct Leaf { t: int }\nfn mk() -> list[Leaf] { return [Leaf { t: 5 }] }\n' > "$W/o" 2>&1
grep -q "rechecked 1 dependent(s): g" "$W/o" && [ "$("$T" --db "$W/r4.db" run 2>&1)" = "[Leaf { t: 5 }]" ] && [ "$("$T" --db "$W/r4.db" run --mix 1 2>&1)" = "[Leaf { t: 5 }]" ]
reg $? "str follows a type changed under a function that never names it, in compiled code too"
"$T" --db "$W/r4.db" mv Leaf Twig > /dev/null 2>&1
[ "$("$T" --db "$W/r4.db" run 2>&1)" = "[Twig { t: 5 }]" ] && [ "$("$T" --db "$W/r4.db" run --interp --no-warm 2>&1)" = "[Twig { t: 5 }]" ]
reg $? "str follows a renamed type"
r4x 'struct Twig { t: int, f: option[fn() -> int] }\nfn mk() -> list[Twig] { return [Twig { t: 5, f: none }] }\n' > "$W/o" 2>&1
grep -q "error in fn .g." "$W/o" && "$T" --db "$W/r4.db" check 2>&1 | grep -q "^ok"
reg $? "a type str writes changed into one holding a function is refused, naming the user"
printf 'enum Nest[T] { Leaf(v: T), Deeper(n: Nest[(T, T)]) }\nfn main() {\n  let n: Nest[int] = Nest.Leaf(1)\n  print(str(n))\n}\n' > "$W/kf.cdl"
rm -rf "$W/kf.db"; "$T" --db "$W/kf.db" put "$W/kf.cdl" 2>&1 | grep -q "ever larger types"
reg $? "str of a type that grows inside itself is refused, not followed for ever"
r4 'scope geo\nstruct P { x: int }\nenum S { Dot, At(p: P) }\nscope\nfn main() {\n  print(str([geo::S.At(geo::P { x: 1 }), geo::S.Dot]) + " " + str([from_bytes([65, 245, 128, 128, 1, 195])]))\n}\n' > /dev/null
both '[geo::S.At(geo::P { x: 1 }), geo::S.Dot] ["A\xf5\x80\x80\x01\xc3"] '
reg $? "str names scoped types in full and writes bytes that are not UTF-8 as escapes"
r4 'fn f(x: int) -> int {\n  return x + 1\n}\nfn main() {\n  print(f(1))\n}\n' > /dev/null
"$T" --db "$W/r4.db" replace 'x + 1' 'x + 10' > /dev/null 2>&1
r4x 'fn f(x: int) -> int {\n  return x + 1\n}\nfn main() {\n  print(f(1))\n}\n' > "$W/o" 2>&1
grep -q 'note: this put set `f` back' "$W/o" && ! r4x 'fn f(x: int) -> int {\n  return x + 1\n}\n' | grep -q "note: this put"
reg $? "put says when it sets a definition back to what it was before a replace, once"
printf 'fn main() {\n  var a: sorted::Map[int] = sorted::new()\n  print(contains([a], a))\n}\n' > "$W/kf.cdl"
rm -rf "$W/kf.db"; "$T" --db "$W/kf.db" put "$W/kf.cdl" 2>&1 | grep -q "contains. compares items with"
reg $? "contains on a list of sorted maps is refused"
r4 'struct S { a: int }\nfn half(s: S) -> text { return str(s.a / 2) }\nfn main() { print(half(S { a: 7 })) }\n' > /dev/null
"$T" --db "$W/r4.db" replace 'a: int' 'a: float' 'S { a: 7 }' 'S { a: 7.0 }' > /dev/null 2>&1
"$T" --db "$W/r4.db" replace 'a: float' 'a: int' 'S { a: 7.0 }' 'S { a: 7 }' > "$W/o" 2>&1
grep -q "error in fn .half." "$W/o" && [ "$("$T" --db "$W/r4.db" run 2>&1)" = "3.5" ]
reg $? "a definition with a number conversion worked out for it is not silently read again when the type changes back"
r4 'struct S { a: int, b: float }\nfn main() {\n  let s = S { a: 1, b: -0.0 }\n  print(s.a)\n}\n' > /dev/null
"$T" --db "$W/r4.db" rm-field S b > "$W/o" 2>&1; [ "$("$T" --db "$W/r4.db" run 2>&1)" = "1" ]
reg $? "rm-field where a dropped value is a negative float"
printf 'fn count(lines: list[text]) -> int {\n  return len(lines("a"))\n}\nfn main() {\n  print(count([]))\n}\n' > "$W/kf.cdl"
rm -rf "$W/kf.db"; "$T" --db "$W/kf.db" put "$W/kf.cdl" 2>&1 | grep -q "is the variable or parameter of that name"
reg $? "calling a library function hidden by a parameter of its name says so"
r4 'struct U {}\nfn one[K](k: K) -> int {\n  var m: map[K, int] = {}\n  let before = has(m, k)\n  m[k] = 1\n  m[k] += 1\n  return m[k] + len(m)\n}\n// (Refused where the call names the float; not seen through a second function.)\nfn two[K](k: K) -> int { return one(k) }\nfn main() {\n  print(str(two(1.5)) + " " + str(two(-0.0)) + " " + str(one(7)) + " " + str(one("t")) + " " + str(U {}))\n}\n' > /dev/null
both "3 3 3 3 U {} "
reg $? "a function written for any key type reached with a float; str of a struct with no fields"
r4 'fn main() {\n  let ws = ["pear", "", "fig", "figs", "fig"]\n  let part = "fi" + "g"\n  let bs = [big(3), big(4)]\n  print(str(index_of(ws, part)) + " " + str(index_of(ws, "")) + " " + str(index_of(ws, "figs")) + " " + str(contains(ws, "pea")) + str(contains(ws, "pear")) + " " + str(index_of(bs, big(2) + big(2))) + " " + str(index_of([[1], [2]], [2])) + " " + str(index_of([some("a"), none], none)))\n}\n' > /dev/null
both "2 1 3 falsetrue 1 1 1 "
reg $? "index_of and contains on lists of texts, bigs, lists and options"
r4 'fn main() {\n  let f: fn(text) -> int = len\n  print(str(map(["a", "bcd"], len)) + str(f("xy")))\n}\n' > /dev/null
"$T" --db "$W/r4.db" show main > "$W/fn1.cdl"; grep -q 'map(\["a", "bcd"\], len)' "$W/fn1.cdl" && grep -q '= len$' "$W/fn1.cdl" && "$T" --db "$W/r4.db" put "$W/fn1.cdl" 2>&1 | grep -q "unchanged" \
  && "$T" --db "$W/r4.db" show --stored main > "$W/fn2.cdl" && "$T" --db "$W/r4.db" put "$W/fn2.cdl" 2>&1 | grep -q "unchanged" \
  && r4x 'fn len(t: text) -> int {\n  return 99\n}\n' > /dev/null && [ "$("$T" --db "$W/r4.db" run --interp --no-warm 2>&1)" = "[1, 3]2" ]
reg $? "a built-in named as a value is shown as its name, goes back unchanged in both forms, and keeps its meaning when a definition takes the name"
printf 'struct P { x: int }\nfn h(n: int) -> int {\n  return n * 3\n}\nfn main() {\n  print(h(P { x: 2 }.x))\n}\n' > "$W/ue.cdl"
rm -rf "$W/ue.db"; "$T" --db "$W/ue.db" put "$W/ue.cdl" > /dev/null 2>&1
"$T" --db "$W/ue.db" add-field P 'z: int' --default 0 > /dev/null 2>&1; "$T" --db "$W/ue.db" add-field P 'w: int' --default 0 > /dev/null 2>&1
"$T" --db "$W/ue.db" replace 'n * 3' 'n * 4' > /dev/null 2>&1; "$T" --db "$W/ue.db" replace 'n * 4' 'n * 5' | head -1 > /dev/null 2>&1
"$T" --db "$W/ue.db" put "$W/ue.cdl" 2>&1 | grep -q 'note: this put set `P`, `h`, `main` back' && ! "$T" --db "$W/ue.db" put "$W/ue.cdl" 2>&1 | grep -q "note: this put"
reg $? "putting an old file after several edits of one definition, the last cut off by a closed pipe, is noted once"
r4 'enum One { A, B }\nstruct U {}\nfn mk() -> U {\n  return U {}\n}\nfn main() {\n  print(len(filter([One.A, One.B, One.A], |u| u == One.A)))\n}\n' > /dev/null
both "2 " && "$T" --db "$W/r4.db" show mk | grep -q 'return U {}$'
reg $? "a function written in place over a list of variants that hold nothing; show of a struct with no fields"
r4 'fn g(min: fn(int, int) -> int) -> int {\n  let h: fn(int, int) -> int = |a: int, b: int| @min(a, b)\n  return h(1, 2) + @len([min(1, 2)])\n}\nfn main() {\n  print(g(max))\n}\n' > /dev/null
"$T" --db "$W/r4.db" show g > "$W/at.cdl"; grep -q '@min(a, b)' "$W/at.cdl" && grep -q ' len(\[min(1, 2)\])' "$W/at.cdl" && "$T" --db "$W/r4.db" put "$W/at.cdl" 2>&1 | grep -q unchanged && both "2 "
reg $? "show keeps the @ of a built-in where a variable of the definition has its name"
r4 'fn main() {\n  var ll = [[3, 1], [2, 0]]\n  var st = [0]\n  sort_by(ll[pop(st)], |a, b| a < b)\n  print(str(ll))\n}\n' 2>&1 | grep -q "sorts a variable, a field or an item of one"
reg $? "sort_by with a function written in place is refused where the place would be worked out twice"
printf 'struct Basket { count: int, name: text }\nfn total(b: Basket) -> int {\n  return b.count\n}\nfn main() {\n  print(total(Basket { count: 2, name: "a" }))\n}\n' > "$W/rf.cdl"
rm -rf "$W/rf.db"; "$T" --db "$W/rf.db" put "$W/rf.cdl" > /dev/null 2>&1
[ -z "$("$T" --db "$W/rf.db" rm-field Basket count 2>/dev/null)" ] && "$T" --db "$W/rf.db" rm-field Basket name 2>&1 | grep -q "loses .name."
reg $? "a refused rm-field says nothing of success"
r4 'fn count(t: text, p: text) -> int {\n  var n = 0\n  for i in 0..len(t) + 2 {\n    if starts_with(t, p, i - 1) { n += 1 }\n  }\n  return n\n}\nfn main() {\n  print(str(count("abcabca", "abc")) + " " + str(count("aaa", "")) + " " + str(starts_with("abc", "c", 2)) + str(starts_with("abc", "cd", 2)) + str(starts_with("abc", "", 3)) + str(starts_with("abc", "", 4)) + str(starts_with("abc", "a", -1)) + str(starts_with("abc", "ab")))\n}\n' > /dev/null
both "2 4 truefalsetruefalsefalsetrue "
reg $? "starts_with at a position, inside and outside the text"
r4 'fn cmp(a: int, b: int) -> bool {\n  return a < b\n}\nfn srt(mut xs: list[int], cmp: fn(int, int) -> bool) {\n  sort_by(xs, cmp)\n}\nfn main() {\n  var xs = [5, 1, 4]\n  srt(xs, |a, b| a > b)\n  let cmp = |a: int, b: int| a > b\n  var ys = [2, 9, 3]\n  sort_by(ys, cmp)\n  print(str(xs) + str(ys))\n}\n' > /dev/null
both "[5, 4, 1][9, 3, 2] "
reg $? "sort_by with a variable or parameter that hides a function of the same name uses the variable"
printf 'struct S { a: int }\nfn g() -> S {\n  return S { a: 1 }\n}\nfn f(n: int) -> int {\n  return len(str(n))\n}\nfn main() {\n  print(g().a + f(2))\n}\n' > "$W/rw.cdl"
rm -rf "$W/rw.db"; "$T" --db "$W/rw.db" put "$W/rw.cdl" > /dev/null 2>&1
[ -z "$("$T" --db "$W/rw.db" add-field S 'c: int' --default nosuch 2>/dev/null)" ] && [ -z "$("$T" --db "$W/rw.db" add-param 'q: int' f --default '"x"' 2>/dev/null)" ] && [ -z "$("$T" --db "$W/rw.db" replace 'len(' 'lenx(' 2>/dev/null)" ] \
  && "$T" --db "$W/rw.db" add-field S 'c: int' --default 0 | grep -q "gains"
reg $? "a refused add-field, add-param or replace says nothing of success"
r4 'fn main() {\n  print(starts_with("abc", "bc", 1))\n}\n' > /dev/null
"$T" --db "$W/r4.db" show main > "$W/sw.cdl"; grep -q 'starts_with("abc", "bc", 1)' "$W/sw.cdl" && "$T" --db "$W/r4.db" put "$W/sw.cdl" 2>&1 | grep -q unchanged && both "true "
reg $? "starts_with at a position is shown as it is written"
r4 'fn main() {\n  var n = 0\n  var xs = [1]\n  while true {\n    n += xs[0]\n  }\n}\n' > /dev/null
"$T" --db "$W/r4.db" run --interp --no-warm --limit 1 2>&1 | grep -q "fault: the time limit of 1 s has passed" && "$T" --db "$W/r4.db" build -o "$W/tl" > /dev/null 2>&1 && { CAUDLE_TIME_LIMIT=1 "$W/tl" 2> "$W/tl.err"; [ $? = 2 ]; } && grep -q "time limit of 1 s" "$W/tl.err" && "$T" --db "$W/r4.db" run --limit 2>&1 | grep -q "takes a number of seconds"
reg $? "a time limit ends a program that does not, as a fault, interpreted and built"
r4 'fn main() {\n  var n = 0\n  while has_line() {\n    let l = read_line()\n    n += len(l)\n    write(l)\n    write("|")\n  }\n  print("")\n  print(n)\n}\n' > /dev/null
[ "$(printf 'ab\r\n\ncde\nlast' | "$T" --db "$W/r4.db" run --interp --no-warm | tr '\n' ' ')" = "ab||cde|last| 9 " ] && "$T" --db "$W/r4.db" build -o "$W/rl" > /dev/null 2>&1 && [ "$(printf 'ab\r\n\ncde\n' | "$W/rl" | tr '\n' ' ')" = "ab||cde| 5 " ] && [ "$("$W/rl" < /dev/null | tr '\n' ' ')" = " 0 " ]
reg $? "input a line at a time, and output with no line break added"
r4 'fn main() {\n  print(read_line())\n}\n' > /dev/null
"$T" --db "$W/r4.db" run --interp --no-warm < /dev/null 2>&1 | grep -q "fault: read_line: there is no more input"
reg $? "read_line past the end is a fault that says to ask has_line"
r4 'struct S { a: int }\nfn helper(s: S) -> int { return s.a }\nfn user(s: S) -> int { return helper(s) }\nfn main() { print(user(S { a: 1 })) }\n' > /dev/null
"$T" --db "$W/r4.db" rm helper 2>&1 | grep -q 'put --rm helper' && printf 'fn main() { print(2) }\n' | "$T" --db "$W/r4.db" put --rm helper 2>&1 | grep -q '`helper` is still used by: user' && printf 'struct S { b: text }\nfn user(s: S) -> int { return len(s.b) }\nfn main() { print(user(S { b: "x" })) }\n' | "$T" --db "$W/r4.db" put --rm helper | grep -q 'fn helper(s: S) -> int (removed)' && [ "$("$T" --db "$W/r4.db" run --interp --no-warm)" = 1 ] && "$T" --db "$W/r4.db" check | grep -q '^ok: all'
reg $? "put --rm removes a definition in the write that stops using it"
r4 'fn note(t: text) {\n  print(t)\n}\nfn check(n: int) {\n  if n < 0 { return note("neg") }\n  print(n)\n}\nfn main() { check(3) }\n' 2>&1 | grep -q 'write the call on its own line and `return` on the next'
reg $? "return of a call in a function that returns nothing says how to write it"
r4 'fn first_long(n: int) -> text {\n  for line in input() {\n    if len(line) > n { return line }\n  }\n  return "-"\n}\nfn main() {\n  var keep: list[text] = []\n  for line in input() {\n    if line == "skip" { continue }\n    if line == "stop" { break }\n    push(keep, line)\n  }\n  print(str(keep))\n  print(first_long(3))\n  for line in input() {\n    print("rest: " + line)\n  }\n  print(len(input()))\n}\n' > /dev/null
printf 'a\nskip\nbb\nstop\nx\nlonger\ny\r\nz' > "$W/il.in"; printf '["a", "bb"]\nlonger\nrest: y\nrest: z\n0\n' > "$W/il.want"
"$T" --db "$W/r4.db" run --interp --no-warm < "$W/il.in" | cmp -s - "$W/il.want" && "$T" --db "$W/r4.db" run --mix 1 < "$W/il.in" | cmp -s - "$W/il.want" && CAUDLE_RC_CHECK=1 "$T" --db "$W/r4.db" build -o "$W/il" > /dev/null 2>&1 && CAUDLE_RC_CHECK=1 CAUDLE_RC_STATS=1 "$W/il" < "$W/il.in" 2> "$W/il.err" | cmp -s - "$W/il.want" && grep -q " 0 never freed" "$W/il.err"
reg $? "a loop over input() reads a line at a time: break, continue and return leave the rest unread"
r4 'struct Level { qty: int, ids: list[int] }\nfn main() {\n  var m: sorted::Map[Level] = sorted::new()\n  for k in 0..50 {\n    sorted::set(m, k, Level { qty: 0, ids: [] })\n  }\n  let empty = Level { qty: 0, ids: [] }\n  for i in 0..20000 {\n    let k = i % 50\n    var lv = sorted::put(m, k, empty)\n    lv.qty += 1\n    push(lv.ids, i)\n    sorted::put(m, k, lv)\n  }\n  print(str(sorted::get(m, 7, empty).qty) + " " + str(len(sorted::get(m, 7, empty).ids)))\n  var t: sorted_text::Map[list[int]] = sorted_text::new()\n  sorted_text::set(t, "a", [1])\n  var l = sorted_text::put(t, "a", [])\n  push(l, 2)\n  sorted_text::put(t, "a", l)\n  print(str(sorted_text::get(t, "a", [])))\n}\n' > /dev/null
both "400 400 [1, 2] " && CAUDLE_RC_CHECK=1 "$T" --db "$W/r4.db" build -o "$W/sp" > /dev/null 2>&1 && CAUDLE_COPY_STATS=1 CAUDLE_RC_CHECK=1 "$W/sp" 2>&1 | grep -q "^\[copies\] 0 values"
reg $? "sorted put exchanges a value, so a list in it is changed without a copy"
r4 'fn report(name: text, n: int) {\n  print("item " + name)\n  write("count ")\n  print(n)\n}\ntest report_prints {\n  expect printed() == ""\n  report("a", 2)\n  expect printed() == "item a\\ncount 2\\n"\n  report("b", 3)\n  expect split(printed(), "\\n")[0] == "item b"\n  expect printed() == ""\n}\ntest report_wrong {\n  report("c", 1)\n  expect printed() == "item c\\ncount 2\\n"\n}\nfn main() {\n  report("x", 1)\n}\n' > "$W/o" 2>&1
grep -q "1 pass, 1 FAIL" "$W/o" && grep -q 'left:  "item c\\ncount 1\\n"' "$W/o" && printf 'fn main() {\n  print(printed())\n}\n' | "$T" --db "$W/r4.db" put 2>&1 | grep -q "is only for tests"
reg $? "a test reads what it has printed with printed()"
r4 'fn h() -> int { return 1 }\nfn main() { print(h()) }\n' > /dev/null
printf 'fn main() { print(1) }\n' | "$T" --db "$W/r4.db" put --rm std::sorted::put 2>&1 | grep -q "the scope .std. is the standard library" && "$T" --db "$W/r4.db" show std::sorted::put > /dev/null 2>&1 && printf 'fn main() { print(1) }\n' | "$T" --db "$W/r4.db" put --rm h --rm h | grep -q "fn h() -> int (removed)" && "$T" --db "$W/r4.db" check | grep -q '^ok: all'
reg $? "put --rm refuses the library, and takes a name given twice as once"
r4 'fn main() {\n  var m: map[int, int] = {}\n  for i in 0..65536 {\n    m[i << 48] = i\n  }\n  var n = 0\n  for i in 0..65536 {\n    if has(m, i << 48) { n += 1 }\n    if has(m, (i << 48) + 1) { n += 1 }\n  }\n  print(n)\n}\n' > /dev/null
[ "$("$T" --db "$W/r4.db" run --interp --no-warm --limit 5 2>&1)" = 65536 ]
reg $? "int keys that differ only in their high bits do not all land in one place"
r4 'fn main() { print(1) }\ntest in_place {\n  let f = || printed()\n  print("z")\n  expect f() == "z\\n"\n}\n' | grep -q "1 pass"
reg $? "printed() inside a function written in place in a test"
r4 'fn main() {\n  print((1, 2.0) < (1, 3.0))\n}\n' 2>&1 | grep -q "on tuples needs every part to be an int, a bool, text or such a tuple"
reg $? "a tuple with a float in it has no order"
# Parallel tasks: a built program on several threads says what the interpreter says.
par_same() {
  "$T" --db "$W/r4.db" build -o "$W/parp" > /dev/null 2>&1 || return 1
  "$T" --db "$W/r4.db" run --interp --no-warm < /dev/null 2>&1 | grep -v '^  at ' > "$W/par1"
  CAUDLE_THREADS=4 "$W/parp" < /dev/null 2>&1 | grep -v '^  at ' > "$W/par2"
  CAUDLE_THREADS=1 "$W/parp" < /dev/null 2>&1 | grep -v '^  at ' > "$W/par3"
  cmp -s "$W/par1" "$W/par2" && cmp -s "$W/par2" "$W/par3" && grep -q "$1" "$W/par2"
}
r4 'fn f(i: int) -> int {\n  print(i)\n  if i % 7 == 0 { eprint("seven " + str(i)) }\n  if i == 13 { fault("thirteen") }\n  if i == 40 { fault("forty") }\n  return i\n}\nfn main() {\n  print(sum(par_map(range(0, 100), f)))\n}\n' > /dev/null
par_same "fault: thirteen" && [ "$(grep -c . "$W/par2")" = 17 ]; reg $? "a fault in a parallel task ends the program as if the tasks ran in order"
r4 'fn f(i: int) -> int {\n  print(i)\n  if i == 9 { exit(3) }\n  return i\n}\nfn main() {\n  print(sum(par_map(range(0, 100), f)))\n}\n' > /dev/null
par_same "^9$" && ! grep -q "^10$" "$W/par2"; reg $? "exit in a parallel task"
r4 'fn f(i: int) -> int {\n  return len(input()) + i\n}\nfn main() {\n  print(sum(par_map(range(0, 100), f)))\n}\n' > /dev/null
par_same "standard input cannot be read inside a parallel task"; reg $? "a parallel task cannot read input"
r4 'context mut n: int = 0\nfn f(i: int) -> int {\n  n += i\n  return n\n}\nfn main() {\n  with n = 0 {\n    print(sum(par_map(range(0, 100), f)))\n  }\n}\n' > /dev/null
par_same "a context was changed inside a parallel task"; reg $? "a parallel task cannot change a context it did not set"
r4 'fn main() {\n  var m: map[int, list[int]] = {}\n  for i in 0..500 { m[i] = [i] }\n  let a = par_map(range(0, 500), |i| m[i][0] + len(m))\n  m[7] = [1, 2]\n  push(m[8], 9)\n  print(sum(a), len(m[7]), len(m[8]), par_run(3, |c: int| [c]))\n}\n' > /dev/null
par_same "374750 2 2 \[\[0\], \[1\], \[2\]\]" && CAUDLE_RC_STATS=1 "$W/parp" 2>&1 | grep -q " 0 never freed"; reg $? "a map shared with tasks is changed afterwards, and everything is freed"
# `caudle watch`: the page, and the state it shows, from a server on this machine.
r4 'struct shop::Item { name: text, cents: int }\nfn shop::total(xs: list[Item]) -> int {\n  return sum_by(xs, |i| i.cents)\n}\ntest shop::adds { expect total([Item { name: "a", cents: 5 }]) == 5 }\ntest shop::wrong { expect total([]) == 1 }\n' > /dev/null
"$T" --db "$W/r4.db" watch --port 0 > "$W/watch.out" 2>&1 &
watcher=$!
for i in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20; do grep -q "open http" "$W/watch.out" && break; sleep 0.2; done
url=$(sed -n 's/.*open \(http[^ ]*\)\/$/\1/p' "$W/watch.out")
curl -s "$url/" | grep -q "<title>caudle watch</title>" \
  && curl -s "$url/state" > "$W/state.json" \
  && grep -q '"name":"shop::total","kind":"fn","sig":"fn shop::total(xs: list\[shop::Item\]) -> int"' "$W/state.json" \
  && grep -q '"users":\["shop::adds","shop::wrong"\],"tests":\["shop::adds"\]' "$W/state.json" \
  && grep -q '"name":"shop::adds".*"test":{"state":"pass"' "$W/state.json" \
  && grep -q '"name":"shop::wrong".*"test":{"state":"fail"' "$W/state.json" \
  && grep -q '"args":"put"' "$W/state.json" \
  && python3 -c 'import json,sys; json.load(open(sys.argv[1]))' "$W/state.json" \
  && [ "$(curl -s -o /dev/null -w '%{http_code}' -H 'Host: other.example' "$url/state")" = 403 ] \
  && [ "$(curl -s -o /dev/null -w '%{http_code}' "$url/nothing")" = 404 ]
reg $? "watch serves the page and the database's state, to this machine only"
v=$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["version"])' "$W/state.json")
( curl -s "$url/state?v=$v" > "$W/state2.json" ) &
asker=$!
sleep 0.5
printf 'fn shop::total(xs: list[Item]) -> int {\n  return sum_by(xs, |i| i.cents) + 1\n}\n' | "$T" --db "$W/r4.db" put > /dev/null 2>&1
wait $asker
curl -s "$url/state" > "$W/state3.json"
grep -q 'i.cents) + 1' "$W/state2.json" && grep -q '"name":"shop::adds".*"test":{"state":"fail"' "$W/state3.json" && grep -q '"name":"shop::wrong".*"test":{"state":"pass"' "$W/state3.json"
reg $? "a page that is waiting is told when a definition is written, and then how its tests stand"
kill $watcher 2> /dev/null; wait $watcher 2> /dev/null
# Files a piece at a time, directories and processes: the same interpreted, compiled and built.
rm -rf "$W/io.db"; "$T" --db "$W/io.db" put tests/io_files.cdl > /dev/null 2>&1
mkdir -p "$W/io1" "$W/io2" "$W/io3"
"$T" --db "$W/io.db" run --interp --no-warm -- "$W/io1" 2>&1 | sed "s|$W/io1|ROOT|g" > "$W/io1.out"
"$T" --db "$W/io.db" run -- "$W/io2" 2>&1 | sed "s|$W/io2|ROOT|g" > "$W/io2.out"
"$T" --db "$W/io.db" build -o "$W/iop" > /dev/null 2>&1 && "$W/iop" "$W/io3" 2>&1 | sed "s|$W/io3|ROOT|g" > "$W/io3.out"
cmp -s "$W/io1.out" tests/io_files.out && cmp -s "$W/io2.out" tests/io_files.out && cmp -s "$W/io3.out" tests/io_files.out
reg $? "files read and written a piece at a time, directories, renaming, processes"
rm -rf "$W/seek.db"; "$T" --db "$W/seek.db" put tests/io_seek.cdl > /dev/null 2>&1; mkdir -p "$W/sk"
want='first|012a 8 89 10|2abc6|4 012a err("cannot truncate the file: No such file or directory")|ok()|'
[ "$("$T" --db "$W/seek.db" run --interp --no-warm -- "$W/sk" 2>&1 | tr '\n' '|')" = "$want" ] && [ "$("$T" --db "$W/seek.db" run -- "$W/sk" 2>&1 | tr '\n' '|')" = "$want" ]
reg $? "seek, sync, truncate and flush"
# Tasks, channels and sockets: a built program, and `caudle run`, which builds one.
# A program with tasks gives the same output interpreted, compiled a
# function at a time (its tasks taking turns), and built (on threads).
ways() {
  for way in "--interp --no-warm" "--no-warm" "" "--built"; do
    [ "$(cd "$W" && CAUDLE_RC_STATS=1 "$T" --db "$W/task.db" run $way --limit 60 2>&1 | sed 's/^\[rc\] [0-9]* blocks made, //')" = "$(cat "$1"; echo "0 never freed")" ] || { echo "  (differs with: run $way)"; return 1; }
  done
}
rm -rf "$W/task.db"; "$T" --db "$W/task.db" put tests/io_tasks.cdl > /dev/null 2>&1
"$T" --db "$W/task.db" build -o "$W/taskp" > /dev/null 2>&1
"$W/taskp" > "$W/task1.out" 2>&1; "$W/taskp" > "$W/task2.out" 2>&1; "$T" --db "$W/task.db" run > "$W/task3.out" 2>&1
"$T" --db "$W/task.db" run --interp --no-warm > "$W/task4.out" 2>&1; "$T" --db "$W/task.db" run --built > "$W/task5.out" 2>&1
cmp -s "$W/task1.out" tests/io_tasks.out && cmp -s "$W/task2.out" tests/io_tasks.out && cmp -s "$W/task3.out" tests/io_tasks.out && cmp -s "$W/task4.out" tests/io_tasks.out && cmp -s "$W/task5.out" tests/io_tasks.out
reg $? "tasks, channels and TCP connections: built, run, interpreted, run --built"
rm -rf "$W/task.db"; "$T" --db "$W/task.db" put tests/io_close.cdl > /dev/null 2>&1
ways "$PWD/tests/io_close.out"
reg $? "a connection closed under a waiting read or accept, and used after it, gives errors"
rm -rf "$W/task.db"; "$T" --db "$W/task.db" put tests/io_share.cdl > /dev/null 2>&1
ways "$PWD/tests/io_share.out"
reg $? "two tasks read one file and one connection; a closed listener ends every accept"
rm -rf "$W/task.db"; "$T" --db "$W/task.db" put tests/io_select.cdl > /dev/null 2>&1
ways "$PWD/tests/io_select.out"
reg $? "chan::select waits on several channels"
rm -rf "$W/http.db"; "$T" --db "$W/http.db" put tests/http_demo.cdl > /dev/null 2>&1
"$T" --db "$W/http.db" run --limit 120 2>&1 | cmp -s - tests/http_demo.out
reg $? "an HTTP server and its clients in one program: routes, large bodies, keep-alive, limits, curl"
r4 'fn main() {\n  let c: chan::Chan[int] = chan::new()\n  let d: chan::Chan[int] = chan::new()\n  let t = task::spawn(|| chan::recv(c))\n  print(chan::recv(d))\n}\n' > /dev/null
"$T" --db "$W/r4.db" run --interp --no-warm --limit 20 2>&1 | grep -q "would wait for ever" && "$T" --db "$W/r4.db" run --limit 20 2>&1 | grep -q "would wait for ever"
reg $? "tasks that all wait for each other, where they take turns: a fault, not a hang"
r4 'fn main() {\n  let c: chan::Chan[text] = chan::new()\n  chan::send(c, "a")\n  chan::send(c, "b")\n  chan::close(c)\n  print(chan::recv(c), chan::drain(c), chan::recv(c), chan::send(c, "x"))\n  let d: chan::Chan[int] = chan::new()\n  print(chan::recv_within(d, 0.0))\n  print(chan::recv(d))\n}\n' > /dev/null
[ "$("$T" --db "$W/r4.db" run --interp --no-warm 2>&1 | grep -v '^  at ' | tr '\n' '|')" = 'some("a") ["b"] none false|none|fault: chan::recv would wait for ever: the channel is empty and nothing else is running to send on it|' ]
reg $? "channels without tasks: a queue, and a fault where a wait could never end"
r4 'const k: int = 5\nfn main() {\n  print(k)\n}\n' > /dev/null
cp "$W/r4.db/index" "$W/index.was"; rm "$W/r4.db/index"; "$T" --db "$W/r4.db" ls > /dev/null; cmp -s "$W/index.was" "$W/r4.db/index"
reg $? "an index rebuilt from the files is the same where a constant is used"
r4 'struct Odd { n: int }\nfn largest[T](xs: list[T]) -> T where compare: fn(T, T) -> int {\n  return xs[0]\n}\nfn main() {\n  print(largest([Odd { n: 1 }]))\n}\n' 2>&1 | grep -q "requires .compare: fn(Odd, Odd) -> int., and no such function was found: define .compare. beside .Odd."
reg $? "a requirement nothing meets says what to define"
r4 'struct Odd { n: int }\nfn compare(a: Odd, b: Odd) -> int {\n  return a.n - b.n\n}\nfn largest[T](xs: list[T]) -> T where compare: fn(T, T) -> int {\n  var best = xs[0]\n  for x in xs {\n    if compare(x, best) > 0 { best = x }\n  }\n  return best\n}\nfn main() {\n  print(largest([Odd { n: 1 }, Odd { n: 7 }]).n)\n}\n' > /dev/null
"$T" --db "$W/r4.db" show main > "$W/shown.cdl"; "$T" --db "$W/r4.db" put "$W/shown.cdl" > /dev/null 2>&1 && "$T" --db "$W/r4.db" mv compare order_odd > /dev/null && [ "$("$T" --db "$W/r4.db" run 2>&1)" = 7 ] && grep -q "largest(\[.*\], compare)" "$W/shown.cdl"
reg $? "a call is stored with the function found: shown, put again, renamed"
r4 'fn largest[T](xs: list[T]) -> T where compare: fn(T, T) -> int {\n  var best = xs[0]\n  for x in xs {\n    if compare(x, best) > 0 { best = x }\n  }\n  return best\n}\nfn maxes[T](xss: list[list[T]]) -> list[T] where compare: fn(T, T) -> int {\n  return map(xss, |xs| largest(xs))\n}\nfn smallest(xss: list[list[int]]) -> list[int] {\n  let compare = |a: int, b: int| b - a\n  return map(xss, |xs| largest(xs))\n}\nfn show[T](x: T) -> text where to_text: fn(T) -> text {\n  return "<" + to_text(x) + ">"\n}\nfn main() {\n  print(maxes([[1, 2], [5, 4]]), smallest([[1, 2], [5, 4]]), show("a"), show(5), largest([true, false]))\n  let nan = 0.0 / 0.0\n  print(largest([1.5, nan, 2.5]) != largest([1.5, nan, 2.5]), largest([(2, "a"), (2, "b")]))\n}\n' > /dev/null
[ "$("$T" --db "$W/r4.db" run 2>&1 | tr '\n' '|')" = '[2, 5] [1, 4] <a> <5> true|true (2, "b")|' ] && [ "$("$T" --db "$W/r4.db" run --interp --no-warm 2>&1 | tr '\n' '|')" = '[2, 5] [1, 4] <a> <5> true|true (2, "b")|' ]
reg $? "where inside a function written in place; compare for bool, float and tuples; to_text for text"
"$T" --db "$W/r4.db" add-param 'limit: int' largest --default 0 > /dev/null 2>&1 && "$T" --db "$W/r4.db" show largest | grep -q "(xs: list\[T\], limit: int) -> T where compare" && [ "$("$T" --db "$W/r4.db" run 2>&1 | head -1)" = '[2, 5] [1, 4] <a> <5> true' ]
reg $? "add-param puts the parameter before what where requires, in the function and its calls"
load where2
{ cat tests/where2.out; echo "exit 0"; } > "$W/want"
CAUDLE_RC_CHECK=1 check where2 /dev/null "$W/want" "a requirement found in the scope of the function that asks for it, and of its result type"
load genwide
{ cat tests/genwide.out; echo "exit 0"; } > "$W/want"
CAUDLE_RC_CHECK=1 check genwide /dev/null "$W/want" "structs and tuples that name a type parameter, in lists made inside generic functions"
load lend
{ cat tests/lend.out; echo "exit 0"; } > "$W/want"
CAUDLE_RC_CHECK=1 check lend /dev/null "$W/want" "what a function was lent outlives changes made through its mut parameter"
load jump
{ cat tests/jump.out; echo "exit 0"; } > "$W/want"
CAUDLE_RC_CHECK=1 check jump /dev/null "$W/want" "break and continue where a match or if arm's value was wanted"
load errors
{ cat tests/errors.out; echo "exit 0"; } > "$W/want"
check errors /dev/null "$W/want" "errors that are values of a type: result[T, E], ?, map_err, match"

load parity_more
{ cat tests/parity_more.out; echo "exit 0"; } > "$W/want"
check parity_more tests/parity_more.in "$W/want" "built-ins no other program reached: bigs, bits, files, processes, sockets, input"
load gen41
{ cat tests/gen41.out; echo "exit 0"; } > "$W/want"
CAUDLE_RC_CHECK=1 check gen41 /dev/null "$W/want" "a function called through a match mut name; a requirement behind a variable of its name; a written struct beside a lambda"
r4 'const primes: list[int] = [2, 3, 5, 7, 11, 13]\nfn nth(i: int) -> int {\n  return primes[i]\n}\nfn twice(f: fn()) {\n  f()\n  f()\n}\nfn main() {\n  let c: chan::Chan[int] = chan::new()\n  twice(|| chan::send(c, nth(3)))\n  chan::close(c)\n  print(chan::drain(c), proc::run_within(["sleep", "5"], "", 0.2), json::to_text(json::object([("a", json::null())])))\n}\n' > /dev/null
"$T" --db "$W/r4.db" warm 2>&1 | grep -q "compiled [0-9]* function" && [ "$("$T" --db "$W/r4.db" run 2>&1)" = '[7, 7] ok(proc::Output { code: 124, out: "", err: "" }) {"a":null}' ]
reg $? "warm compiles a function that reads a constant list; run_within; a dropped result; json::object"
r4 'fn main() {\n  let t = task::spawn(|| 41 + 1)\n  print(task::join(t))\n}\n' > /dev/null
[ "$("$T" --db "$W/r4.db" run 2>&1)" = 42 ] && [ ! -e "$W/r4.db/cache/task-prog" ]
reg $? "caudle run runs a task program without building it"
"$T" --db "$W/r4.db" run --built > /dev/null 2>&1; cp "$W/r4.db/cache/task-prog.key" "$W/key.was"; touch -t 200001010000 "$W/r4.db/cache/task-prog"
[ "$("$T" --db "$W/r4.db" run --built 2>&1)" = 42 ] && [ "$(find "$W/r4.db/cache/task-prog" -newer "$W/key.was" | wc -l)" -eq 0 ]
reg $? "caudle run --built does not build a task program again when nothing changed"
r4 'fn main() {\n  let t = task::spawn(|| 41 + 2)\n  print(task::join(t))\n}\n' > /dev/null
[ "$("$T" --db "$W/r4.db" run --built 2>&1)" = 43 ] && [ "$("$T" --db "$W/r4.db" run 2>&1)" = 43 ]
reg $? "and builds it again when something did"
r4 'fn f(r: result) -> int {\n  match r {\n    ok(x) { return 1 }\n    err(e) { return len(e) }\n  }\n}\n' 2>&1 | grep -q "the arm names nothing: .ok { ... }."
reg $? "an arm that names what a plain result does not hold is told how to write it"
r4 'fn pick(r: result[int]) -> int {\n  match r {\n    ok(v) { return v }\n    err(e) { return fault(e) }\n  }\n}\n' 2>&1 | grep -q "^checked"
reg $? "return fault(...) is accepted as fault(...)"
# Two tasks each feeding a program its input: neither holds the other's pipes open.
r4 'fn feed(w: text) -> text {\n  match proc::run_with(["cat"], w) {\n    ok(o) { return str(o.code) + " " + o.out }\n    err(e) { return "err " + e }\n  }\n}\nfn main() {\n  let a = task::spawn(|| feed("c"))\n  let b = task::spawn(|| feed("d"))\n  print(task::join(a) + task::join(b))\n}\n' > /dev/null
[ "$("$T" --db "$W/r4.db" run --limit 20 2>&1)" = "0 c0 d" ]
reg $? "two tasks run programs fed on their input at once"
r4 'fn main() {\n  print("before")\n  sleep(5.0)\n}\n' > /dev/null
[ "$("$T" --db "$W/r4.db" run --limit 1 2>&1 | tr '\n' '|')" = "before|fault: the time limit of 1 s has passed|" ]
reg $? "what was printed before the time limit is kept"
r4 'fn count_keys[T](xs: list[T]) -> int {\n  var m: map[T, int] = {}\n  for x in xs { add_to(m, x, 1) }\n  return len(m)\n}\nfn main() {\n  print(count_keys([(1.5, 2), (1.5, 2)]))\n  print(count_keys([1.5]))\n}\n' 2>&1 | grep -q "line 8: .count_keys. keys a map by its type parameter, which is float here"
reg $? "a float is refused as a map key through a type parameter"
r4 'fn go() -> result {\n  let r = proc::run_within(["sh", "-c", "sleep 30 & echo $!; wait"], "", 0.5)?\n  print(r.code)\n  sleep(0.2)\n  let alive = proc::run(["sh", "-c", "kill -0 " + trim(r.out) + " 2>/dev/null && echo yes || echo no"])?\n  print(trim(alive.out))\n  return ok()\n}\nfn main() {\n  match go() {\n    ok { }\n    err(e) { print(e) }\n  }\n}\n' > /dev/null
[ "$("$T" --db "$W/r4.db" run --limit 20 2>&1 | tr '\n' '|')" = "124|no|" ]
reg $? "a program ended at its time limit takes what it started with it"
r4 'fn go() -> result {\n  return ok\n}\n' 2>&1 | grep -q "write .ok(). for a result that holds nothing"
reg $? "a bare ok is answered with ok()"
r4 'struct P { xs: list[list[int]] }\nfn g(m: list[map[text, int]]) -> int { return len(m) }\nfn main() {\n  var p = P { xs: repeat([], 2) }\n  p.xs = repeat([], 4)\n  push(p.xs[0], 5)\n  print(p.xs, g(repeat({}, 2)))\n}\n' > /dev/null
[ "$("$T" --db "$W/r4.db" run --interp --no-warm 2>&1)" = "[[5], [], [], []] 2" ] && [ "$("$T" --db "$W/r4.db" run 2>&1)" = "[[5], [], [], []] 2" ]
reg $? "repeat of an empty list or map takes its type from where it is used"
r4 'fn main() {\n  print(fmt::find_last("a/b/c", "/"), fmt::find_last("abc", "x"), fmt::find_last("aaa", "aa"), fmt::find_last("ab", ""))\n  print(fmt::html_escape("<a href=\\"x\\">Tom & Jerry'"'"'s</a>"), fmt::html_escape("plain"))\n}\n' > /dev/null
both "3 -1 1 2 &lt;a href=&quot;x&quot;&gt;Tom &amp; Jerry&#39;s&lt;/a&gt; plain "
reg $? "fmt::find_last and fmt::html_escape"
r4 'fn f(r: result) -> int {\n  match r {\n    ok(_) { return 1 }\n    err(e) { return len(e) }\n  }\n}\nfn main() {\n  var same = 0\n  for m in 0..14 {\n    for d in 0..33 {\n      let t = "2024-" + (if m < 10 { "0" } else { "" }) + str(m) + "-" + (if d < 10 { "0" } else { "" }) + str(d)\n      if str(date::parse(t)) == str(date::parse_with(t, "YYYY-MM-DD")) { same += 1 }\n    }\n  }\n  print(f(ok()), f(err("abc")), same)\n}\n' > /dev/null
both "1 3 462 "
reg $? "ok(_) for a result that holds nothing; date::parse read directly agrees with the pattern"
r4 'fn lib::compare(a: int, b: int) -> int {\n  return 0\n}\nfn lib::largest[T](xs: list[T]) -> T where compare: fn(T, T) -> int {\n  return xs[0]\n}\nfn main() {\n  let z = lib::largest([(1, 2)])\n  print(z.0)\n}\n' >/dev/null
"$T" --db "$W/r4.db" rm lib::compare 2>&1 | grep -q "removed lib::compare" && [ "$("$T" --db "$W/r4.db" run 2>&1)" = "1" ]
reg $? "a requirement candidate that was passed over is not a dependency"
r4 'fn pusher[T](mut xs: list[T], x: T) {\n  push(xs, x)\n}\nfn main() {\n  let g: fn(mut list[int], int) = pusher\n  var xs = [1]\n  g(xs, 3)\n}\n' | grep -q "cannot be wrapped in"
reg $? "a generic function with a mut parameter used as a value: the message says why"
r4 'fn lib::pick(xs: list[int], i: int) -> int {\n  var t = 0\n  for k in 0..3 {\n    t += xs[i + k]\n  }\n  return t\n}\nfn work(n: int) -> int {\n  var t = 0\n  for i in 0..n {\n    t += lib::pick([1, 2, 3, 4, 5, 6, 7], i)\n  }\n  return t\n}\nfn main() {\n  print(work(len(args()) + 9))\n}\n' >/dev/null
"$T" --db "$W/r4.db" build -o "$W/r4.bin" >/dev/null 2>&1
if [ "$(uname)" = Darwin ]; then "$W/r4.bin" 2>&1 | grep -q "  at work (or a small function it calls), called from main"; else "$W/r4.bin" 2>&1 | grep -q "fault: list index 7"; fi
reg $? "a fault in a built program names the functions it was in"
r4 'fn big(n: int) -> int {\n  print(1)\n  print(2)\n  print(3)\n  print(4)\n  print(5)\n  print(6)\n  print(7)\n  print(8)\n  print(9)\n  print(10)\n  print(11)\n  return n\n}\nfn main() {\n  print(big(1))\n}\n' >/dev/null
printf 'fn big(n: int) -> int {\n  return 0\n}\n' | "$T" --db "$W/r4.db" put 2>&1 | grep -q 'note: `big` goes from 14 lines to 3'
reg $? "a definition replaced by one a quarter its length is noted"
r4 'fn f(o: option[int]) -> int {\n  let t = match o { some(x) { x } none { match o { some(i) { i } none { 4 } } }\n  if t > 2 { return 1 }\n  return t\n}\n' | grep -q "line 3: .*a \`match\` above is still open here"
reg $? "a statement where a match arm should start: a brace is missing"
r4 'struct G { n: int }\nfn bump(mut g: G) {\n  g.n += 1\n}\nfn total(mut g: G) -> int {\n  g.n += 1\n  return g.n\n}\nfn lost() {\n  var g = G { n: 1 }\n  var a = g\n  bump(a)\n  print(g.n)\n}\nfn main() {\n  var g = G { n: 1 }\n  var a = g\n  bump(a)\n  print(total(a) + g.n)\n}\n' > "$W/copy.txt"
[ "$(grep -c 'is a copy of' "$W/copy.txt")" = 1 ] && grep -q 'in `lost`, line 11: `a` is a copy of `g`' "$W/copy.txt"
reg $? "a changed copy is noted as unused, unless a call that changed it gave back a value"
r4 'fn f() -> result[int, int] {\n  return ok(1)\n}\n' | grep -q "a result's error is a text, or a struct or an enum of yours"; reg $? "a result's error cannot be a number"
r4 "enum Why { Missing, Busy }\nfn pick(n: int) -> result[int, Why] {\n  if n == 0 { return err(Why.Missing) }\n  return ok(n)\n}\nfn chk(n: int) -> result[ok, Why] {\n  pick(n)?\n  return ok()\n}\n"'fn g(n: int) -> result[int] {\n  return ok(pick(n)? + 1)\n}\n' | grep -q 'would return this error, a Why, from a function whose errors are text. Turn one into the other first: `map_err(r, |e| ...)?` (`|e| str(e)` for the error as text)'; reg $? "? does not turn one kind of error into another, and says how to"
r4 "enum Why { Missing, Busy }\nfn pick(n: int) -> result[int, Why] {\n  if n == 0 { return err(Why.Missing) }\n  return ok(n)\n}\nfn chk(n: int) -> result[ok, Why] {\n  pick(n)?\n  return ok()\n}\n"'fn g(n: int) -> result[int, Why] {\n  return err("no")\n}\n' | grep -q "this result's error must be Why, found text"; reg $? "err takes the result's own kind of error"
r4 "enum Why { Missing, Busy }\nfn pick(n: int) -> result[int, Why] {\n  if n == 0 { return err(Why.Missing) }\n  return ok(n)\n}\nfn chk(n: int) -> result[ok, Why] {\n  pick(n)?\n  return ok()\n}\n"'fn g(n: int) -> int {\n  let r = map_err(pick(n), |w| 3)\n  return 1\n}\n' | grep -q 'this would make a result whose error is int'; reg $? "a call cannot make a result whose error is a number"
out=$(r4 "enum Why { Missing, Busy }\nfn pick(n: int) -> result[int, Why] {\n  if n == 0 { return err(Why.Missing) }\n  return ok(n)\n}\nfn chk(n: int) -> result[ok, Why] {\n  pick(n)?\n  return ok()\n}\n"'test t {\n  chk(1)?\n  expect pick(3)? + pick(4)? == 7\n  let v = pick(0)?\n  expect v == 1\n}\n'); echo "$out" | grep -q 'FAIL t: `?` met an error: Why.Missing' && "$T" --db "$W/r4.db" show t | grep -q '  let v: int = pick(0)?' && "$T" --db "$W/r4.db" show --all --stored | "$T" --db "$W/r4.db" put | grep -q 'same as stored'; reg $? "in a test, ? on an error of a type fails the test with the error written out"

r4 'fn fill(c: chan::Chan[int], n: int) {\n  for i in 0..n { chan::send(c, i) }\n}\nfn main() {\n  let c: chan::Chan[int] = chan::bounded(8)\n  let t = task::run(|| fill(c, 5))\n  print(task::join(t), chan::recv(c), chan::recv(c))\n}\n' > /dev/null; [ "$("$T" --db "$W/r4.db" run 2>&1)" = "true some(0) some(1)" ]; reg $? "a task that gives nothing can be run and joined"
r4 'fn main() {\n  let t = clock()\n  match proc::run_within(["sh", "-c", "while :; do echo x; done"], "", 0.5) {\n    ok(o) { print(o.code, len(o.out) > 0, clock() - t < 5.0) }\n    err(m) { print(m) }\n  }\n}\n' > /dev/null; [ "$("$T" --db "$W/r4.db" run --limit 20 2>&1)" = "124 true true" ]; reg $? "run_within ends a process that never stops writing"

r4 'fn wake(n: int, ws: list[int]) -> list[int] {\n  var keep: list[int] = []\n  for w in ws { if w > n { push(keep, w) } else { print("woke", w) } }\n  return keep\n}\nfn main() {\n  var waiters: list[int] = []\n  for i in 0..5 {\n    if i % 2 == 0 { push(waiters, i + 2) }\n    waiters = wake(i, waiters)\n  }\n}\n' | grep -q 'never read'; [ $? = 1 ]; reg $? "a variable given to a function of the program and set from its result is read"
r4 'fn main() {\n  var n = 0\n  for i in 0..5 { n = n + i }\n}\n' | grep -q '`n` is changed but never read'; reg $? "a variable only ever added to is still noted as never read"
r4 'enum E { Io(m: text) }\nfn save(b: bool) -> result {\n  if b { return ok() }\n  return err("disk full")\n}\nfn store(b: bool) -> result[ok, E] {\n  map_err(save(b), |m| E.Io(m))?\n  return ok()\n}\nfn pick(n: int) -> int {\n  if n > 0 { return n }\n  return fault("not positive: " + str(n))\n}\nfn main() {\n  print(store(true), store(false), pick(3))\n  print(pick(0))\n}\n' > /dev/null; "$T" --db "$W/r4.db" warm --quiet
for way in "--interp --no-warm" "--no-warm"; do [ "$("$T" --db "$W/r4.db" run $way 2>&1 | head -2 | tr '\n' ' ')" = 'ok() err(E.Io("disk full")) 3 fault: not positive: 0 ' ]; reg $? "map_err of a plain result, and return fault(...) [$way]"; done
out=$(r4 'struct P { m: map[text, int] }\ntest t {\n  let xs = [1, 2]\n  let name = "bo"\n  expect len(xs) == 2 && name == "al" && xs[0] > 0\n}\ntest u {\n  var p = P { m: {"a": 1, "b": 2, "c": 3} }\n  remove(p.m, "b")\n  expect p == P { m: {"z": 1} }\n}\n'); echo "$out" | grep -q 'the part that failed: name == "al"' && echo "$out" | grep -q 'left:  "bo"' && echo "$out" | grep -q 'left:  P { m: {"a": 1, "c": 3} }'; reg $? "a failed expect names the part of an && that failed, and writes a map"

r4 'struct Pos { line: int, col: int }\nenum Tok { Word(text: text, at: Pos), Num(value: float), End }\nstruct Doc { title: text, toks: list[Tok], tags: map[text, int], by_id: map[int, list[Pos]], first: option[Pos], size: (int, float), deep: list[option[list[text]]] }\nenum Tree { Leaf(n: int), Node(left: Tree, right: Tree) }\nderive json Doc, Tree\nfn main() {\n  let d = Doc { title: "n", toks: [Tok.Word("let", Pos { line: 1, col: 0 }), Tok.Num(4.5), Tok.End], tags: {"a": 1}, by_id: {7: [Pos { line: 2, col: 3 }]}, first: none, size: (2, 1.5), deep: [none, some(["x"])] }\n  let t = json::to_text(doc_to_json(d))\n  print(t)\n  match json::parse(t) {\n    ok(v) { print(doc_from_json(v) == ok(d)) }\n    err(m) { print(m) }\n  }\n  let tree = Tree.Node(Tree.Leaf(1), Tree.Leaf(2))\n  print(tree_from_json(tree_to_json(tree)) == ok(tree), tok_from_json(json::string("Nope")))\n  print(pos_from_json(json::object([("line", json::num(1)), ("col", json::string("x"))])))\n}\n' > /dev/null; "$T" --db "$W/r4.db" warm --quiet
want='{"title":"n","toks":[{"Word":{"text":"let","at":{"line":1,"col":0}}},{"Num":{"value":4.5}},"End"],"tags":{"a":1},"by_id":{"7":[{"line":2,"col":3}]},"first":null,"size":[2,1.5],"deep":[null,["x"]]} true true err("Tok has no variant without fields named Nope") err("col: expected a whole number but found the text \"x\"") '
for way in "--interp --no-warm" "--no-warm"; do [ "$("$T" --db "$W/r4.db" run $way 2>&1 | tr '\n' ' ')" = "$want" ]; reg $? "derive json writes a struct, enum, map, option and tuple, and reads them back [$way]"; done
printf 'struct Pos { line: int, col: int, file: option[text] }\nfn main() {\n  print(json::to_text(pos_to_json(Pos { line: 1, col: 2, file: some("a.c") })), pos_from_json(json::object([("line", json::num(1)), ("col", json::num(2))])))\n}\n' | "$T" --db "$W/r4.db" put > /dev/null 2>&1; [ "$("$T" --db "$W/r4.db" run 2>&1)" = '{"line":1,"col":2,"file":"a.c"} ok(Pos { line: 1, col: 2, file: none })' ]; reg $? "a derived function is written again when its type changes"
printf 'struct Bad { f: fn(int) -> int }\nderive json Bad\n' | "$T" --db "$W/r4.db" put 2>&1 | grep -q 'cannot be written as JSON; write `bad_to_json` and `bad_from_json` by hand'; reg $? "derive json says what it cannot write"
"$T" --db "$W/r4.db" show --all | "$T" --db "$W/r4.db" put 2>&1 | grep -q '^checked\|unchanged'; reg $? "a program with derived functions reads back from show"

r4 'fn walk(n: int, f: fn(int) -> int) -> int {\n  if n == 0 { return f(0) }\n  return walk(n - 1, |x| f(x) + 1)\n}\nfn main() {\n  print(walk(40, |x| x * 2))\n}\n' > /dev/null; "$T" --db "$W/r4.db" build -o "$W/walk" > /dev/null 2>&1
[ "$("$W/walk")" = 40 ] && [ "$(grep -c 'walk for types' "$W/r4.db/cache/release.c")" -le 6 ]; reg $? "a function that hands itself a function written in place is not written again without end"

# Library modules written in Caudle: their own tests, against the installed library.
# (The key-value store's tests write files under where they run.)
rm -rf "$W/lib.db" "$W/libwork"; mkdir -p "$W/libwork"; here=$PWD
for f in tests/lib/*_tests.cdl; do "$T" --db "$W/lib.db" put "$f" > /dev/null 2>&1 || { echo "FAIL put $f"; fail=1; }; done
(cd "$W/libwork" && "$T" --db "$W/lib.db" test --all 2>&1) | grep -q "^tests: .*: [0-9]* pass$"
reg $? "the library modules' own tests"
[ $fail = 0 ] && echo "all passed" || { echo "FAILURES"; exit 1; }
