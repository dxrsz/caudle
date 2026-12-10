# Caudle feedback (order book task)

The whole program (16 definitions, about 200 lines) was accepted by the first `put`
and matched the TASK.md example on the first run. I then checked it against a
Python reference implementation (`ref.py`, made with `gen.py`) on 300 random
200-line inputs, which include bad lines, odd spacing, duplicate ids and cancels,
plus three 3000-line inputs with near-maximum prices and quantities. All
outputs matched. Most of my time went into experiments and testing, not into
fighting the language.

## Spec problems

- **`--db` is not documented.** The command table shows `caudle ls`, `caudle put` and so on
  with no database argument. I only knew about `--db` from the task prompt. SPEC.md
  also does not say that a database is a directory, not a file (I found out when
  `rm t.db` failed), what happens when `--db` is left out, or whether a missing
  database is created by default. It is.
- **`input()` details are missing.** By experiment: a trailing newline does not add
  an empty last item, a last line without a newline is still returned, empty input
  gives `[]`, and a trailing `\r` is removed (`"b c\r"` comes back with length 3). All
  of this matters for exact-output tasks and belongs in the spec. The `\r` removal in
  particular is a surprise if you index bytes.
- **Empty-list typing is unclear.** The spec says "an empty list needs its type from the
  context" but never says what counts as context. `Book { bids: [], ... }` worked
  because the field type supplies it. I guessed that and it was right, but one sentence
  would settle it.
- **Unused results are not covered.** I wrote `let gone = pop(xs)` because I didn't
  know whether a bare `pop(xs)` statement is allowed. It is. The spec should say
  whether a call to a function that returns a value can be used as a statement.
- **Missing operators.** Text comparison is only `==`/`!=`: there is no `<` on texts,
  and the spec could say this plainly. It also doesn't say whether `%` with a
  negative right operand is allowed.
- **`str` on text is not covered.** `str(x)` covers int and bool only. Is `str("a")` an
  error? Presumably it is.
- **Overflow and wide ints.** The spec says int wraps, which is good. But for problems
  like a notional sum, 3000 trades × up to ~10^18 overflows int64. A note on how
  to handle wide sums (there is no wider type) would help.

## Missing features

| Wanted | What I wrote instead | Lines |
|---|---|---|
| `split(text, sep)` / split on whitespace | `split_spaces` with byte loops on `ord(t,i) == 32` | ~13 |
| `is_digit` / "try parse" that doesn't fault | manual digit loop before `parse_int` (`parse_num`) | ~12 |
| list `insert(xs, i, v)` / `remove(xs, i)` | `insert_at` / `remove_at` that shift by hand | ~18 |
| `min`/`max` | `var q = left; if r.qty < q { q = r.qty }` (twice) | ~4 |
| map / set of text (for "id already used" and cancel lookup) | linear scan over `list[text]` | ~6 |
| a 128-bit int or bigint for sums | two-limb base-10^18 accumulator plus zero-padded printing | ~14 |
| `join` / string formatting | chains of `+ " " + str(...)` | (just verbose) |
| sorting (with a comparator) | kept the books in sorted order on insert instead | 0 extra |

None of these blocked me, but split, insert/remove and a map are the ones every
text-processing program needs.

## Tool problems

- The error messages I tried were clear and actionable, for example:
  `` error in fn `g`: line 2: an empty list needs a type here: write `let xs: list[int] = []` ``,
  `` `y` is already defined here; choose another name ``,
  `` `+` cannot be applied to text and int ``. I have no complaints.
- **Run-time faults give no location.** `fault: list index 3 is out of range (length 0)`
  doesn't name the function or line. In a larger program this would slow debugging a
  lot.
- `put` output is pleasant (`ok  fn main() (replaced, interface unchanged)`,
  `checked N of N definitions`).
- `show` prints the expanded form (`text_concat(text_concat(...))`), which is much
  harder to read than what I submitted. A `--short` option to print the input form
  would help when reviewing stored code.
- No surprises with `run` itself. Performance was fine: a 3000-line worst case with
  O(n^2) list shifting and 1500 `BOOK` commands ran in under 1 second.

## Mistakes

- No rejected writes and no wrong results in the real program. Every random
  differential test passed.
- In my own scratch tests, I tried `rm t.db` and it failed because the database is a
  directory. Cause: the tool and the spec (undocumented).
- Interpretation choices I made that the hidden tests might judge differently
  (these come from TASK.md being ambiguous, not from Caudle): a line holding only a
  tab is **not** blank (TASK.md says "only spaces"), so it is rejected. A trailing
  `\r` is removed by `input()` before parsing. `007` is a valid price, printed as `7`.
  The notional sum is exact even past 2^63, using my two-limb accumulator.

## What worked well

- The language is small enough to learn from a 130-line spec in a couple of minutes.
  Everything behaved as documented.
- The checks at `put` time (definite return, no shadowing, typed empty lists) caught
  exactly the kinds of slips I'd expect to make, with messages that tell you the fix.
- The rule that a whole `put` succeeds or nothing changes made iterating safe.
- Reference semantics for structs and lists made mutable state (a `Book` struct
  passed everywhere) simple, even without globals.
- Short forms (`print`, `len`, `+`, `==`) keep the code you write concise, even
  though the stored form is verbose.
