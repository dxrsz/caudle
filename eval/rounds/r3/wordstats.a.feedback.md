# FEEDBACK

## Spec problems

- Mostly complete for this task. The `input()` description (final newline, `\r` handling, empty input) was exactly what I needed to get `LINES` right.
- Not stated: how `input()` treats bytes that are not UTF-8. I tested `\xc3\xa9` and `\xff`. They come through as plain bytes, `is_alpha` is false for them, and nothing faults. The spec should say so, especially because `rust fn` faults on non-UTF-8 text.
- Not stated: whether `order` on `list[text]` compares in byte order. I assumed it matches `sort`, and that worked.
- `m[k] += 1` on a missing key: the spec says it "needs the key to exist", but it doesn't say whether that is a check-time error or a runtime fault. My quick probe was hidden by an unrelated error in the same file (see Tool problems), so I didn't settle it.

## Missing features

- No way to take the first N items of a sort order. I used a counter plus `break` (3 lines). `slice(order(key), 0, min(10, n))` would also work. Minor.
- No "sort by length, then alphabetically" helper. For LONGEST I wrote a linear scan with a two-part comparison (3 lines). That was fine.
- No `count[k] += 1` that adds the key if missing. I used `get(m, k, 0) + 1` as the spec suggests (no extra lines).
- A regex or "split on non-letters" helper would have saved the 15-line byte scanner `add_words`. `fields(t, seps)` cannot do it, because the set of separators is "every byte except letters".

## Tool problems

- Nothing blocking. `put` output (`ok fn main() (added)`, `checked 2 of 2 definitions`) was clear.
- My scratch put had two problems: `m["a"] += 1` on a missing key, and an unknown variable `xs`. Only one error came back: "error in fn `main`: line 4: unknown variable `xs`". So I couldn't tell whether `+=` on a map key is a check-time error at all. The spec says every error found is printed, so the check apparently stops at the first error in each function.

## Mistakes

- None. The first `put` was accepted, and the output matched the TASK example and a Python reference implementation on 8 random inputs. Those inputs mixed case, apostrophes, digits, tabs, UTF-8 bytes, and inputs with and without a final newline. I also tested empty input, blank lines only, a `\r\n` ending, a stray `\r` inside a line, and 6000 copies of one word.

## What worked well

- The spec's worked example of a two-key sort (stable `order` on the minor key, then on the major key) was almost exactly the TOP ordering this task needed.
- Maps keep insertion order and `keys()` returns a list, so counting and then sorting is simple.
- Building the output in a `list[text]` and calling `join` once, as the spec recommends, kept the code short.
- It runs fast: 6000 words in about 30 ms.
