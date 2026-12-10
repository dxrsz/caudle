# Feedback: Caudle, "cheapest routes on a grid"

Result: the whole program (11 definitions, ~150 lines) was accepted on the first
`put` and matched the TASK.md example on the first run. I also diffed it against
a Python reference on a random 50x50 grid with 2000 queries (identical output,
~10 ms run time) and hand-checked edge cases (NO PATH, S queried, leading zeros,
5-digit numbers, signs, tabs, 1 or 3 fields, blank and all-space lines, missing
final newline).

## Spec problems

- **`input()` line splitting is not specified.** I had to experiment to learn
  that a trailing `\n` does not create an extra empty last line, that a missing
  final newline is fine, and that empty interior lines are kept as `""`. It is
  also unstated whether `\r` is stripped (I assumed not). One sentence would fix this.
- **`--db` is not documented.** The command table shows `caudle put` and so on,
  and TASK told me to use `--db work.db`, but SPEC never mentions the flag, the
  default database location, or that the "database" is a directory (I found out
  when `rm t.db` failed with "is a directory").
- **Range precedence is not stated.** `for i in g.rows + 1..len(ls)` worked as
  `(g.rows + 1)..len(ls)`, but the precedence list does not include `..`.
- **`ord`'s fault behavior is not stated** (`substr` says "Fault if out of
  range", `ord` does not say anything).
- **`parse_int` details are thin**: does it accept leading zeros, `+`, spaces,
  values past 64 bits? I avoided it for query parsing because of this and wrote
  my own validator plus converter.
- No statement about whether `while true { ... }` with only `break` exits
  satisfies the "must end in return" check (my `heap_pop` returns after the loop,
  so I did not need to find out).
- Whether `&&` / `||` can start a continued line (vs. only end one) is not said;
  I kept operators at line ends.

## Missing features

- **String split / trim.** Wanted `split(t, " ")` or `words(t)`. Wrote
  `split_spaces` (~15 lines).
- **Char literals / `is_digit`.** Had to write `ord(line, c) == 35` for `#`,
  83 for `S`, 69 for `E`, 48..57 for digits. Magic numbers are error-prone. The
  digit check plus manual conversion is ~15 lines (`is_num`, `to_int`).
- **A non-faulting `parse_int`** (e.g. returning a bool + value, or a
  `try_parse_int`). Every "validate untrusted input" task will need it.
- **Priority queue / heap** (or at least a sort). Wrote a binary min-heap on a
  `list[int]` with (dist * 4096 + index) packed keys, ~35 lines. Packing was a
  workaround for having no tuples / generic structs in a heap.
- **List construction with a size** (`repeat(-1, n)`): wrote `for` + `push`
  loops (2 lines each, minor).
- **Tuples or multiple return values**: would have avoided the packed-key trick.
- **String formatting / join**: `"DIST " + str(r) + " " + str(c) + " " + str(d)`
  is fine but verbose.

## Tool problems

- **Only the first error per definition is reported.** A deliberately broken
  function with three errors (reassigning a parameter, redeclaring a `let`,
  returning text from an int function) reported only
  `error in fn `f`: line 2: `x` cannot be reassigned; declare it with `var``.
  Reporting all would save round trips.
- **Runtime faults have no location.** `fault: substr range 2..9 is out of
  range (length 3)` and `fault: list index 3 is out of range (length 0)` do not
  name the function or line. In a larger program that would be hard to find.
- Interface-change refusal message is long but genuinely useful:
  `error in fn `main` (stored; it uses an interface this write changes, so
  resubmit it in the same write; line numbers are those of `caudle show`): line 2:
  argument 1 of `k` must be text, found int`. Good.
- `checked 2 of 3 definitions` after a put was slightly puzzling at first (it
  means only affected definitions were re-checked); not explained in SPEC.
- `caudle show` rewrites code into the expanded form (`var v: int = 0`,
  `text_len(t)`), and drops comments inside bodies. Expected from SPEC, but it
  means I keep my own scratch file (prog.cdl) as the readable source.

## Mistakes

- No rejected writes and no wrong results on the real program.
- One test-input mistake of my own: I wrote a 1-row grid test with `E` on a
  second line, so `E` became a query (BAD) and the start/end defaulted to the
  same cell. Cause: my logic in writing the test, not the language. (The
  program trusts the input to have exactly one S and one E, as TASK guarantees.)
- Deliberate error experiments (for this feedback) all produced clear messages.

## What worked well

- Error messages at check time are specific and actionable, often with the fix
  spelled out (`an empty list needs a type here: write `let xs: list[int] = []``,
  `declare it with `var``).
- All-or-nothing `put` with per-definition `ok ... (added/replaced, interface
  unchanged)` lines is reassuring.
- The language is small enough that SPEC.md (130 lines) was sufficient to write
  ~150 lines correctly on the first try. Reference semantics for lists, `for`
  ranges, `break`, short-circuit `&&` were all as expected.
- `rm` refusing while in use (`` `k` is still used by: main``) is good.
- Performance is fine: Dijkstra on 2500 cells plus 2000 queries ran in ~10 ms.
