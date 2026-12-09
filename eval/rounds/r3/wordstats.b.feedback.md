# Feedback: wordstats task

The program is two definitions (`add_words`, `main`), about 55 lines. The first `put` was accepted, it matched the TASK example on the first run, and it agreed byte for byte with a Python reference implementation on 1,000 lines / 6,000 random mixed-case words. Edge cases I checked: empty input, blank lines only, non-UTF-8 bytes, `\r\n` line ends, a stray `\r`, a last line with no line break, and more than 10 tied words.

## Spec problems
- `is_alpha(c)` says "(ASCII letters)", but it doesn't say what happens for bytes 128-255. I had to test it to confirm they aren't letters. One clause would settle it, for example "false for bytes >= 128".
- `input()` doesn't say whether non-UTF-8 bytes are allowed. Experiment showed they are (they pass through as `text`), and that fits "text is a sequence of bytes", but the spec should say so directly, especially since the Rust section says non-UTF-8 text faults when it crosses into Rust.
- `lower(t)` on non-ASCII bytes is covered ("other bytes kept"), which is good.
- The `order` example (sort by count descending, ties alphabetical) covered this task almost exactly. Nothing else was missing for this task.

## Missing features
- Sorting by a custom comparison or by a composite key: I used the two-pass `order` idiom from the spec (about 4 lines). It's fine once you see the example, but sorting by a (count desc, word asc) key directly would be more natural.
- A built-in that splits text into letter runs (like `fields` with a predicate, or a "split on non-letters" option): I wrote `add_words` by hand (about 15 lines). `fields(t, seps)` can't express "every non-letter", because you'd have to list 204 separator bytes.
- Taking the first n items of a loop: I used a counter with `break` (3 lines). `slice` on the `order` result would also have worked.

## Tool problems
- None that slowed me down. `put` reported clearly what it added, and `run` was fast (under 10 ms for the maximum-size input).
- A minor surprise: `show` adds types to `let`, as documented, but there's no way to tell `put` errors apart from success other than reading the output. I didn't check exit codes.

## Mistakes
- None. No writes were rejected and no results were wrong. The task is simple, and the spec's `order` example matched it closely.

## What worked well
- The spec is short and complete enough to write a correct program on the first try without reading it twice.
- `get(m, k, 0) + 1` for counting, maps that remember insertion order, and `keys` + `sort` for the lengths table were all as expected.
- The byte-oriented text model (`ord`, `substr`, `lower`) made exact ASCII-letter tokenization easy to get right.
