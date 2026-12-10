# Feedback: bignum task

Result: the program went into work.db on the first `put` with no errors. It matched the TASK.md example on the first run and matched a Python reference on 5 random 400-line tests (with errors, leading zeros, extra spaces and limit cases). It runs 900 heavy lines (FACT 400, POW with 20 digits to the 200th, MUL of two 300-digit numbers) in about 0.75 s.

## Spec problems
- `fields(t)` splits on spaces and tabs, but this task wants spaces only. The spec covers this well with `fields(t, " ")`. One small gap: it does not say whether `fields` treats `\r` as a separator. It does not matter here because `input()` strips a CR before a line break, but I had to think about it.
- The `if` expression is shown with text branches. It does not say whether the branches can be ints or negative literals (`if c { -1 } else { 1 }`). They can, as I found by trying.
- `var r = [1]` then `r = mul_big(r, [i])`: the spec does not say whether a list literal passed straight as an argument gets its type from the parameter. It does, and that worked.
- In `for i in 2..n + 1`, the note that the whole expression is the bound was useful and correct.

## Missing features
- No big integers. I wrote base-10000 limb arithmetic (parse, print, compare, add, sub, mul, trim): about 110 lines. The spec suggests a Rust crate (num-bigint) instead. I chose pure Caudle so I would not depend on a crate download or build, and the task is small enough for it.
- No `Option` or result type for "error or value". I used an empty text `""` as the error sentinel from `run_line` (0 extra lines, but slightly hacky). A built-in `Result`-like enum would be cleaner. I could have declared one myself, which would take about 5 lines.
- No `?:` ternary, but the `if` expression covered it.

## Tool problems
- None hit. `put` printed a clear per-definition `ok ... (added)` summary, and `run` was instant.
- One minor surprise: `put` on a database that does not exist yet creates it silently. That is fine, but a typo in `--db` would quietly create a new, empty database.

## Mistakes
- None. Nothing was rejected and there were no wrong results. The only places I was unsure (whether a list literal can be a typed argument, and `if` expressions with ints) worked as I guessed.

## What worked well
- SPEC.md was compact and complete enough to write about 200 lines correctly on the first try.
- `is_digits`, `pad_left`, `fields(t, seps)` and `repeat` were exactly the helpers this task needed.
- The rules on wrapping ints and on lists being passed as references were stated up front, which kept me from making mistakes in `mul_big` (in-place limb updates, with carries kept well under 2^63).
- `input()` handling CRLF and a missing final newline meant no extra edge-case code.
