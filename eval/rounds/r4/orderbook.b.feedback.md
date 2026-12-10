# Feedback: order book in Caudle

## Spec problems
- `fields(t)` vs `fields(t, " ")`: clear, and the two-argument form was exactly what TASK.md needed (spaces only, so a tab makes the line rejected). No complaint, but the spec could say explicitly whether `fields(t)` also splits on `\r`.
- Not stated: whether a struct held in a `map` and also in a `list` is the same object (it is, per the "references" section, and my cancel relies on it). It follows from the text but an explicit example with a map value would help.
- The `if ... { a } else { b }` expression form: not stated whether a branch can be a function call returning a list (I used it to pick `b.asks`/`b.bids` and it worked as an alias, not a copy). Worth saying.
- Line 253 of SPEC.md has a stray blank line splitting the Lists table, so `sort_by` and `heap_push` render as a separate headerless table.

## Missing features
- Big integers / 128-bit ints: notional can reach ~3e21 (3000 trades x 1e9 x 1e9), beyond int64. Wrote a two-limb base-1e18 accumulator plus `pad_left` printing (~12 lines). An `int128` or a checked-overflow fault would have been nicer than silent wrap; the spec's warning about wrapping was very helpful though.
- A sorted map / ordered container: used a sorted `list[Order]` with linear-scan `insert` (~10 lines). Fine at 3000 lines.

## Tool problems
- None hit. `put` output listing each definition with its signature and "(added)" was clear.

## Mistakes
- None: the program checked on the first `put` and produced the example output on the first run. Edge-case tests (leading zeros, 10 digits, `+5`, `-1`, lower-case command, tab separator, wrong field counts, CRLF line, reused id after a trade, int64 overflow of notional, 3000-line input) all gave the expected results.

## What worked well
- SPEC.md is compact and sufficient; the explicit notes on reference semantics, `input()` handling of `\r` and final newlines, and int wraparound anticipated every question I had.
- `is_digits`, `fields(t, seps)` and `pad_left` were exactly the right primitives.
- Fast: a 3000-line run takes ~10 ms.
