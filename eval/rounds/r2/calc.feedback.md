# Feedback on Caudle (calculator task)

Program: tokenizer + recursive-descent parser building an AST in parallel
lists, then a separate evaluation pass (so syntax errors are found before any
evaluation). ~190 lines, 17 definitions. Source I piped to `put` is kept in
`prog.caudle` in this folder.

## Spec problems

- `input()` is well specified, but it does not say what happens to a lone `\r`
  in the middle of a line or a final line consisting only of `\r` (I didn't need it).
- "A character is an int" is clear, but it would help to state explicitly that
  `t.num == '('` (int compared with a char literal) is how you match bytes, and
  that char literals work in `if c >= 'a'` comparisons; I verified by experiment.
- Not stated whether a function parameter of struct/list type can have its
  *fields* assigned (`p.pos += 1` where `p` is a parameter). It works; the
  rule "parameters cannot be reassigned" could say it only covers the name.
- Recursion depth limit is not documented. I tested 5000 nested parentheses
  and 5000 unary minuses without problems, but had to find out by experiment.
- Not documented whether `+=` works on a field (`p.pos += 1`). It does.
- `show` output section says every `let`/`var` carries its type; it also
  reformats `if ... { return }` one-liners onto several lines. Harmless, but
  worth a sentence.

## Missing features

- Sum types / enums for AST node kinds and token kinds: used int codes plus a
  parallel-list `Ast` struct with an `add_node` helper (~15 lines).
- A result type / exceptions for "error or value": wrote `struct Res { ok, val,
  err }` and an `if !r.ok { return r }` after each recursive call (~6 lines).
- Character-class helpers (`is_digit`, `is_alpha`): wrote two tiny functions (~6 lines).
- Recursive structs (a `Node` with child nodes) would be nicer than index-based
  trees; not clear whether a struct can contain `list[Self]` — I didn't try.

None of these were painful; the workarounds were small.

## Tool problems

- `put` of a file where only one body changed still prints a line for every
  definition ("replaced, interface unchanged"), which is noisy; a summary like
  "16 unchanged, 1 replaced" would be easier to scan. It also seemed to say
  "replaced" for byte-identical definitions — "unchanged" would be clearer.
- Error message for assigning to a parameter:
  "`x` cannot be reassigned; declare it with `var`" — the advice is
  impossible for a parameter (you cannot declare a parameter with `var`). Better:
  "`x` is a parameter and cannot be reassigned; copy it into a `var`".
- When a function had two errors (bad `+` and missing `return`), only the first
  was reported; fine, but the spec says "every error found is printed", which
  could be read as all errors.
- No complaints about `run`; fault output format is good.

## Mistakes

- No rejected writes: the whole program checked on the first `put`.
- No wrong results on the TASK example or my ~40 edge cases.
- One self-inflicted redundancy (my logic): an initial "blank line" check used
  `trim`, which would also skip lines containing only `\r`/`\t`; I replaced it
  with an explicit only-spaces loop to follow TASK.md literally (tab-only
  line => `ERROR n: syntax`, since a tab is an unexpected character).

## What worked well

- SPEC.md is short and complete enough to write a nontrivial program blind;
  every construct I used behaved as described.
- The checker accepted everything I expected and the error messages I did see
  (in a scratch db) point to the line in the submitted text.
- Struct/list reference semantics made a mutable parser state struct easy.
- `show` giving back the exact text (with types filled in) is handy for editing.
- `input()` handling CRLF and missing final newline removed a common source of bugs.
