# Feedback

## Spec problems
- `heap_push`/`heap_pop` are only described for `list[int]`; it does not say whether
  the list is a binary heap you may also index/len (I relied on `len(h)` working, it did).
  It also gives no hint about the packing base; fine, but an example with a
  `(cost, node)` decode (`/` and `%`) would help.
- `fields(t, " ")` vs `fields(t)`: clear, but nothing says what `is_digits("")` returns
  (I guarded with a length check anyway).
- `input()` strips `\r` only before a line break. A last line ending in `\r` without a
  final newline - is it stripped? Not stated (I did not depend on it).
- `if ... { a } else { b }` as an expression: not stated whether branches may have
  different-but-compatible types or whether `if` without `else` is allowed as an expression.
- `return` inside `fn main()` with no value: works, but the spec only mentions `return value`.

## Missing features
- No `else`-less early-continue sugar or direction arrays as constants; I wrote a
  4-way `if/else if` chain to pick neighbour offsets (~2 lines). Constant/global
  arrays like `let DR = [-1, 1, 0, 0]` at top level would be nice (could just make a local list, fine).
- No regex / `matches` for simple input validation; wrote `query_num` + `only_spaces`
  helpers (~12 lines). Acceptable.
- No `ternary`-free `min` on "unset = -1" distances; used -1 sentinels. A built-in
  infinity constant or `max_int` would be handy (0 lines, just style).

## Tool problems
- None hit. `put` output ("ok fn ... (added)", "checked 5 of 5 definitions") is clear.
- Small surprise: no explicit confirmation of which db was created; `--db work.db`
  silently creates a directory. Fine but worth noting.

## Mistakes
- None: the program was accepted on the first `put` and matched the example and a
  Python reference on the example, a hand-written edge-case file (tabs, `+0`, `-0`,
  5-digit numbers, `0000 0002`, extra fields, out-of-grid, space-only/tab-only lines,
  CRLF input) and a random 50x50 grid with 2000 queries.

## What worked well
- The spec is compact and precise; Go/Rust-like syntax was guessable.
- `is_digits`, `fields(t, " ")`, `repeat`, `heap_push/heap_pop` covered exactly what
  Dijkstra + strict query parsing needed.
- `if`-expressions and `join` for buffered output kept main short.
- Fast: a 50x50 grid with 2000 queries runs in milliseconds.
