# Feedback: bignum task

Result: the program went in with one `put` (11 definitions, all checked first time), passed the
TASK.md example exactly, matched Python on 5 random files of 399 lines each (every command,
leading zeros, extra spaces, blank and space-only lines, bad field counts, signs, tabs, over-long
fields, `n` over its limit, over-long `POW` bases), and handles CRLF input and empty input.
600 heavy commands (FACT 400, POW of a 20-digit number to 200, 300x300-digit MUL) take about 3.3 s.

## Spec problems
- `fields(t, seps)`: it is clear that tabs are no longer separators when `seps` is `" "`, but the
  spec does not say what happens to a lone tab (I assumed and confirmed that `fields("\t", " ")` is `["\t"]`).
- Nothing about performance: whether `+` on text, `repeat`, or list indexing is cheap. I guessed
  from the hint about `join` and used base-10000 limbs in a `list[int]`; it was fast enough.
- Type inference for `var r = [1]` and then `r = mul_big(r, [i])` (a list literal passed where
  `list[int]` is expected) is not spelled out, though it worked as I hoped.
- Not stated whether `print` buffers output or how expensive many `print` calls are, so I joined all
  output and printed once. (The single final `print` also needs care with "no output at all":
  I guard with `if len(out) > 0`.)
- `max`/`min` exist, but there is no mention of whether `for k in len(s)..4` with `len(s) > 4` is ok
  (it is: the spec does say a..b runs zero times when a >= b, which covered it).

## Missing features
- No big-integer type or library: wrote add/sub/mul/compare/parse/format on limbs (~130 lines).
  A `rust fn` with `num-bigint` would have been an option, but I kept it pure Caudle.
- No left-pad / zero-pad formatting for ints (`str` with width): wrote a 3-line pad loop.
- No `if` expression or ternary: several small `if/return` ladders (e.g. CMP result, cmp_big) of
  ~6 lines each instead of one line.
- No sum types for "error or value": I used the sentinel texts `"!"` (error) and `""` (nothing) as the
  result of `handle`. Fine here, but it is a convention the checker cannot help with.
- No `strip_leading("0")`-style text helper: a 4-line loop in `small_value`.

## Tool problems
- None hit. The `put` output (one `ok` line per definition plus "checked 11 of 11") is clear.
- Mild surprise: `--db` must come before the subcommand; the spec says so, I just noted it.

## Mistakes
- None rejected and no wrong results. (Partly luck: the language is close enough to Rust/Go
  that my first draft type-checked.) One thing I double-checked by reasoning rather than error:
  no shadowing means I named loop variables carefully (e.g. `k` vs `i`) in `handle`.

## What worked well
- The spec is short and complete enough to write a ~280-line program first try.
- `input()` handling of `\r\n` and a missing final newline matched exactly what the task needed.
- `is_digits`, `fields(t, " ")`, `repeat`, `join` were exactly the right primitives.
- Whole-file `put` that is atomic and idempotent makes iterating painless.
