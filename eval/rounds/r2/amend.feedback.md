# Feedback on Caudle (amend task)

## Spec problems

- `put` output says "rechecked N dependent(s)" and "checked X of Y definitions", but SPEC.md does not describe `put`'s success output or exit codes. I found by experiment that a refused write exits 1 and prints `nothing was changed`.
- SPEC.md says a definition may take the place of a built-in with the same name. This program defines `fields`, `find`, `remove_at` and `sort_ints`, which hide built-ins. The user-defined `fields` splits on spaces only, while the built-in also splits on tabs. Nothing in `ls` or `show` marks a definition as hiding a built-in, so it is easy to miss that `fields(...)` here is not the documented one. A note such as "(shadows built-in)" in `ls` would help.
- SPEC.md does not say whether `side[at].qty = qty` works when `side` is a `var` holding a list taken from a struct field, that is, whether the write reaches `book.asks`. "Lists are references" implies it does, and the existing `cancel` relies on it, so I relied on it too and it worked. One explicit sentence would remove the doubt.
- SPEC.md does not say whether a map literal `{}` can be used in a struct literal field. It can (`bought: {}`), which follows from the rule that "an empty `{}` takes its type from a struct field".

## Missing features

- There is no set type. I used `list[text]` with a linear `contains` for the distinct-owner sets: the per-level owners in `print_levels` and `Book.owners`. A `map[text, bool]` would also have worked. The workaround is about 6 lines, plus `contains` already existed.
- There is no sum or option type, so AMEND's three outcomes (reject, NOTFOUND, AMENDED) became a `bool` return plus a side-effect print inside `amend`. That was about 0 extra lines, but it makes the control flow a little implicit.
- There is no tuple or named-argument call, so `place` grew to 6 positional parameters (the limit is 8). That was fine here, but it is getting close.

## Tool problems

- The error messages on an interface change were good. Example: `error in fn `place` (stored; it uses an interface this write changes, so resubmit it in the same write; line numbers are those of `caudle show`): line 33: field `owner` of `Order` is missing`. It names the stored user, says why it was rechecked, and says which line numbering is used. The only gap is that I had to run `caudle show place` to see line 33; quoting the source line, as fault messages do, would save a round trip.
- When I changed only the struct, `put` reported just the first broken user it found (`place`). I did not check whether it lists every broken user at once. If it does not, a struct change with many literal sites would take several tries.
- `put` printed "(replaced, interface unchanged)" for `main` and `handle`, which was useful confirmation.
- `users Order` listed `Book`, `amend`, `cancel`, `find`, `place`, `print_levels`, `print_top`, `remove_at` and `best_match`. The output does not say whether that list is direct users only or includes indirect ones. Only `place` builds an `Order` literal, so most of those did not need resubmitting. A marker for "builds a literal" versus "uses a field" versus "only passes it along" would help in planning which definitions to resubmit after a struct change.
- `show --all` printed the structs with the doc comment for `Order` but not for `Book` (it had none). That was fine. Changing a struct still meant copying the whole struct and every function that has a literal of it, which is the expected cost here.

## Mistakes

- None were rejected. My single `put` of 8 definitions (2 structs, 4 replaced functions, 1 new function, plus `main`) was accepted on the first try, and the example output matched exactly.
- Before writing, I checked the TASK edge cases by hand: the order of AMEND checks (field count, then qty format, then NOTFOUND, then the not-smaller check); `str(parse_int(q))` to strip leading zeros; a self-trade skip that does not apply when the owner is `-`; and an explicit `-` owner not counting in `owners=`. I then tested them with extra inputs. They behaved as I intended.
- Afterwards I deliberately submitted broken writes to a scratch DB to see the error messages; those rejections were intentional.

## What worked well

- The all-or-nothing `put` with rechecking of stored users made the struct change safe. I could submit everything in one file and know nothing half-applied.
- `show --all` output is directly re-puttable, so editing meant copying definitions into a scratch file and modifying them.
- The language is small and predictable. Reference semantics for structs and lists made in-place mutation (`side[at].qty = qty`, `book.bought[owner] = ...`) straightforward.
- `get(m, k, default)` made the position counters one-liners.
