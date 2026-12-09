# Task: orders gain a rounding mode

This is a pricing system. It has 60 pricing rules (`r00` to `r59`), each a
handful of small functions, built on a set of shared helpers. The program
reads orders from standard input, one per line, and prints a price for each,
then a total.

## Current behaviour

An order line has five whole numbers separated by spaces:

    rule qty price tier code

Lines with any other number of fields are skipped. Percentages are worked out
by the shared helper `percent(total, p)`, which is `total * p / 100` with the
remainder dropped. Some rules call it directly, some reach it through other
shared helpers, some never use it.

## The change

An order line now has a sixth field, `rounding`:

    rule qty price tier code rounding

Lines must now have exactly six fields; any other number is skipped, as
before. **Every percentage worked out while pricing an order must round the
way that order's `rounding` says**, wherever in the system it is worked out:

| rounding | a percentage of `total` at `p` percent is |
|---|---|
| 0 | `total * p / 100` (as now) |
| 1 | `(total * p + 50) / 100` |
| 2 | `(total * p + 99) / 100` |

`/` is whole-number division, and no value here is negative. Any other value
of `rounding` behaves as 0. Nothing else about the output changes.

`sample.in` is an input in the new format and `sample.out` is exactly what
the changed program must print for it. The work will be graded on other
inputs of the same kind, so a change that only happens to fit the sample is
not enough: every rule must be right.
