# Feedback

## Spec problems

- SPEC.md does not say whether a map stored in a struct field can be updated
  with `book.bought[k] = v` (the "any mix of index and field" note only shows
  lists). It works; I found out by trying.
- The interface-change rule (resubmit users of a changed struct) is described
  well, but it is not stated whether functions that only *read* the struct
  (no literal) are rechecked silently. The `put` output answered it
  ("rechecked 4 dependent(s)"), which was reassuring.
- Not a Caudle problem, but TASK.md leaves `POSITION -` unspecified (does the
  anonymous owner accumulate a position?). I chose to track `-` like any other
  owner.

## Missing features

- No set type: I used `map[text, bool]` for distinct owners (0 extra lines,
  just slightly odd) and a `list[text]` + linear `contains` for distinct
  owners per level (3 lines).
- No struct update / default field values: adding three fields to `Book` meant
  editing the one `Book { ... }` literal. Trivial here, would be annoying with
  many literals.

## Tool problems

- None encountered. The single `put` of 8 definitions (two struct interface
  changes, two function signature changes, one new function) succeeded on the
  first attempt, and the output clearly listed replaced/added definitions,
  whether each interface changed, and which dependents were rechecked.
- `show --all` printing struct and function bodies with explicit types made
  the existing program easy to read and to copy-edit.
- Minor surprise: the existing program defines `fields`, `find`, `remove_at`
  and `sort_ints` that shadow built-ins; `ls` flags this clearly, which helped
  avoid confusion (e.g. `find` here takes a `list[Order]`).

## Mistakes

- None: no rejected writes and no wrong outputs. The example matched exactly on
  the first run, and my extra edge-case tests (field counts, zero / leading-zero
  quantities, AMEND to an equal quantity, AMEND of an unknown id with an invalid
  quantity, self-trade skipping with `-` owners, queue position after AMEND)
  gave the results I expected.

## What worked well

- Editing in place: `show --all` -> edit text -> `put` the changed definitions
  only. Atomic, all-or-nothing writes with dependency rechecking made a
  struct-changing edit feel safe.
- References semantics for lists/structs (`var side = book.bids`) made the
  existing code easy to extend (`side[at].qty = qty` for AMEND).
- `get(m, k, default)` for counters was exactly what was needed.
