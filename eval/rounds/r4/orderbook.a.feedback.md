# Feedback: limit order book in Caudle

Result: the program (13 definitions, ~190 lines) was accepted by the first `put` and
matched the TASK.md example on the first run. I cross-checked it against an independent
Python reference on hand-written edge cases and five random 3000-line inputs (trades,
cancels, BOOK/TOP, blank lines, bad fields, reused ids, leading zeros, notional above
2^63); all outputs were byte-identical. Runs take ~5 ms.

## Spec problems
- The `Lists` built-in table is split by a stray blank line before `sort_by`, so in a
  rendered view `sort_by`/`heap_push` become a headerless orphan table. Minor.
- Not stated whether an `if` *expression* may yield a list/struct reference (I wrote
  `let other = if is_buy { b.asks } else { b.bids }` and then mutated `other`). It works
  and is shared, as I hoped, but the spec only shows the form with texts.
- `remove_at` returns the item, which I relied on; good that it is documented. `insert`
  at `len(xs)` is documented too. I found nothing in SPEC.md that was wrong.
- Small gap: `fields(t, " ")` vs blank-line detection. TASK.md says a line of "only
  spaces" is ignored; `fields(line, " ")` gives an empty list exactly for that, and a
  line holding a tab becomes a one-field line (so I REJECT it). That is my reading of
  the task, not a spec problem, but an example in the spec of tabs vs `fields(t, " ")`
  would have made me less unsure.

## Missing features
- A wider integer (i128) or a checked/overflow-detecting multiply. Notional can reach
  3000 * (1e9-1)^2 ~ 3e21, beyond 64 bits. Workaround: keep the sum as two base-1e9
  limbs and print with `pad_left` (about 8 lines). The spec's warning about wrapping
  was what prompted me to do it; a big-int crate via Rust felt too heavy for this.
- No sorted map / ordered container. I kept each side as a `list[Order]` sorted by
  price then time, with linear insertion (`insert`) and linear cancel search
  (~20 lines). Fine at 3000 lines; would not scale.
- No early `return` from inside an `if` *expression*, and no `? :` - not a problem here.

## Tool problems
- None hit. `put` output listing each definition as `(added)` with its signature and
  "checked 13 of 13 definitions" was clear. I never saw an error message, so I cannot
  judge their quality.

## Mistakes
- None in Caudle. My only error was in a Python one-liner test generator (backslash inside
  an f-string), which was my own scripting, not Caudle.

## What worked well
- The spec is compact and precise about the things that matter for exact-output tasks:
  `input()` line handling (`\r`, last line without newline), `fields` with a custom
  separator set, `is_digits`, division semantics, reference semantics of lists/structs.
- Reference semantics made the book easy: `let r = other[0]; r.qty -= q` updates the
  resting order in place, exactly as the spec says.
- Struct-of-state passed to functions (`b: Book`) with `b.trades += 1` replaced
  globals cleanly.
- Whole-file `put` being idempotent meant I could keep one scratch file and resubmit it.
