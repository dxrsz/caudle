# FEEDBACK

Program: Dijkstra with a hand-written binary heap (struct of two parallel lists), ~140 lines. It passed the TASK example on the first `put` and matched a Python reference implementation on the example, a hand-written edge-case file (CRLF, `+0`, `-0`, 5-digit numbers, tabs, three fields, blank/space-only lines, out-of-grid), and a random 50x50 grid with 2000 queries. The 50x50 run took about 10 ms.

## Spec problems
- `fields(t, seps)`: it says "runs of any of the bytes", but it does not say whether a text made only of separators gives `[]`. I assumed it does, but I checked for blank lines separately so I didn't rely on that.
- `for i in a..b` precedence: the spec says "the whole of `a` and `b` are the bounds" with `0..n + 1`. It does not show whether `rows + 1..len(lines)` (an expression on the left) parses as intended. It did.
- `repeat(false, n)` and `repeat(-1, n)`: the spec doesn't say that the element type is inferred from `v` (it is). This is minor.
- There is no statement about the cost of `pop`/indexing, or about how deep a `while true` with `break` may go. I didn't need either.
- It isn't clear whether `is_digits` accepts only ASCII digits. It says the bytes `0`-`9`, which is fine.

## Missing features
- A priority queue or heap built-in: I wrote heap_push, heap_pop and heap_swap plus a struct (~45 lines).
- Tuples or multiple return values: `parse_query` packs (r, c) into `r*10000+c` and uses -1 and -2 sentinels instead of returning a struct. This is a hack, though only about 3 lines. A struct would have been ~5 more lines.
- A "swap" built-in for list elements: 6 lines.
- An `all`/`any` over the bytes of a text, or a `trim(t, " ")` that trims only spaces: I wrote a 4-line loop to detect a line made only of spaces (plain `trim` would also strip tabs, which the task treats as BAD).

## Tool problems
- None that I hit. The `put` output (`ok ... (added)`, `checked 7 of 7`) is clear.
- A Heap literal with `keys: []` inferred the type from the struct field, as documented. Nice.

## Mistakes
- None rejected and no wrong results. Some of that is the task's size. Writing a reference in Python and diffing helped me be confident.

## What worked well
- The spec is short and precise about the things that matter for exact-output tasks: `input()` and `\r`/final newline handling, `fields` vs `split`, `is_digits` vs `is_int`, and `parse_int` with leading zeros.
- The syntax is familiar (Rust/Go-like), so I wrote correct code on the first try.
- Typed empty literals taking their type from context (struct fields, typed `let`) removed boilerplate.
- `put` is idempotent and all-or-nothing, which made the edit loop with a single scratch file painless.
