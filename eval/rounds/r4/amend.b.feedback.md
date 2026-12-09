# Feedback

## Spec problems
- `ls` output shows `sort_ints` as "takes the place of the built-in `sort_ints`", but SPEC.md's built-in list names `sort` (with `@sort_ints` only as a stored name). It is unclear whether user definitions can shadow stored `@` names as well as the short forms; the spec only talks about short names.
- The spec says `show` prints every `let`/`var` with its type, which matched; but it does not say whether `put` preserves comment documentation when I resubmit a definition with a changed doc comment (I changed `best_match`'s comment and it seemed accepted; I did not verify the stored doc).
- Not stated: whether a struct field of type `map[...]` can be initialised with `{}` in a struct literal. It works (context typing from the field), and the "empty [] or {} takes its type from... a struct field" line implies it, but an example would help.

## Missing features
- None really blocking. A `set` type would have been nice for distinct-owner counting; I used `map[text, bool]` + `len` (0 extra lines beyond the declaration).
- An `else`-less `if` expression or `get` with a list index default would have saved nothing much here.

## Tool problems
- None hit: the first `put` succeeded. The `put` report ("replaced, interface changed", "rechecked 4 dependent(s)") was very clear and told me exactly what was rechecked.
- Mildly surprising: the existing program shadows built-ins (`fields`, `find`, `remove_at`, `sort_ints`); `ls` flagging this inline was helpful, otherwise I might have assumed `fields` also split on tabs.

## Mistakes
- None. No rejected writes, no wrong results. Changing two structs plus two signatures in one `put` (with all literal/call sites resubmitted together) worked first time, as the spec's put rules described.

## What worked well
- The "submit the fixed users in the same put" rule was easy to follow: I put Book, Order, best_match, place, handle, main, print_levels and the new amend together.
- `show --all` gave an editable full program; copying it and editing was as easy as a source file.
- `if ... { } else { }` expressions, `get(m, k, default)` and map-in-struct field updates (`book.bought[o] = ...`) all behaved as documented.
