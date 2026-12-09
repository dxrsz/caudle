# FEEDBACK

## Spec problems
- `heap_push`/`heap_pop` are in the list table but there is a stray blank line before the `sort_by` row, which splits the Markdown table in two (the `sort_by` and heap rows render as a headerless table or as plain text).
- `fields(t, seps)`: it says what happens for a text of only separators. It does not say what happens for an empty text. I assumed an empty list, and that turned out to be right.
- `is_digits` vs `parse_int` on very long digit runs: it's clear `parse_int` faults on overflow, which is why I limited length myself first. That was fine.
- `for i in a..b` with `a` an expression (`rows + 1..len(lines)`): the spec says the whole of `a` and `b` are bounds, but only shows `0..n + 1`. It worked for the left side as well. An example of that would help.
- `if` with `return` inside a `fn main()` that returns nothing (`return` with no value) is not shown anywhere. It worked.

## Missing features
- Nothing I needed was missing for this task. A built-in for a 2D grid or a tuple-like pair in the heap would be nice. I packed `cost * 10000 + cell` as the spec suggests (2 lines).
- A conditional-default helper like `get(list, i, default)` for lists would have removed about 3 lines of "use the line if it exists, else empty" code.

## Tool problems
- None hit. `put` output ("ok fn ... (added)", "checked 3 of 3") was clear. `run` was fast (a 50x50 grid with 2000 queries ran in about 5 ms).

## Mistakes
- None. The first `put` was accepted and the example output matched exactly. Edge-case tests (tabs, signs, 5-digit fields, 3 fields, out of range, whitespace-only lines) all gave the expected results. I checked the Dijkstra cost on a random 50x50 grid against a Python reference.

## What worked well
- `fields(line, " ")` together with `is_digits` made the strict query grammar easy: tabs stay inside a field, so they are rejected without extra code.
- `heap_push`/`heap_pop` on a `list[int]` plus the packing hint in the spec made Dijkstra short.
- The syntax is close enough to Rust/Go that I wrote the whole program without guessing. The "no shadowing" rule and the `let`/`var` distinction were stated clearly up front.
