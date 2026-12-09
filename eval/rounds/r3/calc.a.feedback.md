# Feedback: calculator task

## Spec problems

- Mutual recursion between functions (parse_primary -> parse_expr -> parse_term -> parse_primary) is implied by "may be recursive" and "any order" but not stated outright; it worked.
- It is not said whether a `let` whose value is a struct field (`p.ast.kind`) and then `push(p.ast.kind, ...)` mutates through nested struct fields. "Shared, not copied" covers it, but an explicit nested example would help. It worked as I hoped.
- `fields(t, " ")` returning an empty list for an empty or all-space line is implied but not stated. I used it as the "blank line" test and it was correct.
- `p.pos += 1` on a field of a parameter: the spec says parameters cannot be reassigned, but does not say whether their fields can be. They can (the struct is shared). One sentence would remove the doubt.
- Whether `&&` short-circuit protects a list index (`t.kind[1] == 1 && t.kind[2] == 2`) is covered by "short-circuit", which was enough.

## Missing features

- Sum types / enums: the AST is five parallel lists in a struct (`Ast { kind, val, a, b, name }`) plus a numeric kind code. About 15 extra lines versus an enum-based tree, and less readable.
- A result type: every evaluator return is `Res { ok, val, err }` with explicit `if !r.ok { return r }` checks, about 8 lines of boilerplate.
- A `starts_with` / character-class helper was not needed; the built-ins (`is_digit`, `is_alpha`, `ord`, `substr`) covered the tokenizer well.

## Tool problems

- None encountered. `put` printed a clear per-definition summary; I had no rejected writes.
- Minor: `--help` lists `view`, `check`, `reindex`, `warm`, `build`, `status` and `--interp`/`--mix` flags that SPEC.md never mentions; fine, but the spec says it is "everything".

## Mistakes

- None that reached the tool: the first `put` was accepted and produced the exact expected output for the TASK.md example. I simplified one over-complicated blank-line check before submitting (my logic, not the language).

## What worked well

- The language is small and predictable; the spec was enough to write ~200 lines correctly first time.
- `int` char literals (`'+'`) and `ord` made the tokenizer straightforward.
- `input()` handles `\r\n` and missing final newline, so those edge cases were free.
- Deep recursion (5000 nested parentheses / unary minuses) just worked.
- The `put` output listing each definition with its signature is a good confirmation of what was stored.
