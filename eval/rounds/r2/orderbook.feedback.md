# Feedback: order book in Caudle

The whole program (2 structs, 7 functions, ~130 lines) was accepted by the first
`put`. It produced the exact output on the first run of the TASK.md example, and it
was right on every edge case I tried. A worst-case input (1500 resting levels, then
1500 `BOOK`s) runs in about 0.6 s.

## Spec problems

- `fields(t)` splits on spaces **and tabs**, but TASK.md says fields are separated by
  spaces. The spec does not say whether `split` handles repeated separators, so I
  checked it by experiment (it gives empty pieces, as the `split("a,,b")` example
  suggests) and wrote `split_spaces`. A tab now makes a line be rejected. This is a
  task question more than a spec question, but a `fields` variant that takes a
  separator would have removed the doubt.
- Whether `var other = asks` makes `other` an alias, so that `remove_at(other, 0)`
  changes `asks`, follows from "lists are references", but no example shows
  reassigning a `var` that holds a list. I relied on it, and it works.
- The spec does not say whether `continue` inside `if ... { push(...); continue }` on
  one line with `;` is allowed inside braces. It is, but the "one statement per line
  (or separate with `;`)" rule is the only hint.
- The spec does not say whether `for n in 0..len(lines)` with `continue` still steps
  `n` (it does).
- The spec does not say whether `remove_at` returns a struct that can be used after it
  leaves the list (it can).
- `parse_int` accepts `+5`, and `is_int` would too. Validating "digits only" therefore
  needs a manual loop. The spec is clear about this; I mention it because it is an easy
  trap.

## Missing features

- **Digit check / `is_digits(t)`**: wrote a loop over `ord` (about 5 lines).
- **Split on one separator, dropping empty pieces**: `split_spaces` (about 7 lines).
- **Sorted container or a priority queue / custom sort**: kept each side as a list in
  priority order with linear-scan `insert` (`rest`, about 10 lines). This is fine at
  3000 lines but would be O(n^2) on larger inputs.
- **Conditional expression** (`if c { a } else { b }` as a value): wrote
  `var other = asks; if !is_buy { other = bids }` and similar for `TOP` (3 lines each,
  4 places).
- **`str` with formatting / string interpolation**: long `" " + str(...)` chains for
  `TRADE` and `SUMMARY`. They are verbose but work.

## Tool problems

- There were none of note. The error messages I provoked on purpose in a scratch
  database were clear and actionable, for example:
  "`y` is already defined here; choose another name",
  "`a` cannot be reassigned; declare it with `var`", and
  "`h` must end with `return` on every path (it returns int)".
- `put` printing one `ok` line per definition, plus "checked 9 of 9", is good
  confirmation.
- `show` adding inferred types to `let`/`var` (`var other: list[Order] = asks`) is a
  helpful way to check what the checker inferred.
- A minor surprise: since there are no source files, I kept my own `prog.caudle` as the
  source of truth and re-`put` the whole thing. Nothing tells you whether the database
  has drifted from your scratch file. A `caudle diff FILE` command would help.

## Mistakes

- No rejected writes and no wrong results in the main program. The probes I wrote on
  purpose (shadowing, reassigning a `let`, a missing return) were rejected as
  expected, with nothing stored.
- One thing I paused on was my own logic, not the language: deciding that a line of
  tabs is not "only spaces" and is therefore rejected, rather than ignored.

## What worked well

- The small, regular language. Everything I guessed from the spec worked the first
  time: reference semantics for structs in lists (`r.qty -= q` updates the resting
  order), `remove_at` returning the item, and `&&` short-circuiting before indexing.
- An all-or-nothing `put` with every error listed at once.
- `input()` handling `\r\n` and a missing final newline, which removes a whole class
  of grading bugs.
- No shadowing plus block-scoped names. Being able to reuse `i` in sibling loops was
  convenient.
- The interpreter is fast enough that the simple O(n^2) design was fine.
