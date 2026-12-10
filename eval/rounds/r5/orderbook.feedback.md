# Feedback: order book in Caudle

The program (9 definitions, about 150 lines) was accepted on the first `put` and gave the
expected output on the TASK.md example on the first `run`. I checked it against a small
Python reference on 40 random 300-line inputs (reused ids, zero quantities, padded
spaces, malformed lines), a 3000-line stress input, and a notional total above 2^63. All
outputs were identical.

## Spec problems

- **`if` expressions**: SPEC says "each branch is one expression", but it does not say
  whether the branches may have reference types (I used
  `let side = if o.buy { book.bids } else { book.asks }`). It worked, and the result is
  an alias, not a copy. The aliasing rule for this case would be worth one sentence.
- **Mixing `big` and `int`**: "If one side is an `int` it is converted" sits under
  Numbers, but `big(r.price) * q` (big times int) is the case that matters most, and
  the spec has no example of it. I guessed right.
- **`fields(t, " ")` and tabs**: the spec is clear that only spaces split, but it does
  not mention that `fields(t)` with no separator also splits on tabs. A reader who wants
  "spaces only" has to notice that the one-argument form is the wrong one. That is a
  reasonable design, but a sentence pointing it out would help.
- **`is_digits` on an empty text**: the spec defines it as "one or more" bytes, so the
  empty case is covered. I still added my own `len(t) < 1` guard because I was not
  sure. No real problem.
- **`str(big)`**: the Numbers table says `str` works on bigs, but the Text table says
  `str(x)` is "Text form of an int or bool". These two tables disagree.

## Missing features

- **A sorted container or ordered map**: I kept each side as a `list[Order]` in priority
  order, using a linear scan plus `insert`, and cancelled orders by a linear search
  plus `remove_at`. That took about 15 lines and is fine at 3000 lines, but it would
  be O(n^2) on larger inputs. With `heap_push` restricted to ints, a real priority
  queue of structs would need an index-packing workaround.
- **Building text with `+`**: I build each output line with `+`, and I buffered all
  output in a `list[text]` before printing. The buffer was unnecessary because `print`
  is already buffered. A formatting helper such as `format("{} {}", ...)` would have
  saved some noise (no line-count saving, only readability).
- Nothing else was missing. Structs held by reference made the mutable book easy.

## Tool problems

- None encountered. `put` printed one clear line per definition plus a summary, and
  `run` was instant.
- One small surprise: `caudle help` lists `run --mix 0|1` with a cryptic description
  ("interprets every other function, for testing").

## Mistakes

- None. There were no rejected writes and no wrong results. The one thing I had to
  verify by arithmetic was the big notional total. A mismatch I saw at first was my own
  hand calculation leaving out four earlier trades, not a program bug.

## What worked well

- The spec is compact and precise where it counts. The rules for `input()` (final
  newline, `\r`), the `fields` semantics, `is_digits`, the int-wrap warning that points
  to `big`, and reference semantics for structs and lists in fields are exactly the
  facts this task needed.
- `put` echoes each definition's signature with added or replaced, which makes the
  database state obvious.
- `big` mixing with `int` and printing with `str` just worked.
- `if` as an expression, and `while` with `break`, were enough for every control-flow
  need.
