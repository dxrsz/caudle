# Feedback: building wordstats in Caudle

The program (3 definitions: `is_letter`, `scan_line`, `main`) was accepted by the first `put` and gave the right output on the first `run`. I then checked it against a Python reference implementation on 9 inputs: the TASK example, empty input, blank lines only, no final newline, CRLF, non-ASCII bytes with digits and underscores, ties at the top-10 cutoff, 300 random lines with punctuation, and 1000 lines × 6 words. All 9 matched byte for byte. The 1000-line run took about 0.03 s.

## Spec problems

- **Error reporting is not described.** "every error found is printed" suggests every error in a definition is reported. In practice a function with two errors (a redeclared `let` followed by a missing `return`) reported only the first one. It looks like one error per definition, but the spec does not say so.
- **`for i in a..b` when a > b** is not covered. I assume it runs zero times, but the spec should say.
- **`order` on `list[int]` stability.** The spec does say `order` is stable. It does not say whether `sort` is stable (that doesn't matter for ints and texts, but it should still be stated).
- **`input()` and a lone `\r`.** The spec says "a `\r` before a line break is removed." It does not say what happens to a final line that ends in `\r` with no `\n`, or to a `\r` with no `\n` after it in the middle of the text (is it a line break or not?). This didn't matter here because `\r` separates words anyway, but it could change `LINES`-style counts.
- **Map with int keys.** The `map[K, V]` row says K may be `int`, but none of the examples use one. `lens[i - start] = ...` on a `map[int, int]` worked as I hoped.
- The sorting example in the spec is almost exactly what this task needs, which was very helpful (see below).

## Missing features

- **A sort that takes a key or comparison, or a sort over pairs.** For "count descending, then word ascending" I used the two-pass `order` idiom (about 5 lines). That's acceptable, but double indirection like `words[by_word[j]]` is easy to get wrong.
- **A "letter" or "is_alpha" test on characters.** I wrote `is_letter` myself (3 lines).
- **A way to split text on a set of characters, or regex-lite.** I wrote a byte-scanning loop instead: `scan_line`, about 18 lines. Its sentinel trick (looping to `size + 1` so the last word gets flushed) is fiddly.
- **`+=` on a missing map key / `inc(m, k)`.** The spec says why it isn't there, and `get(m, k, 0) + 1` is fine. Not a real problem.
- **A `take`-style limit, or `for ... in` with an index.** To stop after 10 items I kept a manual counter plus `break` (3 lines).

## Tool problems

- None that blocked me. The error messages I triggered on purpose in a scratch database were clear and actionable:
  - `` `y` is already defined here; choose another name ``
  - ``an empty map needs a type here: write `let m: map[text, int] = {}` `` (excellent: it gives the fix)
  - `` `+` cannot be applied to text and int `` (it could suggest `str(...)`)
  - `` `f` must end with `return` on every path (it returns int) ``. This was only shown once the earlier error in the same function was removed (see Spec problems).
- The runtime fault output is good: `fault: list index 5 is out of range (length 1)` followed by `at main, line 3 of `caudle show main``.
- Mildly surprising: `show` reformats the code. It expands `n += 1` to `n = n + 1`, adds types to every `let`/`var`, and splits one-line `if` blocks. That's fine, but the text you get back is not the text you wrote.
- `put` output (`ok  fn ... (added)`, `checked 3 of 3 definitions`) is clear.

## Mistakes

- No rejected writes and no wrong results in the real database. The only errors came from probes I wrote deliberately to see the error messages.

## What worked well

- The SPEC is short and complete enough to write a correct program on the first try. The worked `order` example for "count desc, word asc" was exactly what this task needed.
- Maps that keep insertion order, `get` with a default, `keys`, `sort` and `order` together cover typical text-statistics work.
- `input()` handles the awkward cases (final newline, CRLF, empty input) the way a line-counting task expects, so `LINES` was simply `len(input())`.
- Fast: `put` and `run` are effectively instant.
- "Nothing is changed" on a failed `put` makes experimenting safe.
