# Feedback: calculator task

The program (12 definitions, written in one put from `prog.caudle`) was accepted on the first `put` and gave the expected output for the TASK.md example and about 40 edge cases I added: repeated unary minus, `print(5)`, 10-digit literals, leading zeros, `let`/`print` used as variable names, tab-only lines, unbalanced parentheses, `3x`, a failed `let` that leaves the old value in place, the order of errors when both sides fail, negative `%`, and nesting 3000 deep.

## Spec problems

- `fields(t, seps)`: the spec says a text of only separators gives an empty list. It does not say what `fields("", " ")` gives. I assumed an empty list too, and I did not need to rely on it.
- I could not tell whether `match` can be used directly on a call result (`match eval(inner, vars) { ... }`) or only on a name. It works, but the spec's only example matches on a parameter.
- The spec does not say whether an arm of a `match` may assign to a `var` declared outside the match. It can, and I used that to unpack `Res.Ok`. Stating it would help.
- It was not clear whether `;` may join several statements inside a `{ }` block on one line, such as `push(...); push(...)`. It can. The spec mentions `;` only in passing.

## Missing features

- **A `?` operator, or any short way to pass an error up.** Unpacking `Res` in `eval` took about 6 lines per operand (a `var`, then a `match` with `Ok`/`Err` arms) where `?` would be one token. In total that was about 15 lines.
- **Tuples, or several results from one function.** The lexer fills three parallel lists (kinds, nums, names) in a struct, rather than returning a list of token values. That was about 5 extra lines and some clumsiness, though an enum Token would have been an alternative.
- **A `char in "+-*/%()="` test** (something like `find(text, chr(c)) >= 0` works, but needs a conversion). Instead I wrote a long chain of `||`, one line.

## Tool problems

- None hit. `put` printed one clear `ok` line per definition, and `show` adds type annotations as documented.
- Minor: `show` turns `ln += 1` into `ln = ln + 1` and splits `;`-joined statements onto separate lines. That is harmless but surprising when you diff it against your own file.

## Mistakes

- No rejected writes and no wrong results. Writing the parser as plain recursive descent with a shared mutable struct `P` (the `pos`/`ok` fields) mapped well onto the spec's rule that structs are passed by reference.
- I had one design doubt: whether `let let = 5` should be valid. TASK.md says `let`/`print` are ordinary names "inside an expression" but is silent about the target of a `let`. I accepted any name as the target. If the hidden tests treat `let let = 1` as a syntax error, that is a judgement call on the task, not on the language.

## What worked well

- Recursive enums plus exhaustive `match` made the AST and the evaluator short and safe.
- The spec's statements about integer semantics (truncation, the sign of `%`) exactly matched what the task needed, so no workaround was required.
- `input()`'s handling of `\r` and the final line break was documented precisely.
- Deep recursion (3000 levels) just worked.
- `put` is atomic and checks every definition, which made a single-file workflow (edit `prog.caudle`, put it all again) painless.
