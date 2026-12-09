# Feedback: wordstats

Result: the program (3 definitions: `struct Entry`, `fn by_count_then_word`, `fn main`, ~45 lines)
was accepted by the first `put`. It produced the right output for the TASK.md example, empty input,
input with only blank lines and digits, CRLF input with non-ASCII bytes, and a random
1,000-line / 6,000-word input that I checked against a Python reference.

## Spec problems
- None that affected this task. SPEC.md covered everything I needed, and several details were spelled
  out exactly where I would otherwise have had to test: what `input()` does with a final newline and `\r`,
  what `words()` does with "Don't", and that `sort_by` is stable.
- Small gap: the line-counting rules sit under `input()`. A task that says "count lines" depends on
  them, but nothing in the text links the two.
- The table in "Lists" breaks after `order(xs)` (there is an empty line, so `sort_by` and `heap_*`
  start a second table that has no header). Most Markdown renderers will show those two rows
  as plain text or drop them.
- It does not say whether `min`/`max` work on texts. I did not need them to.

## Missing features
- None needed. `words`, `lower`, `get(m,k,0)`, `sort_by` and `keys` made this direct. Without
  `words()` I would have written a byte scanner of about 15 lines.
- Nice to have: a `sort` for map keys, or a `sorted_keys(m)`. I wrote 2 lines instead
  (`let ls = keys(lens)`, `sort(ls)`).

## Tool problems
- None hit. `put` output (`ok ... (added)`, `checked 3 of 3 definitions`) was clear.
- I had to run `run` twice to see if it compiles and caches; it was instant either way, so this did not matter.

## Mistakes
- None. No writes were rejected and I got no wrong results. In the longest-word comparison I wrote
  `a || b && c` and relied on the precedence the spec gives (`&&` binds tighter). It worked.

## What worked well
- The worked `sort_by` example in the spec matched the task almost exactly.
- Built-ins have precise edge-case definitions (empty input, `\r` handling, ASCII-only letters).
- Typed empty literals (`let m: map[text,int] = {}`) and `get` with a default made counting easy.
- `put` checks the whole write and then reports it in one step, which made a single round trip enough.
