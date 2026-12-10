# Feedback: calculator task

The program went in with one `put` (14 definitions, about 190 lines) and passed the TASK.md example the first time. I also ran about 50 edge-case lines and got no wrong results.

## Spec problems

- The spec does not say whether `p.pos += 1` works when `p` is a struct parameter (parameters "cannot be reassigned"). It works because only the field changes, but I had to guess. One sentence would settle it: "a parameter's fields and items can still be changed".
- The spec does not say whether `P { toks: toks, pos: 0, nodes: [] }` can infer the type of an empty list from the struct field. The spec says "a struct field" provides context, so it probably can, and it did work. An example would help.
- Is a `while` condition that calls a function with `&&` short-circuit fine with `ord` out-of-range guards? (`j < n && is_digit(ord(line, j))`) The spec says `&&` short-circuits and it worked. This is fine; I only note that I relied on it.
- `is_space` exists, but the spec does not say what `is_alpha` does on bytes >= 128 (presumably false). That did not matter here.
- Small gap: the spec does not say whether a recursive descent parser nested hundreds of levels deep is OK. "Recursion thousands of calls deep is fine" covers it.

## Missing features

- No sum types or enums. I encoded AST node kinds and token kinds as int tags (`kind: 0/1/2/3`) in a struct, with unused fields filled with dummies (`name: ""`, `l: -1`). That cost about 10 extra lines and some readability.
- No Option or Result type. I wrote `struct R { ok: bool, val: int, err: text }` and an `if !a.ok { return a }` check after every recursive call (about 8 lines). Something like a `?` operator would remove these.
- No references between structs without an index arena. AST children are indices into a `list[Node]` held by a parser state struct (about 5 lines of `add_node`). This was easy enough.
- No `match`/`switch` on chars. I used `if`/`else if` chains on `c == '+' || ...`. This was fine.

## Tool problems

- None blocking. `put` printed a clear `ok ... (added)` line for each definition, plus a count.
- In a scratch DB I deliberately tried bad code. The errors were excellent, for example "`x` cannot be reassigned; declare it with `var`" and "an `if` condition must be bool, found int". It also reported all errors at once and then "nothing was changed".
- I was mildly surprised that `ls` sorts alphabetically rather than by order of definition. That is fine.

## Mistakes

- No rejected `put` and no wrong output from the program.
- My only slips were in shell test scripts and not in Caudle: a `printf` with a literal `%` in the format string (my own error, unrelated to Caudle).

## Decisions on ambiguous points in TASK.md (not spec issues, but worth knowing)

- I treat a tab as an "unexpected character" (syntax error), because the task only mentions spaces. A line of only tabs is therefore a syntax error, not a skipped line.
- `let let = 5` and `let print = 1` are accepted (the target is an ordinary name).
- `print` with no expression, `let x` and `let = 4` are syntax errors. Keywords are case-sensitive (`PRINT 3` is a syntax error).
- Leading zeros count toward the 9-digit limit.

## What worked well

- The language is small and predictable. Everything I wrote type-checked on the first `put`.
- The built-ins (`input()`, `ord`, `is_digit`, `is_alpha`, `substr`, maps with `has`) covered a tokenizer and evaluator without any helper libraries.
- Sharing structs and lists by reference made a mutable parser state (`P`) natural.
- `/` and `%` truncate toward zero, which exactly matched the task, so I needed no sign fix-ups.
- Error messages are clear and actionable, and `put` is atomic.
