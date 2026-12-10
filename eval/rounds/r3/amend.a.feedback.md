# Feedback

## Spec problems

- `ls` output shows notes like "takes the place of the built-in `sort_ints`", but SPEC.md never lists `sort_ints` as a built-in name you can write; it only appears as a stored name (`@sort_ints`) in the last section. It is unclear whether shadowing applies to the stored `@` names or only to the short names.
- SPEC says empty `{}` takes its type "from a struct field". It does, but the example only shows `let m: map[text, int] = {}`. An example of `Book { m: {} }` would have saved me a moment of doubt. (It worked.)
- It does not say whether a `map[text, bool]` used as a set is the usual idiom. There is no set type and no `keys`-free way to count other than `len(m)`. That worked fine, but one sentence would help.
- The `put` rules explain interface changes well. They do not say whether adding a parameter to a function that is only called from functions also being replaced in the same `put` is fine. It is, and the output ("rechecked 4 dependent(s)") confirmed it.

## Missing features

- No set type: I used `map[text, bool]` for distinct owners overall (0 extra lines) and a `list[text]` plus the program's `contains` for distinct owners per level (about 3 lines).
- No default or optional arguments: I added an `owner` parameter to `place` and `best_match` and updated the callers. That is trivial here.
- Nothing else was missing for this task.

## Tool problems

- None hit. The single `put` of 8 definitions was accepted the first time. The report (`replaced, interface changed`, `rechecked 4 dependent(s): ...`) was clear and reassuring.
- Mildly surprising: `show --all` prints every `let`/`var` with an explicit type, so the existing code is more verbose than what you would write. This is documented, though.

## Mistakes

- None. No rejected writes and no wrong outputs. The example matched on the first run. I also tested: AMEND with leading zeros, qty equal to or larger than the remaining quantity, zero, a non-digit qty, a wrong field count, NOTFOUND before the qty-size check, queue position kept after AMEND, explicit owner `-` (self-trading allowed, not counted in owners=), POSITION for `-`, a 6-field BUY, a reused id, and a zero price with an owner.

## What worked well

- `caudle show --all` gave the whole program at once, ready to edit and `put` back. Amending meant copying the affected definitions into one file and editing them.
- The interface-change check meant I could not forget a caller or a struct literal. The `put` lists exactly which dependents were rechecked.
- Struct and list reference semantics (`side[at].qty = qty` changes the book) made the AMEND change a few lines.
- `get(m, k, 0)` made the position tracking and the "never traded prints 0 0" case free.
