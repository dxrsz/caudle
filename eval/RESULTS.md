# Results

## Round 1 (one Opus 5.5 agent per task, first version of the language)

| Task | Hidden tests | `put` commands | Rejected | Lines written |
|---|---|---|---|---|
| orderbook | 8/8 | 1 | 0 | 266 |
| wordstats | 8/8 | 6 | 3 (deliberate probes) | 153 |
| route | 8/8 | 1 | 0 | 213 |
| calc | 6/6 | 1 | 0 | 291 |
| bignum | 6/6 | 1 | 0 | 308 |
| amend | 8/8 | 1 | 0 | 344 |

Every database passed interpreted, compiled and as a release build. Five of
six agents wrote the whole program in one accepted write. The programs, logs
and feedback are in `rounds/r1/`.

Correctness was not the problem. The same gaps were reported again and again:

| Reported by | Gap | Change made |
|---|---|---|
| 5 of 6 | `show` printed nested `text_concat(...)`, hard to edit | `show` prints the short form; `--stored` prints the explicit one |
| 5 of 6 | Spec silent on `input()` line rules, `--db`, scoping details | Spec rewritten |
| 5 of 6 | No map; parallel lists and linear search instead | `map[K, V]` |
| 4 of 6 | No split, trim, join, character literals, min/max | Text and list library, `'a'` literals |
| 4 of 6 | Faults did not say where | Faults name the function and show the source line |
| 3 of 6 | Only the first error in a definition was reported | All independent errors are reported |
| 2 of 6 | No sort, no ordering of text | `sort`, `order`, `<` on text |
| 2 of 6 | No `for x in xs` | Added, with `+=` and friends |
| 1 of 6 | No sum types or Result | Not added |

One more change came from writing the tests: with 28 new built-ins, three
functions in a 16-function program clashed with built-in names. A definition
may now share a name with a built-in, and the stored form marks built-ins
with `@` so existing code cannot change meaning.

## Round 2 (one agent per task, after those changes)

| Task | Hidden tests | `put` commands | Rejected | Lines written (round 1) |
|---|---|---|---|---|
| orderbook | 8/8 | 1 | 0 | 191 (266) |
| wordstats | 8/8 | 1 | 0 | 75 (153) |
| route | 8/8 | 1 | 0 | 199 (213) |
| calc | 6/6 | 3 | 0 | 274 (291) |
| bignum | 6/6 | 1 | 0 | 273 (308) |
| amend | 8/8 | 1 | 0 | 316 (344) |

No write was rejected. What agents still reported, and what changed:

| Reported by | Gap | Change made |
|---|---|---|
| 3 of 6 | `fields` also splits on tabs; tasks wanted spaces only | `fields(t, seps)` |
| 2 of 6 | `is_int` accepts a sign; no plain digits check | `is_digits`, `is_digit`, `is_alpha`, `is_space` |
| 2 of 6 | A missing `return` was only reported after other errors were fixed | Reported together |
| 2 of 6 | No priority queue or tuples | Not added |
| 1 each | Reassigning a parameter suggested `var`; `i++` gave a bare syntax error; a broken dependent was not quoted; resubmitting a file listed every definition | Messages fixed; unchanged definitions are skipped |
| 1 each | No conditional expression, no custom sort, no set, no `tern diff` | Not added |

## Round 3 (two agents per task: the first attempt at the criterion)

| Task | Run A | Run B | `put` commands (rejected) | Lines, A / B |
|---|---|---|---|---|
| orderbook | 8/8 | 8/8 | 2 (0) | 197 / 195 |
| wordstats | 8/8 | 8/8 | 2 (0) | 71 / 68 |
| route | 8/8 | 8/8 | 2 (0) | 165 / 182 |
| calc | 6/6 | 6/6 | 2 (0) | 265 / 247 |
| bignum | 6/6 | 6/6 | 2 (0) | 258 / 254 |
| amend | 8/8 | 8/8 | 2 (0) | 316 / 316 |

1. Correct: **met**, 12 of 12 in all three ways of running.
2. Fluent: **met**, 12 of 12 writes accepted.
3. No recurring gap: **not met**. Reported by two or more agents:

| Gap | Reported by |
|---|---|
| No sum types or result type | both calc agents, one bignum agent |
| No priority queue; no tuples | both route agents |
| No conditional expression | both bignum agents, one orderbook agent |
| No zero-padding of numbers | both bignum agents, both orderbook agents |
| Integers wrap silently; spec does not warn; no wide integer | both orderbook agents, both bignum agents |
| No sort with a custom comparison | four agents |
| No set type | both amend agents |
| Cannot split on "anything but letters" | both wordstats agents |
| Spec silent on non-UTF-8 bytes, on changing a struct parameter's fields, on `let r = xs[i]` being a reference, on how `[1]` gets its type, on speed | two agents each |

The extra Rust task (`redact`, one agent) passed 6/6. Its one rejected write
was a tool bug: with a relative `--db` path, Cargo built into the wrong
folder. Fixed.

Changes made after round 3:

| Gap | Change |
|---|---|
| No sum types or result type | `enum` with `match` (exhaustive, or with `else`) |
| No custom-comparison sort | `sort_by(xs, name_of_function)` |
| No priority queue | `heap_push`, `heap_pop` on `list[int]` |
| No conditional expression | `if c { a } else { b }` as a value |
| No zero-padding; no split on non-letters | `pad_left`, `words` |
| Silent overflow | Spec now warns; no wide integer was added |
| No set type; no tuples | Not added; spec gives the idiom (`map[K, bool]`, a struct) |
| Spec silences | Bytes and UTF-8, references through `let`, struct parameters, literal typing, costs |
| Rust: non-UTF-8 text could not be passed | A text parameter named `..._bytes` arrives as `&[u8]` |

## Round 4 (two agents per task, after those changes)

| Task | Run A | Run B | `put` commands (rejected) | Lines, A / B | Lines in round 1 |
|---|---|---|---|---|---|
| orderbook | 8/8 | 8/8 | 2 (0) | 182 / 169 | 266 |
| wordstats | 8/8 | 8/8 | 2 (0) | 51 / 50 | 153 |
| route | 8/8 | 8/8 | 2 (0) | 128 / 119 | 213 |
| calc | 6/6 | 6/6 | 2 (0) | 239 / 271 | 291 |
| bignum | 6/6 | 6/6 | 2 (0) | 209 / 240 | 308 |
| amend | 8/8 | 8/8 | 2 (0) | 315 / 310 | 344 |
| redact (Rust, 1 agent) | 6/6 | | 1 (0) | 36 | |

1. Correct: **met**, 12 of 12 in all three ways of running.
2. Fluent: **met**, 12 of 12 writes accepted.
3. No recurring gap: **not met**. Reported by two or more agents:

| Gap | Reported by | Status |
|---|---|---|
| A stray blank line split the Lists table in SPEC.md | 7 of 12 | A slip in the round 3 edit; fixed |
| No integer wider than 64 bits | both orderbook, both bignum | Open |
| No shorthand for passing an error up (a `?`, or `match` as a value) | both calc | Open |
| No standard "value or error" type; each program defines its own | both bignum | Open |
| No tuples | one route, one calc, the Rust task | Open |
| `ls` says a user `sort_ints` replaces a built-in the spec only lists as a stored name | both amend | Spec clarified |

## Where this stands

Across four rounds and 36 runs, every database passed every hidden test in
every way of running, and from round 2 on no write was rejected. Programs got
shorter each round as the library grew.

The third condition was not met in either two-agent round, and probably
cannot be as written. The instructions ask every agent to list missing
features, and each round's list was shorter and narrower than the last but
never empty: round 1 lacked maps and `split`; round 4's complaints are a
128-bit integer and a `?` operator. A fairer version of the condition would
count only gaps that forced a workaround above some size, or would compare
against the same question asked about an established language.

## After round 4

The gaps still open in the round 4 table were then closed:

| Gap | Change |
|---|---|
| No integer wider than 64 bits | `big`: integers of any size, with `+ - * / %` and comparisons |
| No standard "value or error" type | `result[T]`, built with `ok(v)` and `err(message)` |
| No shorthand for passing an error up | `let v = f()?` |
| No tuples | `(A, B)` types, `(a, b)` values, `let (a, b) = ...`, `.0` |
| No floating point | `float` |

Floats and tuples also cross to Rust and back.

One agent per affected task then checked the result (round 5):

| Task | Hidden tests | `put` (rejected) | Lines | Lines in round 4 (A / B) | Used |
|---|---|---|---|---|---|
| orderbook | 8/8 | 1 (0) | 174 | 182 / 169 | `big` for the notional total |
| route | 8/8 | 1 (0) | 147 | 128 / 119 | none of the new types |
| calc | 6/6 | 1 (0) | 227 | 239 / 271 | `result` and `?` throughout |
| bignum | 6/6 | 1 (0) | 115 | 209 / 240 | `big`, `result`, `?` |
| redact (Rust) | 6/6 | 1 (0) | 34 | 36 | a tuple returned from Rust |

What they reported was mostly places where the spec had not caught up: the
`print` and `str` tables still listed only int, bool and text; where `?` may
appear; that a `rust fn` body may return a Rust `Result`. Those are fixed.
Still wanted: a sorted container or a priority queue of structs (orderbook),
and top-level constants (route).

## Applications (six agents, looking for bugs)

Six Opus 5.5 agents each built a moderately complex application from SPEC.md,
in stages, comparing every way of running, and reported what broke. Five
applications were finished; the sixth agent attacked the tool directly.

| Agent | Built | Size | Bugs found |
|---|---|---|---|
| Spreadsheet | Formulas, ranges, dependency order, cycles, undo | 60 definitions, 1,075 lines | release stack |
| Lisp | Closures, big integers, tail calls, 65 built-ins | 48 definitions, 1,100 lines | release stack, lost output, `let _` |
| JSON query | A small `jq` on `serde_json` and `regex` | 82 definitions, 600 lines | `+=` evaluated twice, release stack |
| Web service | URL shortener with statistics on `tiny_http` | 49 definitions, 640 lines | rename of a type |
| Browser library | Markdown renderer as WebAssembly | 55 definitions, 960 lines | faults and recursion in WebAssembly |
| Breaker | (none; fuzzers and attack scripts) | about 260 generated programs | rename capture, unreadable stored forms, fault lines, stale code |

No agent found a case where interpreted, compiled, mixed and release runs
computed different results, other than how deep they could recurse. The
breaker's 260 generated programs, about 40 of which fault, agreed in all six
ways of running, fault messages included.

Confirmed and fixed, each with a regression test in `tests/run.sh` or
`tests/wasm.sh`:

| Bug | Severity |
|---|---|
| `mv` of a type missed inferred `let` types, leaving a database that failed `check` | data loss |
| `mv` to a name a local variable already had silently rebound calls to the local | wrong result |
| `1e400` was stored as `inf`, and `(7,)` as `(7)`; neither could be read back | database unusable |
| `xs[next(c)] += 5` called `next` twice | wrong result |
| Release executables had an 8 MB stack against 512 MB under `tern run` | crash |
| Running out of stack aborted with no fault and lost printed output | crash |
| A fault in a `while` condition was reported on the wrong line | misleading |
| Compiled code stayed in use after a `defs/` file was changed outside the tool | wrong result |
| `m[k] = f()?` was refused; once accepted, its stored form could not be read back | wrongly refused |
| In WebAssembly, each fault kept its memory, and thousands made the module unusable | crash |
| Interpreted WebAssembly overflowed at about 1,500 calls with no explanation | crash |
| `mv` of a function left bundles naming the old one | stale page |
| A comment after the last field of a struct; a comment after `}` taken as the next definition's documentation; `let _` twice; no `\r` escape; unknown `run` flags ignored | small |

Not fixed, and now stated in SPEC.md: memory is never given back in a native
program (the Lisp agent measured a million-iteration loop at 1.8 GB), and how
deep recursion can go differs between ways of running.
