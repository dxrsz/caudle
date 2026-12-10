# Brief: a spreadsheet engine

A command-line spreadsheet. Input lines are commands:

- `SET A1 <formula>` sets a cell. Formulas: numbers (floats), cell references
  (`B12`), `+ - * /`, unary minus, parentheses, comparison operators giving 1
  or 0, and functions over arguments and ranges: `SUM(A1:B3)`, `MIN`, `MAX`,
  `AVG`, `COUNT`, `IF(cond, a, b)`, `ABS`, `ROUND(x, digits)`.
- `GET A1` prints the value, or an error such as `#DIV/0`, `#CYCLE`, `#REF`,
  `#PARSE`.
- `SHOW A1:C5` prints a block as a table.
- `DEPS A1` prints the cells A1 depends on, directly and indirectly.
- `UNDO` reverts the last `SET`.

Cells recompute when what they depend on changes, in dependency order, and
cycles are detected and reported rather than looping. Decide and document the
details yourself. Aim for several hundred lines of Caudle across many
definitions. No network. No Rust.
