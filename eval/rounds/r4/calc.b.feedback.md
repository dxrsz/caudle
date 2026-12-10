# Feedback

## Spec problems

- Mutual recursion / forward reference between functions is stated ("any order"), and worked, but it is not said whether a struct parameter can be reassigned field-wise *and* have a list field pushed to (`push(p.toks, ...)`). It works; a one-line example of mutating a list held in a struct parameter would reassure.
- The "match as last statement needs no return" rule is described for functions whose final statement is a match where *every arm returns*. It is unclear whether an arm that ends in an `if ... { return } return ...` sequence counts as "returns". It does (my `run_line` and `eval` rely on it), but the spec could say "every path in every arm".
- It is not stated whether a `match` can be applied directly to a call result (`match eval(inner, vars) { ... }`) rather than a name. It can.
- `trim` strips spaces, tabs and line ends; there is no space-only variant, and nothing says whether `fields(t, " ")` on an all-space line gives `[]` (the spec does say "a text of only separators gives an empty list", which answers it; I wrote my own `trim_spaces` anyway before noticing).
- Minor: the stray blank line inside the Lists table (before `sort_by`) breaks it into two tables in a Markdown renderer.

## Missing features

- No early-exit/`?`-style propagation for enum results. Evaluating a binary operator needed two `match` blocks of 4 lines each to unwrap `Res.Ok` or forward `Res.Err` (about 10 lines of boilerplate in `eval`).
- No way to read an enum field outside `match` and no `var a = match ...` expression form, so I declared `var a = 0` and assigned inside the arm (2 extra lines per operand).
- No exceptions / non-local exit for parse errors: I threaded an `ok: bool` flag through a `Parser` struct and checked it in every loop (about 6 lines).
- A space-only trim (I wrote `trim_spaces`, 7 lines; `fields(line, " ")` would have done it in one).

## Tool problems

- None hit. Every `put` succeeded first time, and the `ok ... (added)` listing per definition was clear.
- Slight surprise: struct and enum declarations go through the same `put` as functions and print a full signature each; for a larger program this output would be long, but it is useful.

## Mistakes

- No rejected writes and no wrong results from the program.
- One self-inflicted test-harness mistake: I used `printf` with `%` in the test input, and the shell's `printf` ate `% 0` as a directive. Unrelated to Caudle.

## What worked well

- The spec is compact and complete enough to write a tokenizer, recursive-descent parser, AST enum and evaluator without any experiments; the program passed the TASK example on the first run.
- Enums with recursive variants plus exhaustive `match` are a very natural fit for an expression tree.
- Character literals as ints (`c == '+'`) and `ord`/`substr` made the lexer straightforward.
- Division and remainder semantics matched the task exactly (truncation toward zero), so no adjustment code was needed.
- `run` is fast (100k-line input in about 0.13 s).
