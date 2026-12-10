# Feedback: wordstats in Caudle

Result: 6 definitions (`WordCount`, `text_lt`, `split_words`, `sort_texts`,
`sort_by_count`, `main`). It matches the TASK.md example byte for byte, handles
empty input, input with no words, and missing trailing newlines, and matches a
Python reference on 9 randomized inputs, including a 1000-line, 6000-word one
(about 0.03 s).

## Spec problems

- **`input()` line splitting is not specified.** I had to find out by
  experiment: a trailing `\n` does not produce an extra empty line, a final line
  without `\n` still counts, empty stdin gives `[]`, `"\n"` gives `[""]`, and
  `\r\n` is stripped to `\n` (so `\r` never appears in a line). Most programs
  that read lines depend on these rules, so they belong in the spec. The `\r`
  stripping matters most because it silently changes byte content.
- **Text ordering is missing, and only the operator table shows it.** The table
  says `< <= > >=` work on ints only, which is easy to miss. A sentence like
  "there is no built-in text ordering" would have helped, or better, a
  `text_cmp` built-in.
- **Scope of `for` loop variables is not stated.** "No shadowing" left me unsure
  whether two sequential `for i in ...` loops, or a `var i` after a
  `for i` loop, are allowed. Both are allowed, so the loop variable's scope is
  the loop body. The spec should say so.
- **Range precedence is not stated.** It doesn't say how `0..best + 1` parses.
  It parses as `0..(best+1)`, which is the useful reading, but I had to rely on
  it working.
- **Fault behaviour of `ord` is not given.** `substr` says "Fault if out of
  range" but `ord` does not. Accepting `ord("a", 5)` happens at check time, as
  expected, but the runtime behaviour isn't documented. (I didn't need it.)
- **Assigning through an indexed struct element is not shown.** The spec doesn't
  show whether `xs[i].field = v` works. It does work.

## Missing features

- **Text comparison or ordering**: I wrote `text_lt`, a byte-wise compare
  (about 10 lines).
- **A map or dictionary** for counting words: I sorted all words, then grouped
  adjacent equal ones into a `list[WordCount]` (about 10 lines in `main`, plus
  the sort).
- **A sort built-in, or generic sort with a comparator**: I wrote two nearly
  identical merge sorts, one for `list[text]` and one for `list[WordCount]`
  ordered by count (about 25 lines each, roughly 50 lines in all, mostly
  duplicated because there are no generics and no function values).
- **`for x in xs` over a list**: `for x in xs` gives
  `syntax error, line 1: expected `..`, found `{``. I used index loops instead
  (no real cost).
- **Character helpers** (`is_alpha`, `to_lower`, or char literals such as
  `'A'`): I used magic numbers 65/90/97/122 with `ord`/`chr` (about 3 lines,
  harder to read).
- **A slice or list copy**: I copied halves into new lists with a push loop in
  each sort (2 lines each).
- **`min`/`max` built-ins**: I wrote them inline as conditions.

## Tool problems

- The error messages I saw were good. For example:
  `error in fn `bad`: line 1: `<` cannot be applied to text and text` and
  ``x` is already defined here; choose another name`, both followed by
  `nothing was changed`.
- The `for x in xs` syntax error (`expected `..`, found `{``) is accurate, but
  it could add "Caudle has no for-each over lists; use `for i in 0..len(xs)`".
- Pleasant surprise: `put` reports `(replaced, interface unchanged)` and
  `checked N of M definitions`, which made it clear what was rechecked.
- Mild surprise: `caudle show` prints the expanded form (`text_concat(text_concat(...))`),
  which is much harder to read than what I submitted, for example for nested
  string joins. I'd like an option to show the short form.
- No `--db` mention in the SPEC command table. TASK told me to use it, but the
  spec doesn't say what the default database is.

## Mistakes

- None. No write was rejected and I got no wrong results on the real program.
  The two rejections I hit were deliberate probes: text `<`, and redeclaring
  with `let`. The failed `for x in xs` probe was also deliberate, to check
  whether that feature exists.
- Risk I watched for (language, not logic): building words with
  `cur = cur + chr(c)` could be quadratic for very long words. At these input
  sizes it doesn't matter.

## What worked well

- The spec is short and was nearly sufficient. I wrote the whole program in one
  `put` and it checked first time.
- Atomic `put` with "nothing was changed" makes iterating safe.
- Merge-sort recursion, reference-semantics lists of structs, and
  `groups[g - 1].count = ...` all behaved as I expected.
- Short forms (`print`, `len`, `str`, `+` on text) keep the code compact.
- Runtime speed is fine: 6000 words sorted and counted in about 30 ms.
