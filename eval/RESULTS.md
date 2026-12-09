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
