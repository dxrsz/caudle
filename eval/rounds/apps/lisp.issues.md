# Caudle issues found while building a Lisp interpreter

All measurements are on macOS arm64 with the `caudle` in this folder. "interp" =
`run --interp --no-warm`, "compiled" = `warm` then `run --no-warm`, "release" =
`build -o FILE` then the executable.

## Bugs

### 1. Memory is never freed for several common value shapes (all modes). Severity: crash, eventually (unbounded memory growth)

Repro: `repro/leak/run.sh` (prints peak RSS at 100k and 1M iterations for each
program in each mode). Each program allocates something per iteration and drops
it, so memory should stay flat. It does not:

| program | what it does per iteration | leaked per iteration |
|---|---|---|
| `map.cdl` | make a `map[int,int]`, set one key, drop it | ~450 B interp/compiled, ~128 B release |
| `big.cdl` | `let b = big(i) + big(1)`, drop it | ~96 B, all modes |
| `box.cdl` | call `fn g(i) -> Box { return Box { xs: [i] } }`, drop the result | ~80 B, all modes |
| `result_list.cdl` | call `fn g(i) -> result[list[int]] { return ok([i]) }`, drop it | ~80 B, all modes |
| `walk.cdl` | walk a 2-cell enum chain with `while going { match cur { P(a, d) { cur = d } else { going = false } } }` | ~112 B, all modes |

What I narrowed down while probing (each a variant run in release):
- A list or text made inside a callee and returned *inside* a struct, enum,
  tuple or result leaks. Returning the bare list does not; wrapping a list the
  caller passed in does not; building the same struct locally does not.
  `result[text]` leaks ~48 B, `result[P]` with an int-only struct does not.
- An empty map does not leak; a map with one entry does (text or int keys).
- The enum-chain walk leaks only in a loop: the same two `match` steps written
  out one after the other do not leak.

Expected: memory stays flat. Actual: linear growth. Effect on the Lisp: a
million-iteration tail-recursive Lisp loop peaks at ~1.8 GB RSS (3M iterations:
5.4 GB), because every eval step hits several of these shapes. I worked around
the two easiest ones in the hot path (frames built by the caller, list items
pushed into caller-owned lists) with no measurable effect, so the remaining growth
comes from the loop walk and `result[...]` shapes that are everywhere in an
evaluator. I did not find a full workaround.

### 2. The release executable has a far smaller stack than `run`, and dies with a bare SIGSEGV. Severity: crash

Repro: `repro/release_stack/run.sh` with `prog.cdl` (non-tail recursion through
`result` and `?` over an enum chain, the shape of a tree-walking evaluator).
Largest depth that runs:

| mode | max depth | what happens past it |
|---|---|---|
| interp | ~544,000 | "thread 'main' has overflowed its stack / fatal runtime error", exit 134 |
| compiled | ~11,100,000 | same abort, exit 134 |
| release | ~260,000 | SIGSEGV, exit 139, **no message at all** |

The same happens in the Lisp. With the Lisp's own depth guard turned off, `(define (sum n) (if (= n 0) 0 (+ n (sum (- n 1)))))` runs to n ≈ 165,000 (interp), ≈ 2,380,000
(compiled), ≈ 34,700 (release). A program that works under `caudle run` can segfault
as a built executable, 40-70 times shallower. Expected: release at least as deep
as compiled, or a readable error.

### 3. Stack overflow loses output that was already printed, in every mode. Severity: confusing / loses output

Repro: `repro/release_stack/lost_output.cdl` prints a line and then recurses 10^8
deep. In no mode does the printed line appear: interp and compiled show only the
Rust abort text, and release shows nothing. A `fault` keeps earlier output (the spec says so, and
I saw it). Stack overflow is not a fault, so the program's output vanishes. In
the Lisp this means a release run that overflows prints nothing at all, even
results computed long before. (The Lisp guards against this with its own depth
limit, below.)

### 4. `let _ = expr` is an ordinary name, so it cannot be used twice. Severity: confusing but correct?

Repro: `repro/underscore/prog.cdl`. Two `let _ = f(...)` in one function (or one
nested inside a loop below another) are refused: "`_` is already defined in this
scope or an enclosing one". In a tuple pattern `_` really is a discard:
`let (_, b) = ...` followed by `let (_, c) = ...` is accepted. I expected `_` to
discard in both places. I am not sure this is a bug rather than a design choice,
but the asymmetry cost me a failed `put`.

## Spec problems

- "Recursion thousands of calls deep is fine." True, but it says nothing about
  what happens at the limit. The limit differs by up to 40x between modes (bug 2),
  and overflow is a Rust abort, not a `fault:` (bug 3). The spec should give the
  limits, or say that overflow is not a fault and loses output.
- "`input()` | Every line of standard input as `list[text]`". A second call
  returns an empty list (same in all modes). Reasonable, but the spec should say
  `input()` consumes stdin. I hit this while writing a repro that called it twice.
- "`show` prints what you would write ... Both forms are valid input to `put`"
  and "Resubmitting a definition that is identical to the stored one does nothing".
  Putting `show` output back is not always a no-op. `show` adds `let g: Env = global_env()`,
  and the explicit annotation adds `Env` to the definition's stored `@deps`, so
  `put` reports `main` as "replaced". Putting my original source back flips it
  again. So a definition's deps (and `caudle deps` output) depend on whether a
  `let` was annotated. Harmless, but it makes "is my source in sync with the db?" checks noisy.
- `_`: the spec mentions `_` only for tuple parts ("`_` skips a part") and match
  arms. It does not say whether `let _ = ...` discards (it doesn't, see bug 4).
- Memory management is not mentioned at all. Given bug 1, it would help to know
  whether values are reference-counted (my guess from the behaviour).

## Friction

- Signature changes are smooth: `put` names every stored user that broke and
  why, with `show` line numbers, and nothing is half-applied. Changing an enum
  variant's field type (`Int(n: big)` → `Int(n: int)` + new `Big` variant), adding
  a struct field (`Reader.lines`), and replacing `Env`'s fields all went through
  in one `put` each. No time lost.
- Keeping source files and the database in sync is on me. `mv` rewrites the
  database but not my files, and the next `put` of the old files would bring back
  the old names. `put` never removes a definition a file no longer contains. About
  15 minutes, including a cleanup script of mine that cut too much (my bug).
  `show NAME` restored the lost definitions exactly.
- `grep -v unchanged` on `put` output also hides "(replaced, interface
  unchanged)" lines, which briefly made me think `put` had skipped edits.
  Different wording for "identical, skipped" and "body replaced" would avoid this.
- A function ending in `while true { ... return ... }` needs a dead
  `return` after the loop ("every path must end with return"). Five or six dead
  `return err("unreachable")` lines.
- There is no `else if` inside `match`, and an arm cannot bind nested patterns, so
  comparing two enum values (`eqv?`) takes a nested `match` per variant: about 50 lines.
- No bitwise operators, so 64-bit overflow detection for the small-int fast path
  is written with sign comparisons. Fine once known.
- Finding the leak cost the most time, about an hour of bisecting value shapes, because nothing
  in the tool reports memory. `run --stats` gives timing only.

## What I built

A Lisp interpreter: 48 definitions, ~1,100 non-blank lines of Caudle (source in
`src/`, database `app.db`, release build `./lisp`). It reads all of stdin and
evaluates each form. Errors print `error (form at line N): ...` and evaluation
continues with the next form.

- Values: integers of any size (a 64-bit `Int` fast path that overflows into
  `Big`), booleans, symbols, strings, pairs/lists (with dotted pairs), closures,
  builtins.
- Special forms: `define` (both forms, internal defines), `lambda` (fixed,
  dotted-rest and all-rest parameters), lexical closures via an explicit
  environment chain, `if`, `cond` (including test-only clauses), `let`, `let*`,
  named `let`, `quote`/`'`, `begin`, `set!`, `and`, `or`.
- Builtins (65): arithmetic (`+ - * / quotient remainder modulo expt abs min
  max`), comparisons, predicates, `car cdr cadr caddr cons list length append
  reverse list-ref map` (n-ary) `for-each filter reduce` (left fold: `(reduce f
  init list)`) `apply assoc assq member`, `eq? eqv? equal? not`, `display write
  newline error`, strings (`string-append string-length substring string=?
  string<? string-upcase string-downcase string->symbol symbol->string
  number->string string->number`), and `recursion-limit`.
- Proper tail calls in `if`, `cond`, `let`/`let*`/named `let`, `begin`, `and`/`or`
  and closure application, so self and mutual recursion run in constant stack.
  A million-iteration loop and 1,000,000-deep `my-even?`/`my-odd?` both work in all modes.
- Non-tail recursion is limited by a nesting guard (default 10,000 nested
  evaluations, about 5,000 Lisp calls deep). Hitting it is a normal error:
  "recursion too deep". The default is set below the release executable's crash
  point (which is between 20,000 and 30,000 nestings for complex forms; interp and
  compiled handle 100,000). `(recursion-limit n)` changes it.
- Reader errors carry line numbers ("line 37: missing ) for the ( opened here",
  "unexpected )", "unterminated string"), and reading continues after a stray `)`.

Verification (`tests/run_all.sh` runs every test in interp, compiled and release
and diffs against the expected output; all pass, and `--mix 0` and `--mix 1` also match):
- `tests/programs.scm`: factorial of 200, Fibonacci (tree and iterative, fib 300),
  prime sieve, quicksort, eight queens (92), closure counters, mutual recursion
  1M deep, 1M-iteration loop. Expected output comes from a Python reference
  (`tests/ref_programs.py`).
- `tests/arith.scm`: 1,500 random `+ - * quotient remainder modulo < = >=` cases
  around the 64-bit boundaries and up to 40 digits, checked against Python
  (`tests/gen_arith.py`). Seeds 1-6 pass in both release and interp.
- `tests/more.scm`: variadics, dotted pairs, alists, a bank-account closure,
  `compose`, strings, higher-order functions, digit sum of 2^1000 (1366), gcd,
  Ackermann. Checked by hand and with Python for the numbers.
- `tests/errors.scm`: 25 kinds of malformed input and run-time errors, plus tail
  calls through every special form.
- `tests/bytes.scm`: non-UTF-8 and multi-byte strings.

Speed (`tests/programs.scm`): interp 11.4 s, compiled 1.5 s, release 1.1 s. About
1.7 µs per Lisp loop iteration in release, mostly malloc.

Not done: no memory reclamation fix (bug 1), so long runs use about 1.8 GB per
million Lisp calls. No floats, characters, vectors, `quasiquote`, macros, or
`call/cc`. `eq?` on pairs is always false (Caudle has no reference identity).
