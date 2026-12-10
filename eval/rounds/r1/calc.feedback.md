# Feedback on Caudle (calculator task)

The program (20 definitions, about 230 lines) was accepted by `put` on the first
try and produced the TASK.md example output exactly. I then tested about 35 edge
cases (unary chains, truncating division and remainder with negative operands,
10-digit integers, `let`/`print` used as variable names, tabs, `$`, unbalanced
parentheses, failed `let` keeping the old value, blank lines, empty input, and a
3000-line input that ran in 0.2 s).

## Spec problems

- **What `input()` does to line endings is not stated.** I tested it: lines come
  back without the `\n`, a trailing `\r` is removed too (`x\r\ny` gives `[x]`,
  `[y]`), and a final line with no newline is still returned. A blank final
  line seems to come back only when it really is there. All of this should be
  in the spec, because exact-output tasks depend on it.
- **No statement of what happens to `parse_int` with leading zeros or large
  values.** I used it on 1 to 9 digits only (`"0001"` worked). It is not clear
  whether a value that does not fit in 64 bits faults or wraps.
- **Mutating a struct field that is a parameter** (`ts.pos = ts.pos + 1` where
  `ts` is a parameter) works, but the spec only says "parameters cannot be
  reassigned". One sentence saying that changing fields or list items through a
  parameter is allowed would remove the doubt.
- **`!` on a call result** (`if !lex(t, ts)`) and negative literals as arguments
  (`node(a, 2, 0, inner, -1, "")`) worked. The precedence table lists unary
  `- !` but does not say whether `-1` is a literal or negation. It does not
  matter in practice, but it is worth stating.
- **The order of a struct literal's fields is not stated.** "Every field, any
  order" is clear, but the spec does not say whether the field values are
  evaluated in the order written. That matters when they have side effects.
- **`else if` chains are shown** but the spec does not say whether `else` must
  be on the same line as `}`. I kept it on the same line and did not test the
  other way.

## Missing features

- **No map or dictionary type.** For variable storage I used two parallel
  lists (`names: list[text]`, `vals: list[int]`) and a linear `find_var`. That
  took about 12 lines, and lookup is O(n).
- **No sum types, enums or optional/result values.** Errors were the most
  awkward part:
  - The tokens and the expression tree are parallel lists with an int `kind`
    tag (structs `Toks` and `Ast`, plus `add_tok` and `node`, about 20 lines).
  - Parse failures are the sentinel `-1`.
  - Evaluation errors go through a mutable `Err { set, msg }` struct that is
    checked after every recursive call (about 10 lines of `if err.set { return 0 }`).
  - A `Result`-like type or exceptions would have removed most of this.
- **No recursive structs or tree nodes.** I did not test whether a struct can
  hold `list[Self]`. The parallel-list AST worked well enough.
- **No character literals.** I wrote byte codes (`43` for `+`, `61` for `=`,
  and so on), which is unreadable. `ord("+", 0)` would work but costs a call.
  Something like `'+'` would help.
- **No character-class helpers** (`is_digit`, `is_alpha`). They took 6 lines,
  which is trivial.
- **No `elif` or `match` on ints.** The operator dispatch is a run of `if`
  statements. It was fine.

## Tool problems

- None blocked me. The few error messages I triggered on purpose in a scratch
  database were clear and suggested the fix, for example:
  - `` `x` cannot be reassigned; declare it with `var` ``
  - `` an empty list needs a type here: write `let xs: list[int] = []` ``
  - `` `a` is already defined here; choose another name ``
- Minor: `` `f` must end with `return` on every path (it returns int) `` is
  reported at `line 1` (the signature) rather than at the end of the body.
- Minor: only the first error in a function seems to be reported. In a
  function with two errors, the second (`"a" + 1`) was not shown.
- Surprise: `--db NAME` creates a *directory*, not a file. My cleanup with
  `rm t.db` failed. It is harmless, but the spec calls it a "database", and
  people may assume it is one file.
- `show` prints the expanded form with inferred types (`let lines: list[text] = input()`,
  `list_len`). That was useful for checking what the tool inferred.

## Mistakes

- **No rejected writes.** The single `put` of all 20 definitions passed on the
  first try.
- **No wrong results on my tests.** My only false alarm was in my own test
  script: a 3000-line chain used `v0` without defining it. That was my test
  input, not the program.
- **Judgment calls the hidden tests could catch** (my logic, not the language):
  - Only the space character counts as whitespace. A tab is an unexpected
    character and gives `syntax`.
  - `let let = 5` and `let print = 2` are accepted, because the target is
    treated as any name.
  - `print(3)` is valid, since `(` can follow `print` without a space.
  - `3x` is lexed as `3` then `x`, which gives `syntax`.

## What worked well

- The spec is short and was enough to write a correct 230-line program with no
  rejected `put`. Everything I tried (structs as mutable references,
  recursion between definitions in any order, `while` and `for`, text
  comparison with `==`, `substr`/`ord`/`parse_int`) behaved as I expected.
- An atomic, all-or-nothing `put` with per-definition `ok ... (added)` lines is
  reassuring.
- The error messages are specific and actionable.
- Being able to write `print`, `len`, `str` and `==` on text in short form,
  while `show` reveals the exact operations, is a nice balance.
- Execution is fast enough: 3000 lines with linear variable lookup ran in 0.2 s.
