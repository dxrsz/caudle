# Feedback: limit order book in Caudle

Result: the program was accepted on the first `put` (10 definitions, ~190 lines) and
gave the right output for the TASK.md example on the first run. I checked it against
a separate Python reference on 41 random inputs (up to ~1600 lines, with rejects,
cancels, blank lines and reused ids), and against hand-written edge cases: `+5`,
`0005`, 10-digit numbers, a tab before the command, extra or missing fields on every
command, empty input, and a notional above 2^63. All outputs matched.

## Spec problems
- `int` is only described as "64-bit; + - * wrap around". The task's notional can be
  more than 2^63 (3000 trades at 999999999 x 999999999), and the spec has no big-int
  type, so that sum needs care. The spec could point out that wrapping happens without
  any warning. It also does not say what `str()` of a wrapped value looks like, though
  that is easy to guess.
- The spec does not say whether `let r = xs[0]`, where the item is a struct, gives a
  reference or a copy. It says lists and structs are references, and the
  `var side = book.bids` example comes close, but an indexed struct item is not covered.
  I assumed a reference (`r.qty -= q` changes the list item), and that turned out to be
  right.
- The spec does not say whether `continue` and `break` work inside `for x in xs`. They
  do.
- The spec does not say whether `remove_at` returns the item with its type, so that
  `let o = remove_at(side, i); o.qty` works. It does.
- `fields(t)` splits on tabs as well as spaces. The spec says so clearly, which helped
  me pick `fields(line, " ")`. This is a good point and a likely trap.

## Missing features
- Big or 128-bit integers, for a sum over 2^63. My workaround keeps two base-1e9
  limbs (`hi`/`lo`) and pads with zeros when printing: about 20 lines.
- A sort with a custom comparison, or a priority queue. I kept each side of the book
  in priority order and inserted with a linear scan instead: about 15 lines. That is
  fine at 3000 lines.
- Text formatting, such as zero padding or `format`. I padded in a `while` loop:
  3 lines.
- A ternary or `if` used as a value. Choosing between `"-"` and `str(price)` took
  `var` plus `if` blocks: about 6 lines for `TOP`.

## Tool problems
- None that mattered. `put` printed a clear per-definition `ok ... (added)` list and
  "checked 10 of 10 definitions". `run` behaved exactly like a normal stdin/stdout
  program.
- I never hit a checker error, so I cannot judge how helpful the error messages are.

## Mistakes
- None in the Caudle program: no rejected writes and no wrong results.
- In my own hand check of the notional total, I first left out one trade and thought
  the program was off by 5. The program was right. That was my arithmetic, not the
  language or the tool.

## What worked well
- The spec is short and complete enough to write a non-trivial program without
  experimenting first. Built-ins like `is_digits`, `fields(t, seps)` and `insert` /
  `remove_at` matched what the task needed.
- Because structs are shared references, it was natural to pass the book sides and a
  `Stats` struct into helper functions and change them there.
- `input()` has clearly specified handling of `\r` and the final line break.
- Speed was not a concern: a 1600-line input runs in about 20 ms.
