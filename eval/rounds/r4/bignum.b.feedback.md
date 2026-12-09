# Feedback: bignum task

Result: the program (13 definitions, ~190 lines) was accepted by the first `put` and produced the
example output exactly on the first run. I then checked it against Python on 5 random files of ~400
lines each (all commands, leading zeros, 300/301-digit fields, blank and space-only lines, tabs,
wrong field counts, FACT/POW limits written with leading zeros, `POW 0 0`): all matched.

## Spec problems
- `fields(t)` vs `fields(t, " ")`: the TASK says fields are separated by spaces only, so I used
  `fields(line, " ")`. The spec documents this well. It is not stated what `fields(t)` does with
  `\r` or other whitespace (only "spaces and tabs"), which was fine here but worth one sentence.
- `if` used as an expression: the spec says "each branch is one expression"; it was not clear that
  `return if c < 0 { "LT" } else if c == 0 { "EQ" } else { "GT" }` (an if-expression directly after
  `return`, with an `else if` chain) parses. It does, but I was guessing.
- `repeat(0, n)` returns a `list[int]` that I then index-assign; the spec does not say the result
  type is inferred from `v`, though it obviously is.
- `for i in 2..n + 1` - the spec's explicit note that the whole `n + 1` is the bound was helpful.
- No mention of whether `max`/`min` exist for texts (I only needed ints).

## Missing features
- No built-in big integers. Expected for the task; I wrote base-10000 limb arithmetic
  (parse, to-text, compare, add, sub, mul, mul-by-small, trim: ~110 lines). The spec suggests a
  Rust crate, which I avoided to keep the program self-contained and avoid a crate download.
- No `lstrip`-style "strip leading char" helper; wrote two small `while ord(t, s) == '0'` loops
  (~3 lines each).
- No reverse `for` range (`for i in (0..n).rev()` or a step); used `var i` + `while i >= 0` twice
  (~4 lines each).
- No `Option`/nullable return: I used `""` as an error sentinel from `eval_line` and `-1` from
  `small_value` rather than declaring an enum. Fine here, but an enum would have been ~5 more lines
  plus a `match` at each call.

## Tool problems
- None hit. `put` output (`ok fn ... (added)`, `checked 13 of 13 definitions`) is clear.
- Startup/run time was not an issue (a 400-line random file including FACT 400 and big POWs runs in
  well under a second).
- Mild surprise: `put` of a file with a `main` in it does not run anything; obvious in hindsight.

## Mistakes
- None: no rejected writes and no wrong results. The only design choices that needed care were task
  rules (POW length counts leading zeros; n limits are on value, so `000400` is valid and `0401` is
  not; a 301-digit field is an error even for DIGITS), which were my logic, not the language.

## What worked well
- The spec is compact and complete enough that a 190-line program checked first try.
- `input()` semantics (final newline, `\r` handling) were spelled out precisely, which matters for
  exact-output tasks.
- `is_digits`, `pad_left`, `fields(t, seps)` were exactly the helpers this task needed.
- Integer division/remainder semantics stated explicitly; lists as references made in-place
  `big_trim` natural.
