# FEEDBACK

Program: arbitrary-precision ADD/SUB/MUL/CMP/FACT/POW/DIGITS, written in pure Caudle (no Rust crates), 14 definitions,
base-10000 little-endian limbs in `list[int]`. The first `put` was accepted, the example matched on the first run, and
5 random 400-line tests checked against Python bignums (including leading zeros, extra spaces, blank lines, wrong field
counts, 301-digit fields, tabs, `+`/`-` signs, n with up to 300 leading zeros, POW with 21-digit `a`, CRLF input, a missing final newline)
all matched. Worst case (100 x FACT 400 + POW 20-digit^200 + MUL 300x300 digits) runs in about 1.9 s.

## Spec problems
- No statement on how a list literal's element type is inferred in `var result = [1]`, or whether `mul(r, [i])` is accepted
  as an argument. Both worked, but I had to guess.
- `for k in 0..4 - len(s)`: the spec's note that "the whole of a and b are the bounds" covers this, which was helpful. It might also say
  what happens when the right bound is negative (it says `a >= b` runs zero times, which covers it, but only indirectly).
- The spec does not say whether `print` buffers output, or whether output already printed survives a fault. I collected the
  output lines in a list and printed them at the end, so a mid-run fault would lose all output. Knowing that printing
  is cheap and flushed would let me print as I go.
- `is_digits("")` is said to need "one or more" digits, which is good. `fields(t, " ")` vs `fields(t)` (tabs) is clearly documented, and that mattered here.

## Missing features
- Text padding / repeating a text (`"0" * n` or `pad_left(s, w, c)`): wrote a 3-line loop that builds the zero padding in `to_dec`.
- No arbitrary-precision integer type in the library. I wrote about 120 lines for it (norm, from_dec, to_dec, cmp, add, sub, mul,
  power). A Rust crate (num-bigint) could have done it, but I stayed in Caudle to exercise the language.
- No `if` expression / ternary: comparison-to-text mapping (LT/EQ/GT) and `cmp` took more early-return blocks than needed (~15 lines).
- `parse_int` faults rather than reporting failure, so to check "n <= 400" on a field of up to 300 digits I strip leading zeros
  and check length by hand before parsing (~8 lines). A `try_parse_int` returning a sentinel, or a `parse_int` that reports overflow, would help.

## Tool problems
- None hit. Every `put` succeeded and the `ok ... (added)` lines with signatures are a nice confirmation.
- Minor surprise: `caudle run` gave no timing or exit hints, but exit code 0 / 2 is documented.

## Mistakes
- None rejected, and no wrong results. The only design risk I spotted myself was printing at the end (see above), which is not a correctness issue for valid runs.

## What worked well
- The spec is compact and complete enough to write a ~250-line program with no rejected writes.
- `fields(line, " ")` matched the task's "spaces only" rule exactly, and `input()`'s CRLF handling saved work.
- `is_digits`, `repeat`, `join` and character literals (`'0'`) made digit handling simple.
- Integer semantics (64-bit, truncating `/`, `%`) were exactly as documented, so the limb arithmetic was correct on the first try.
- Speed is fine for this workload.
