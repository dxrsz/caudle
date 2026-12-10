# Feedback on Caudle (bignum task)

Result: the whole program (13 functions, ~200 lines) was accepted by the first
`put` and produced the TASK.md example output exactly on the first run. I then
checked it against a Python oracle on 8 random files of ~400 lines each (mixed
valid/invalid commands, 299/300/301-digit numbers, leading zeros, extra spaces,
POW/FACT limits) with zero differences. FACT 400 plus POW of a 20-digit number to
200 runs in ~0.03 s.

## Spec problems

- `fields(t)` splits on spaces *and tabs*. TASK.md says fields are separated by
  spaces only, so I could not use `fields` and wrote my own split on `" "`. Not a
  spec bug, but whether a tab is a separator (and whether a line of only tabs is
  "blank") is a TASK ambiguity worth a sentence. I treated tabs as ordinary
  bytes, so `ADD\t1 2` and a tab-only line print `ERROR k`.
- No statement of evaluation cost: `repeat`, `slice`, `push` are presumably O(n)/
  amortised O(1), and text `+` is documented as copying, but list
  indexing/assignment cost is not stated. It was fine in practice.
- `str(x)` has no padding/format option; the spec does not mention how to
  zero-pad (I used `substr("0000", 0, 4 - len(s)) + s`).
- Not stated whether `for i in a..b` with `a > b` runs zero times (I relied on it
  for `for i in 2..n + 1` with n = 0 or 1, and it does run zero times).
- Not stated whether `print` of a text containing `\n` is fine (it is; I joined
  all output lines and printed once).

## Missing features

- Splitting on spaces only: `split` + filter empties, 7 lines.
- Zero-padded integer formatting: 1 line with `substr` on a literal.
- Arbitrary precision integers (the whole task, expected): ~120 lines of
  base-10000 limb arithmetic (parse, print, cmp, add, sub, mul, mul-by-small).
- `char is digit` helper (`is_digit`): 2 lines inline comparison against `'0'`/`'9'`.
- A `for i in reversed range` / step: used `var i` + `while i >= 0`, ~4 lines each
  in two places.
- Early-exit-from-list membership like `cmd in ["ADD", ...]`: wrote an `||` chain.

## Tool problems

- `i++` gives `syntax error, line 3: expected an expression, found `+``. Every
  other error I provoked was excellent; this one could say "use `i += 1`".
- `show` rewrites my one-line `if x { return y }` into three lines and adds types
  to every `let`; fine, but it means a `show` -> edit -> `put` round trip changes
  the formatting of code I didn't touch.
- Nothing surprising about `put`/`run` otherwise. The `ok ... (added)` listing
  plus "checked 13 of 13 definitions" was clear.

## Mistakes

- None rejected by `put` and no wrong results in the real program. (I
  deliberately provoked errors in `./scratch.db` to judge messages: reassigning a
  `let`, untyped `[]`, missing return, `text + int`, `i++` -- all caught with
  clear messages except `i++` as noted.)
- One self-inflicted shell mistake (storing `./caudle --db x` in a zsh variable and
  calling `$T`, which zsh doesn't word-split); unrelated to Caudle.

## What worked well

- SPEC.md is short and complete enough to write a correct 200-line program
  without any experiments. Precedence, division semantics, `input()` line
  handling (`\r`, final newline) and the no-shadowing rule were all spelled out.
- Error messages name the function, the line and usually the fix
  (`declare it with var`, `write let xs: list[int] = []`).
- Fault output with `line N of caudle show NAME` plus the source line is very
  useful.
- Checking all definitions atomically on `put` meant there was never a half-
  updated database.
