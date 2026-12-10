# Feedback: wordstats

Result: the program (3 definitions: `struct Entry`, `fn by_count_then_word`, `fn main`) was accepted on the first `put` and matched the TASK.md example, and also matched a Python reference implementation byte for byte on a random 1,000-line / 6,000-word input. I also checked empty input, blank-only lines, CRLF, a final line with no line break, NUL and bytes >= 128.

## Spec problems

- `input()` and line counting: the spec says a final line break does not add an empty line. It does not say directly what `"\n"` alone gives (one empty line or none). By experiment, `"\n\n"` gives 2 lines, so `"\n"` gives 1, which matches the usual line-counting rule. One example would settle it.
- The table row for `sort_by` sits after a blank line, so it shows as a separate one-row table with no header. In some renderers it looks like stray text.
- `sort_by` takes "the name of a function", but the spec does not say whether that function has to be a stored definition or whether a built-in such as `<` can be used. I only needed a user function, so this did not block me.
- `print` of a text: the spec does not say how a text with embedded `\0` or high bytes is printed. They are printed raw, which is what I expected.

## Missing features

- None were needed here. `words()` does exactly what the task calls a word, `get(m, k, 0)` covers counting, and `sort_by` with a comparator covers ordering by count then word.
- A tuple or pair type would have saved the 1-line `struct Entry` plus the 3-line comparator. That is minor.

## Tool problems

- None hit. `put` printed a clear per-definition `ok ... (added)` summary.
- `time ./caudle run` reported 0.007s total even with 6,000 words. That seems to be the wall time of a wrapper, or the run is very fast. Either way, I had no performance concern.

## Mistakes

- None: no write was rejected and no output was wrong. Two things helped. The task almost exactly matches the spec's own examples (`words`, the count/word comparator). And I checked my output against a reference implementation.

## What worked well

- `words(t)` exactly matches the task's definition of a word, including the `Don't` case and the treatment of high bytes.
- The spec anticipates the common patterns: counting with `get(m, k, 0) + 1`, and a two-key sort with `sort_by` or `order`. Because of that, the program could be written straight from the spec without any experiments.
- The spec is short and complete enough to read in one pass. An `if` expression, `min`, and maps that keep insertion order all behaved as documented.
