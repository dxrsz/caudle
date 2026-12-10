# Feedback on Caudle (bignum task)

Outcome: the 16-definition program was accepted by `put` on the first attempt,
matched the TASK.md example exactly, and matched a Python reference on six
randomized files of ~400 lines each (mixed valid/invalid commands, extra
spaces, leading zeros, 301-digit fields, FACT/POW limits) plus hand edge cases
(FACT 400, POW 99999999999999999999 200, POW 0 0, SUB 0 0, DIGITS 000).

## Spec problems

- `input()` line splitting is under-specified. By experiment: a trailing
  newline does not produce an extra empty line, a final line without a newline
  is still returned, and a trailing `\r` is stripped (`"b  \r"` came back with
  length 3). None of this is stated; it matters for line numbering in tasks
  like this one.
- The cost of `+` on text is not stated. I did not know whether repeated
  `s = s + part` is quadratic, so I wrote a pairwise join (see below). A
  sentence on the performance of text concat and list push would help.
- Not stated whether `let` without an annotation infers a list type from a
  function result (it does: `let a = from_text(...)`), or whether a `var`
  holding a list can be rebound to another list (it can). Only the
  empty-literal case is documented.
- Wrapping overflow of `int` is stated, but not whether `parse_int` faults or
  wraps on an over-long number. I avoided it (compared n as a bignum), so this
  is untested.
- Not stated whether `for i in a..b` with b < a runs zero times (assumed, and
  it did for `2..1` in FACT 0 / FACT 1), or that `continue` works in both loop
  kinds (it does).
- The `--db` argument is not described at all in SPEC.md (only the task told
  me to use it). It turns out to be a directory, not a file.

## Missing features

- No list/text join: wrote `join_all` (~14 lines), a pairwise join. Possibly
  unnecessary if concat is cheap; a `join(list[text], sep)` builtin would
  remove it.
- No string split: wrote `split_fields` (~17 lines) with `ord`/`substr`.
- No `max`/`min`: inline `if` (~2 lines, a few places).
- No left-pad / format width: wrote `pad4` (~7 lines).
- No sized list constructor (`[0] * n`): push loop (~3 lines).
- No result/option type: used `""` as an error sentinel from `eval_line`
  (fine here, but a real result type would be cleaner).
- No char literals or `is_digit`: compared `ord(...)` against magic numbers
  48, 57, 32.

## Tool problems

- `put` reports only the first error in a definition. Submitting a body with
  `let x = 3` (shadowing a parameter) followed by `return x + "a"` printed
  only `` error in fn `q`: line 2: `x` is already defined here; choose another name ``;
  the type error on line 3 was not shown. Several errors per put would save
  round trips.
- The messages I saw were otherwise good: the empty-list one suggests the fix
  (`` an empty list needs a type here: write `let xs: list[int] = []` ``), and
  the runtime fault `substr range 1..5 is out of range (length 2)` is clear.
  But faults carry no function name or line, so finding which `substr` failed
  in a bigger program would be hard.
- `show` prints the expanded form (`text_concat(text_concat(...))`,
  `print_int(list_len(ls))`), which is much harder to read back than what I
  submitted; an option to show the short form would help.
- Minor: `--db x.db put` creates the database silently, and it is a directory
  (my `rm t.db` failed with "is a directory"). A typo in the db name would
  silently start a fresh empty program.

## Mistakes

- No rejected writes and no wrong results on the real program. The only
  errors were deliberate probes (shadowing, untyped empty list, out-of-range
  substr) to see the messages.
- My own scratch cleanup failed (`rm` on the db directory), which aborted a
  chained shell command and lost my first write of this file: cause was the
  tool's undocumented storage layout plus my `&&` chaining.
- One decision that could differ from the hidden tests: only the space
  character separates fields (per TASK.md), so a tab in a line yields
  `ERROR k`. That is a reading of the task, not a language issue.

## What worked well

- The language is small enough that the whole SPEC fits in one read, and code
  written from Go/Rust intuition checked first time.
- Atomic `put` with per-definition "added / replaced, interface unchanged"
  reporting is clear and reassuring.
- Performance was fine: FACT 400 and a 20-digit number to the 200th power run
  in milliseconds; a 400-line random file runs well under a second.
