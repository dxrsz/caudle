# Feedback: calculator task

The whole program (14 definitions, about 170 lines) went in with the first `put` and gave the right output for the TASK.md example on the first run. I also tested about 30 edge cases (see `t.txt`) and they all matched what I expected.

## Spec problems

- The `?` rule says it "must be the last thing on the right-hand side of a `let`, an assignment, or a statement on its own". It doesn't say whether `return f(x)?` or `var left = parse_term(p)?` is allowed. I used `var x = f()?` and it worked. I avoided `return g()?` and wrote `return parse_atom(p)` without `?`, which works because the types match. A sentence on this would help.
- It doesn't say whether a `match` inside a `match` arm, used as a statement in a loop body, needs an `else`. It worked, but I had to guess.
- It doesn't say whether you can use `let (a, b, c) = st` to take apart a tuple bound by a `match` arm such as `Ok(st)`, or whether you can match directly on `Ok((a, b, c))`. I used the two-step form and it worked.
- Recursion depth: the spec says "thousands of calls deep is fine". A 3000-deep nested parenthesis input worked (about 12000 frames through the recursive-descent functions). Giving a concrete limit would help.
- It doesn't say whether mutual recursion between functions that return `result[...]` combined with `?` is fine. It is.

## Missing features

- There is no `else if` for `match`, and enum variants can't be compared, so I stored operators as byte ints (`'+'`) rather than as an enum. This is fine and cost 0 extra lines.
- I wanted a character-class helper like `is_alnum`. Instead I wrote `is_name_start(c) || is_digit(ord(...))` (about 3 lines).
- I wanted a way to get a non-empty `result` error tag (an error enum) rather than a text message. Text messages happened to fit this task exactly, so this cost nothing here.
- I wanted to return the tuple-typed `ok((kind, target, e))` with named parts. A struct would have needed one more definition, so the tuple was fine.

## Tool problems

- None hit. `put` output (`ok ... (added)`, `checked 14 of 14 definitions`) was clear.
- Small surprise: in `ls` the definitions are listed alphabetically, not in submission order. That's fine.
- I never saw an error message, so I can't judge how good they are.

## Mistakes

- None in Caudle itself. My only mistake was a zsh `printf` problem (a literal `%` in my test input), which had nothing to do with Caudle.

## What worked well

- Enums with payloads, `match`, and `result` with `?` make a recursive-descent parser and evaluator very direct. The first submission compiled and was correct.
- Structs being shared by reference (`p.pos += 1` inside a helper) made the parser-state object natural.
- Character literals as ints (`c == '+'`) and `ord`/`substr` were all I needed for lexing.
- The `input()` rules (final newline, `\r` removal) are spelled out exactly, which matters for exact-output tasks.
