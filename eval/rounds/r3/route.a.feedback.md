# Feedback: cheapest routes on a grid

The program (6 definitions: heap_push, heap_pop, cell_cost, dijkstra, good_num, main)
was accepted on the first `put` and matched the TASK.md example on the first run.
I also checked it against a Python reference on a random 50x50 grid with 3000
queries (identical output) and on hand-written edge cases (CRLF line ends,
tabs, signs, 5-digit numbers, 3 fields, out-of-range, spaces-only lines, NO PATH).

## Spec problems
- The precedence of `..` in `for i in a..b` is only described by example
  (`0..n + 1`). It does not say whether the left bound can also be an
  expression (`rows + 1..len(lines)`); I relied on it and it worked, but the
  spec should state that `..` is looser than every arithmetic operator on both sides.
- `fields(t, seps)`: not stated what happens with an empty `seps`.
- `is_digits` says "the bytes 0-9"; good. But `is_int`/`parse_int` accepting a
  sign and leading zeros is easy to miss when validating "1 to 4 decimal
  digits" input; an example of strict validation would help.
- Not stated whether `print` of a text containing `\n` is fine, or whether
  output is buffered (performance of many `print` calls). I collected lines in a
  list anyway, which turned out unnecessary to know.
- `repeat(false, n)` works for bools; the spec only shows ints. Minor.
- The spec does not say how fast `run` is (interpreted vs compiled). A 50x50
  Dijkstra with 3000 queries ran in ~10 ms, so it is clearly fast, but I didn't
  know that when choosing between an O(V^2) and a heap-based algorithm.

## Missing features
- No priority queue / heap in the library: wrote a binary min-heap over
  `list[int]` (~35 lines), packing `(dist, cell)` into one int as
  `dist * 8192 + cell` because there are no tuples and no custom comparisons.
- No tuples / multiple returns: fine here, but the packing trick above is the
  workaround (1 line each side).
- No constant or global arrays: the direction arrays `dr`/`dc` are rebuilt
  inside the loop (2 lines; could be hoisted, but no globals).
- No `char in text` / `contains` helper for "is this byte one of ..." (I used
  comparisons; 1 line).

## Tool problems
- None hit. The `put` output ("ok fn ... (added)", "checked 6 of 6
  definitions") was clear. I did not trigger any error messages, so I cannot
  judge their quality.
- Mildly surprising: there is no way to see a diff of what `put` would change
  before writing (a `--dry-run`/check-only mode would be useful when working
  directly in work.db).

## Mistakes
- None: no rejected writes and no wrong results. The only risk I identified
  was query validation (signs, tabs, >4 digits, leading zeros); handled with
  `fields(line, " ")` (spaces only, so a tab makes a field non-digit -> BAD) plus
  `is_digits` and a length check, instead of `is_int`, which would wrongly
  accept `+1`/`-0`.

## What worked well
- SPEC.md is compact and complete enough to write a correct program in one go.
- `input()` semantics (CRLF stripping, no trailing empty line) are precisely
  specified, which matters for exact-output grading.
- `fields(t, " ")` vs `fields(t)` distinction was exactly what strict parsing needed.
- Explicit statement that lists are references and `repeat` shares values
  prevented a classic grid bug.
- Fast execution and a fast check/store cycle.
