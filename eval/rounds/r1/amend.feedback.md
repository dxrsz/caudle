# Feedback on Caudle (amend task)

Outcome: one `put` of 10 definitions (2 structs changed, 3 functions added, 5 replaced)
was accepted on the first try; the TASK.md example matched exactly and my own edge
tests (field counts, leading zeros, AMEND ordering of checks, self-trade skip
with a better-priced own order, `-` owners, per-level owner counts) behaved as
I expected. No rejected writes.

## Spec problems

- Not stated whether `let x = expr` (no type annotation) is allowed. The stored
  form always has `let x: T = ...`, and the example in the spec omits types, so I
  guessed it is OK; it was. A single sentence ("types of `let`/`var` are inferred
  from the initialiser except for empty lists") would remove the doubt.
- "No shadowing ... where the first is still visible": unclear whether a `let b`
  in the `if` branch and a `let b` in the `else` branch conflict. I avoided the
  question by naming them `b`/`b2`, so I don't know the answer.
- The interface-change rule says users that no longer check must be submitted in
  the same `put`, but it doesn't say whether struct literals / field access count
  as "using" a struct's interface (adding a field broke the `Order { ... }`
  literal in `place` and the `Book { ... }` literal in `main`). I resubmitted
  those pre-emptively; the spec could say explicitly that adding a field breaks
  every struct literal of that type.
- `str(x)` on an int with `parse_int("007")` etc.: fine, but no mention of what
  `parse_int` does with more than 18 digits (overflow wraps? faults?). Not needed
  here thanks to the 9-digit limit.
- Field assignment through an index (`side[at].qty = qty`) is not shown in the
  statement examples (only `xs[0] = 7` and `p.x = 3`). It works.

## Missing features

- String formatting / join: the existing code had 7-deep nested
  `text_concat(...)` chains. Using the `+` short form made it readable, so
  this is mostly a display issue: `show` re-expands everything back into the
  nested form, which makes the stored program very hard to read
  (e.g. the SUMMARY line). A variadic concat or keeping `+` in the stored form
  would help.
- Maps / dictionaries: owner -> (bought, sold) needed three parallel lists plus a
  linear-search helper `position_index` (~12 lines) and a lookup in
  `print_position` (~8 lines). Distinct-owner counting per level used a
  `seen: list[text]` + `contains` (~4 lines).
- No sort for text / no generic sort; not needed here.
- No optional / tuple return: `amend` returns bool "accepted" while also
  printing, mirroring `handle`. Fine but a bit awkward.

## Tool problems

- None hit as errors, so I can't quote bad messages. The `put` report was very
  helpful: it said which definitions had interface changes and listed
  "rechecked 4 dependent(s): find, remove_at, cancel, print_top", which told me
  exactly which untouched code was re-validated.
- `show --all` prints the expanded storage form, so the code I read is much
  noisier than the code I write (`text_concat` nests, `list_len`, `text_eq`).
  I copied functions out of `show` and rewrote them in short form; a
  `show --short` would save effort.
- Changing a struct and a function signature (`place` gained a 6th parameter,
  `best_match` a 4th) meant I had to know all callers myself; I relied on
  reading the code rather than `caudle users`, which I didn't need because the
  program is small. For a big program, an error listing "these callers no
  longer check" would be the main workflow, and it would be worth documenting
  what it looks like.
- `ls` prints struct signatures on one line and then `show --all` prints them
  again multi-line; harmless.

## Mistakes

- None that produced a rejected write or a wrong result. Places I was careful:
  order of AMEND checks (field count and qty validity before NOTFOUND, and
  "not smaller" only after the order is found) -- logic, from TASK.md;
  adding owners to the SUMMARY set only after the BUY/SELL is accepted -- logic.

## What worked well

- Atomic, all-or-nothing `put` with per-definition status lines and
  "interface changed/unchanged" labels.
- Short forms (`+`, `==` on text, `len`, `str`, `print`) accepted as input.
- Lists/structs as references made mutating `side[at].qty` and the book state
  trivial.
- Small, complete spec: everything I needed was in 130 lines.
