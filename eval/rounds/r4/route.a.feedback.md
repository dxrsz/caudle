# Feedback: cheapest routes on a grid

## Spec problems
- The Lists table is split in two by a blank line before the `sort_by` row (SPEC.md ~line 253), so in a rendered view `sort_by` / `heap_push` appear as a headerless orphan table. Minor, but it makes the heap functions easy to miss.
- `heap_push`/`heap_pop`: not stated whether `heap_pop` on an empty list faults (presumably, like `pop`), nor whether the list must only be touched through the heap functions (I assumed so).
- `repeat(v, n)` with a `bool` worked as expected, but the spec only shows ints; a sentence saying any `v` is fine would help.
- `fields(t, seps)` is well specified, including "only separators gives an empty list" - that was exactly what I needed for query parsing.
- Not stated whether `for x in a..b` bounds may be arbitrary expressions with `+` on the left (`rows + 1..len(lines)`); it worked, but precedence of `..` vs `+` is only given for the right-hand side example.

## Missing features
- No tuples/pairs for the priority queue: packed `cost * 10000 + cell` and unpacked with `/` and `%` (~3 lines). Fine, and the spec suggests it.
- No direction arrays idiom / no tuples: wrote a 4-way `if/else if` chain on `k` to move up/down/left/right (~3 lines). Two parallel `list[int]` of dr/dc would also work.
- No "is only spaces" helper: wrote a 6-line `blank` function (could also have used `len(fields(line, " ")) == 0`, which I realised afterwards).

## Tool problems
- None hit. `put` output (`ok fn ... (added)`, `checked 4 of 4 definitions`) was clear. Running was instant even on a 50x50 grid.
- Slight surprise: `run` prints nothing about compile vs interpret, so I couldn't tell which mode ran (didn't matter here).

## Mistakes
- None: the first `put` was accepted and the first run matched the example. Verified Dijkstra results on a random 50x50 grid against an independent Python implementation (COST, REACHABLE and DIST all matched), and tested CRLF input, NO PATH, tabs, signs, 5-digit numbers, 3 fields, out-of-range, leading zeros and a last line without newline.

## What worked well
- The language reads like a small Go/Rust hybrid; I could write the whole program from the spec with no trial and error.
- `input()` semantics (CR stripping, final newline handling) are spelled out precisely, which removes a classic source of exact-output bugs.
- `is_digits`, `fields(t, " ")`, `parse_int` accepting leading zeros, and built-in `heap_push`/`heap_pop` covered everything the task needed.
- Atomic `put` with per-definition status lines.

## Interpretation choices (task, not spec)
- Only the space byte counts as a separator / blank in queries; a tab makes the line `BAD`.
- Signs (`+1`, `-1`) are `BAD` since integers are "1 to 4 decimal digits".
