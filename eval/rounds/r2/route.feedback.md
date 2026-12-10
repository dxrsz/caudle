# Feedback on Caudle (route task)

The program went in with one `put` and gave the right output on the TASK.md example the first time. I then checked it against a Python Dijkstra I wrote myself. The two matched on the example, a hand-written edge-case file and six random grids up to 50x50, each with about 300 messy queries (leading zeros, 5-digit numbers, extra spaces, rows and columns outside the grid). On a 50x50 grid with 3000 queries it runs in about 10 ms.

## Spec problems

- **Ambiguities in TASK.md that SPEC.md cannot help with.** A tab in a query line is the main one. TASK.md says the fields are separated by "one or more spaces". The obvious tool, `fields()`, also splits on tabs, so `0\t0` would quietly be accepted. I wrote my own space-only splitter and treat a tab as `BAD`, and a line of only tabs as `BAD` too, since it is not "empty or only spaces". This is a judgement call, and it would be easy to get wrong with `fields`.
- **`for i in a..b` precedence.** The spec says "the whole of `a` and `b` are the bounds", with an example for `b` only. I wrote `for li in rows + 1..len(lines)`, assumed `a` works the same way, and it does. One example with an expression on the left would make that certain.
- **`show` and char literals.** It isn't stated whether `show` keeps char literals or turns them into numbers. It keeps them (`' '`), which is good. The spec could say so.
- **`repeat(false, n)` with a typed `let`.** It works, but the spec only shows `repeat` with ints.
- **`input()` and a lone `\r`.** The spec says a `\r` before a line break is removed. It does not say what happens to a lone `\r` at the end of the file with no line break after it. I did not need it, but it matters for "line is empty" checks.

## Missing features

- **A priority queue or heap.** I wrote `heap_push` and `heap_pop` on a `list[int]`, about 35 lines. There are no tuples, so I packed `dist * 4096 + cell` into a single int.
- **Splitting on one exact character class (spaces only).** I wrote `space_fields`, about 15 lines. Something like `split_runs(t, " ")` would cover it.
- **A strict "only digits" check.** `is_int` accepts `+` and `-` and has no length limit, so I wrote `parse_small`, about 12 lines, to check for 1 to 4 digits. A function such as `is_digits(t)` would make that two lines.
- **A boolean "all characters are X" helper.** `only_spaces` is about 6 lines. `trim` also strips tabs, so it does not work for this.

None of these were painful. They are small, and the language makes them easy to write.

## Tool problems

- The error messages I hit, while experimenting in a scratch database, were good:
  - `` line 3: an empty list needs a type here: write `let xs: list[int] = []` `` (it shows the fix)
  - `` `g` must end with `return` on every path (it returns int) ``
  - `` `+` cannot be applied to int and text ``
- One message was slightly confusing: `` line 2: `x` is already defined here; choose another name ``. The earlier binding was the function parameter, but "here" reads as though it points at the earlier definition. It should say where the first `x` was declared, for example "(parameter of `f`)".
- `put` lists every definition as `ok ... (added)`. That is clear. `rm` of an unused struct worked straight away.
- No surprises with `run`. It was fast, and the faults show the source location.

## Mistakes

- **None rejected and no wrong results.** The first `put` was accepted, and every comparison with the reference matched.
- **One leftover definition.** I declared an unused `struct Query` while planning and removed it with `caudle rm`. That was my own untidiness, not a problem with the tool.

## What worked well

- Everything in one spec of about 240 lines. It was enough to write the whole program without guessing.
- Char literals as ints (`ord(t, i) == ' '`) make byte parsing simple.
- The errors are precise and suggest fixes, and when a `put` fails, nothing is changed. That makes experimenting safe.
- `show` prints back readable source that you can edit and `put` again.
- Performance is fine for this size of input.
