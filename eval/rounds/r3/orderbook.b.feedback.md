# Feedback: order book in Caudle

The program went in on the first `put` with no errors. It matched the TASK example and a Python reference
model I wrote, on 7 random 3000-line inputs. Those inputs covered rejects, extra spaces, CANCEL, BOOK and TOP,
and two of them used near-maximum prices and quantities so the notional total needed more than 64 bits.

## Spec problems

- `int` is 64-bit and wraps on overflow, and the spec offers no wider integer. The TASK's notional total
  can reach about 6e21, so I had to notice this myself. A sentence on the usual way to handle it, or a
  `checked_mul`/overflow-fault option, would help.
- The spec doesn't say whether `remove_at` / `insert` are O(n). I assumed they are and it was fine at
  this size, but the spec gives costs for `+` on text, so it could give them here too.
- `fields(t, " ")` vs `fields(t)`: the spec is clear. It could also say what `fields` does with `\r`
  (input() strips only a `\r` right before a line end).
- The spec doesn't say whether `print` buffers output or how fast it is. I built a `list[text]` and printed
  it at the end, just in case.
- The spec doesn't say whether `let r = other[0]` makes a reference to the struct (so `r.qty -= q` changes the
  list item). It follows from "structs are references", but an example would help, since `let` sounds like
  "cannot be changed". I relied on it and it worked.

## Missing features

- Big or 128-bit integers. Workaround: split the notional total into two base-10^18 parts, with carry and
  zero-padded printing (~15 lines).
- A sorted map or priority queue. Workaround: keep each side as a list in priority order and insert with a
  linear scan (~15 lines). Fine at 3000 lines.
- A text pad function (`lpad`). Workaround: a while-loop that prepends "0" (3 lines).
- No `? :` meant a few 4-line if/else blocks, for example for the TOP "-" placeholders.

## Tool problems

- None that hurt. `put` output (`ok ... (added)`, `checked 10 of 10`) was clear. I hit no errors, so I
  can't judge how good the error messages are.
- The 1.2 MB binary started instantly. A run on 3000 lines took ~10 ms.

## Mistakes

- None: no rejected writes and no wrong outputs. The only real risk was the notional overflow (my logic,
  caught while planning), and the big-number random tests confirmed the fix.

## What worked well

- The spec is short and complete enough to write a whole program from it on the first try.
- `fields(line, " ")`, `is_digits` and `parse_int` match TASK-style input validation closely.
- Struct and list reference semantics made in-place updates (`r.qty -= q`, passing `out` and `st` around)
  simple.
- Keeping the whole program in one scratch file and re-`put`ting it is a comfortable workflow.
