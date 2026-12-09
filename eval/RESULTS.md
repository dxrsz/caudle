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
