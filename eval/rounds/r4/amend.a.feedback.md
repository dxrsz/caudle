# Feedback

## Spec problems

- The interface-change rule was clear and accurate: adding `owner` to `Order` and three fields to `Book` needed `main` and `place` (the struct literals) in the same put, exactly as described. The tool also rechecked unchanged dependents (`find`, `remove_at`, `cancel`, `print_top`) and said so.
- `ls` lists `sort_ints` as "takes the place of the built-in `sort_ints`", but SPEC.md documents the built-in as `sort` (with `@sort_ints` only as a stored name). It was unclear whether a user function named `sort_ints` shadows `sort(xs)` calls too. It didn't matter here, but SPEC.md should say how shadowing works with the stored names.
- The table of list built-ins is split by a blank line before `sort_by`, so in some renderers it shows as two tables. Minor.
- SPEC.md does not say whether `show` output (with typed `let`s) round-trips exactly. In practice I edited `show --all` output and put it back without problems.

## Missing features

- No set type. I used `map[text, bool]` + `len` for the distinct owners (per level and overall), as SPEC.md suggests. That was fine, about 0 extra lines.
- No way to return "rejected" and "printed something" separately without an enum. I kept the existing `bool` convention (the handler prints and returns true, or returns false to reject), so no workaround was needed.
- I didn't need anything else.

## Tool problems

- None blocking. The `put` report ("replaced, interface changed", "rechecked 4 dependent(s)") was very helpful for seeing what a change reached.
- The existing program redefines `fields`, `find` and `remove_at`, which shadow built-ins. `ls` flags this, which is good. Without that note, reading `remove_at(resting, at)` would have been confusing.

## Mistakes

- None. My first `put` was accepted and the example passed on the first run. I edge-tested these cases: invalid AMEND quantity (`0`, `abc`, wrong field count) is rejected before the NOTFOUND check; `AMEND` with a quantity equal to the remaining quantity is rejected; leading zeros print without them; a crossed book left by self-trade prevention; an explicit owner `-` behaves like no owner; 6 fields is rejected; AMEND after CANCEL prints NOTFOUND; a reused id after cancel is rejected.
- Judgment call, not a confirmed mistake: `POSITION -` reports trades by ownerless orders, which treats `-` like any other owner name. The task does not say otherwise.

## What worked well

- Changing the program in place was easy: `show --all`, edit a scratch file, `put` the changed definitions only.
- The all-or-nothing put and the clear list of rechecked dependents made a struct change across several functions feel safe.
- References into lists (`side[at].qty = q`) and `get(m, k, 0)` were handy for this kind of state.
