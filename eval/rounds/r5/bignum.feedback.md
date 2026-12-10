# Feedback: bignum task

Result: the program (6 definitions, ~75 lines in `prog.caudle`) was accepted on the first
`put` and gave the expected output for the TASK example on the first run. I then
checked it against Python on 3000 random lines (all commands, 1-300 digit operands,
leading zeros, out-of-range n, over-long POW bases, extra spaces): byte-identical.
FACT 400 / POW of a 20-digit base to 200, 4000 lines: about 0.5 s.

## Spec problems
- `print` is listed in the I/O table as printing "an int, bool or text", but the Numbers
  section says `print`/`str` work on bigs and floats. Both are true, but the table should say so.
- `parse_big`: the spec says "an optional sign, then digits", but not whether leading
  zeros are fine (they are; `parse_int` spells that out, `parse_big` doesn't). I relied
  on it, and the tests confirmed it.
- Mixed `big * int` (`r = r * i` with `r: big`, `i: int`) is covered by "If one side is
  an `int` it is converted", but the next line ("Passing an int where a function expects
  a big is an error") made me unsure whether `big_pow(a, n)` or `r * i` would be rejected.
  An example of each would help.
- The precedence of `..` is stated only by example (`0..n + 1` runs to n). That was enough.
- Whether `str` of a negative big writes a leading `-` isn't stated (it does).
- `fields(t)` with no separator also splits on tabs. That's documented, but it's easy to
  miss when a task says "spaces". I used `fields(line, " ")` so that a tab makes the line
  an error (the task only lists spaces as separators; that ambiguity is in TASK.md, not SPEC.md).

## Missing features
- Nothing important. The built-in `big` type does all the arithmetic, so nothing had to be
  worked around. Small things:
  - No "strip leading zeros" or "digits as a small int with a limit" helper; I wrote
    `small_value` (8 lines) to compare n against 400/200 without overflowing on a 300-digit n.
  - No `in`/set-literal test for the command word; I used chained `||` (two lines).

## Tool problems
- None that I hit. `put` output (one `ok` line per definition, with added/replaced) is clear.
- Mildly surprising: `Err(_)` in a `match` on `result` was accepted, though the spec only
  shows `Err(message)` and mentions `_` for enum arms. I'd guessed right, but it isn't stated.

## Mistakes
- None: no rejected writes and no wrong results. (That's mostly because `big` meant there
  was no hand-written bignum code.)

## What worked well
- The built-in `big` type, `big_pow`, `parse_big` and `str(big)` made the task trivial and fast.
- `result[T]` with `err(...)` plus one `match` in `main` was a clean way to map every
  failure case to `ERROR k`.
- `is_digits`, `fields(t, " ")` and `input()`'s exact rules for blank lines and `\r`
  fitted the input format well.
- The spec is short and precise enough to write a correct program without experimenting.
