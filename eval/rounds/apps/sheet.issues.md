# ISSUES: spreadsheet engine in Caudle

## Bugs

### 1. Release build segfaults on recursion that `run` handles, and loses printed output
- **Severity:** crash. The output printed before the crash is lost too.
- **Repro:** `repro/deep_recursion2.caudle`, with the commands in `repro/README-deep.txt`:
  ```
  ./caudle --db repro/deep2.db put repro/deep_recursion2.caudle
  ./caudle --db repro/deep2.db build -o repro/deep2
  echo 80000 | repro/deep2; echo $?                          # prints nothing, exit 139 (SIGSEGV)
  echo 80000 | ./caudle --db repro/deep2.db run --no-warm        # start / 0
  echo 80000 | ./caudle --db repro/deep2.db run --interp --no-warm  # start / 0
  ```
  The program is a Tarjan-style recursion down a chain. Each frame does a
  `for` over a one-item list and two map updates. 60,000 levels work in the
  release build and 80,000 crash. The compiled `run` still works at 700,000.
- **What happened:** the release build dies with SIGSEGV and no `fault:`
  message. `print("start")` runs before the recursion, but its output never
  appears, because the buffer is not flushed.
- **Expected:** the same result in all three modes. If the stack really is too
  small, I expected a `fault:` message, with the earlier output written. The
  spec says "output printed before a fault is still written" and "Recursion
  thousands of calls deep is fine". The release limit is much lower than the
  `run` limit, so code tested with `caudle run` crashes once it is shipped.
- **Seen in the app:** a `SET` that closed a cycle of 700,000 cells
  (`tests/work/chain2.txt`) crashed only the release build. So did a formula
  with 100,000 nested parentheses: release exit 139, while interpreted and
  compiled both print `1`. I worked around the first case by making the SCC
  pass iterative (`strong_from`). The parser is still recursive.
- **Related:** the interpreter has its own limit. `repro/deep_recursion.caudle`
  with input 800000 makes `run --interp` abort with Rust's
  `thread 'main' has overflowed its stack / fatal runtime error`, exit 134. It
  gives no Caudle fault and names no function. Compiled and release give
  `799999`. I am less sure this one is a bug, because some limit has to exist,
  but the three modes disagree and none of them reports it as a Caudle fault.

No other differences. Across about 1,350 random scripts of 120 to 400
commands, the interpreted, compiled, release and `--mix 0`/`--mix 1` runs all
gave byte-identical output that also matched a Python reference.

## Spec problems

- **Float formatting threshold is unspecified.** The spec says "`print` and
  `str` write a float as the shortest text that reads back the same, always
  with a `.` or an exponent: `100.0`, `0.1`, `1e+21`". The example `1e+21`
  suggests large numbers switch to an exponent at 1e21. In fact `1e16` already
  prints as `1e+16`. At the small end `0.00001` prints in full, while
  `0.000001` prints as `1e-06`. So the switch points are 1e16 and 1e-5, which
  matches neither Python nor JavaScript. All modes agree. I had to probe this
  to write my reference.
- **`min`/`max` on NaN are unspecified and asymmetric.** The spec says only
  "On floats". The results are `min(nan, 1.0) = 1.0`, `min(1.0, nan) = nan`
  and `max(nan, 1.0) = 1.0`, which behaves like `a < b ? a : b`. This is
  consistent across modes, but it is neither IEEE minNum nor Rust's `f64::min`.
  It should be stated.
- **Map order after `remove` is ambiguous.** The spec says a map "Remembers
  the order keys were first added." A key that is removed and added again goes
  to the end (it is treated as newly added). That is a reasonable choice, but
  "first added" suggests otherwise.
- **Discarding a function result is not mentioned.** I changed `set_formula`
  to return `int`. The old statement calls `set_formula(...)` still checked,
  with the result silently dropped. That is fine, but the spec never says it
  is allowed.

## Friction

- **The source line in an interface-change error is in neither form `put`
  accepts.** When a struct change broke a stored `main`, the error said "line
  numbers are those of `caudle show`". The line it quoted was
  `map_set(s.cells, ...)`. `caudle show` prints `s.cells[...] = ...` and
  `--stored` prints `@map_set(...)`. This cost me a moment, not more.
- **`rm` has no undo.** I ran `caudle rm main` while trying out `rm`'s refusal.
  Nothing uses `main`, so it was removed, and the database has no history. I
  restored it from a `show --all` snapshot. This is my mistake and the
  behaviour matches the spec, but an undo or a confirmation for `main` would
  help.
- Otherwise the tool was pleasant to use. Errors that say which stored users
  to resubmit, `mv` rewriting every caller (including shadowing a built-in,
  which turns `print` into `@print` in the callers), and the no-op re-`put` all
  worked well. A fresh-database round trip of `show --all` and
  `show --stored --all` was exact.

## What you built

There are 60 definitions, about 1,075 lines as printed by `caudle show --all`.
The source stages are in `src/s1_*.caudle` to `src/s12_*.caudle`, in the order
they were `put`. Along the way I changed `Cell` and `Sheet` fields twice,
changed the signatures of `set_formula` and `recompute`, renamed with `mv`
(`assign` became `set_formula`), removed definitions with `rm` (`expr_text`
and the recursive `strong`), and replaced the recursive Tarjan with an
iterative one.

**Behaviour (decided and documented here):**
- **Grid:** columns A..Z then AA..ZZ, rows 1..999. Cell names are not case
  sensitive.
- **Formulas:** float literals (`1`, `.5`, `3.`, `1e-3`), cell references,
  `+ - * /`, unary `-` and `+`, and parentheses. The comparisons
  `< > <= >= = == <> !=` give 1 or 0 and are loosest, chaining left to right.
  The functions are `SUM MIN MAX AVG COUNT` (ranges or formulas, at least one
  argument), `IF(c,a,b)` (lazy, where any value other than 0 counts as true),
  `ABS(x)` and `ROUND(x,d)`. `ROUND` rounds halves away from zero, truncates
  `d`, clamps it to ±15 and accepts negative `d`. A range is allowed only as
  an argument of the aggregates, and `B3:A1` is normalised. A leading `=` is a
  parse error.
- **Errors:**
  - `#PARSE`: syntax or arity.
  - `#NAME`: an unknown function or bare word.
  - `#REF`: a reference shaped like a cell but outside the grid.
  - `#DIV/0`: dividing by zero, or `AVG` of nothing.
  - `#CYCLE`: the cell is on a reference cycle.

  Errors propagate left to right, and ranges are read column by column. Cells
  that use a cycle cell get `#CYCLE` through propagation, unless `IF` skips it.
- **Values:**
  - An empty cell counts as 0 in formulas.
  - The aggregates skip empty cells.
  - `MIN` and `MAX` of nothing give 0.
  - Whole numbers below 1e15 print without `.0`. Other numbers use Caudle's
    `str`, so `inf` and `nan` can appear.
- **Commands:**
  - `SET cell formula` prints nothing. An empty formula clears the cell.
  - `GET` prints the value, or `(empty)`.
  - `SHOW range` (or a single cell) prints a right-aligned table. Each column
    is as wide as its widest entry, columns are separated by two spaces, and
    empty cells are blank.
  - `DEPS` lists every cell referred to directly or transitively, including
    empty cells, in column-then-row order, or prints `(none)`.
  - `UNDO` reverts the last SET; an undo is not itself undoable. When there is
    nothing left it prints `nothing to undo`.
  - `STATS` prints the cell count and how many cells the last change
    recomputed.
  - Bad commands print `error: ...`.
- **Recompute:** each cell keeps its direct references and the reverse edges.
  A SET recomputes only the changed cell and its transitive dependents, in
  topological order (Kahn's algorithm). Cells left over when that stalls go
  through Tarjan's SCC. Members of cycles (and self-references) get `#CYCLE`,
  and the remaining cells are then evaluated normally.

**How I verified it:**
- `tests/ref.py` is an independent Python reference. It recomputes everything
  from scratch on every query and finds cycles by reachability, with no
  incremental graph.
- `tests/gen.py` writes random scripts. They cover dense and sparse grids,
  two-letter columns, broken formulas, out-of-grid references,
  lower-case names, UNDO/DEPS/SHOW/STATS, and inf and NaN.
- `tests/fuzz.sh FROM TO N` compares the reference with `run --interp
  --no-warm`, with `warm` plus `run --no-warm`, and with the `build -o`
  binary.
- Results: 0 differences over 1,000 seeds × 300 commands, plus several smaller
  runs after later changes. `--mix 0/1` matched on 6 seeds.
- Directed tests are `tests/t1.txt` and `tests/t_nan.txt`, with expected
  output in the `.ref` files.
- Edge cases checked: CRLF, tabs, non-ASCII bytes, empty input, and 20,000
  levels of nesting in all modes.
- A 700,000-cell chain and cycle runs in about 2 s compiled and uses about
  3.7 GB of memory. The release build needed the iterative SCC (bug 1).

**Not done:** the parser is still recursive, so a formula nested about
100,000 deep crashes the release build (bug 1). The `DEPS` output for a big
range is very long, because it includes empty cells.
