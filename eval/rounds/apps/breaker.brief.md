# Brief: try to break it

You are not building one application. Your job is to find wrong behaviour in
Caudle by attacking it, with small programs and command sequences, in a
database at `./app.db` and as many scratch databases as you like.

Things worth attacking, in rough order:

1. **The ways of running disagree.** Interpreted, compiled (`warm`), compiled
   and interpreted mixed (`run --mix 0` and `run --mix 1` interpret every
   other function), and release (`build`). Write programs that stress
   evaluation order with side effects, integer edge cases, floats (formatting,
   rounding, special values), big integers (division and remainder signs,
   huge values, zero), text with unusual bytes, deeply nested data, maps with
   many inserts and removes, sorting stability, function values, enums,
   results and `?`, tuples, long functions, many parameters, deep recursion.
   Generate programs with a script if that helps. Any disagreement is a bug.
2. **The printer.** `show NAME | put` must change nothing; so must
   `show --stored`. `view` must not crash. Try every construct, odd spacing,
   comments in odd places, operators that need parentheses, literals at the
   edges of their ranges, names that are also built-in names.
3. **The database.** Writes that must be refused and change nothing; changing
   a signature or a struct that others use; `mv` of things used as values, in
   types, in `match`; `rm`; many writers at once; killing a writer at a random
   moment (`kill -9`) and checking the database afterwards (`check`); deleting
   `index`; after `warm`, do edits ever leave stale compiled code running?
4. **The checker.** Programs that should be rejected and are accepted, or the
   reverse; error messages that point at the wrong line; a crash or hang in
   the tool itself on bad input.
5. **Faults.** Does every run-time fault say where it happened, correctly, in
   each way of running that claims to?

No network. No Rust interop (others are covering it). Spend your effort where
you are finding things.
