# Task: a calculator with variables

Write a Caudle program that reads statements from standard input, one per line,
and prints results exactly as described here.

## Statements

Lines are numbered from 1. A line that is empty or only spaces is skipped (it
still counts in the numbering).

- `let NAME = EXPR` evaluates EXPR and stores it in the variable NAME. Prints
  nothing.
- `print EXPR` evaluates EXPR and prints its value on its own line.

## Expressions

- Integers: 1 to 9 decimal digits.
- Variable names: a letter or `_`, then letters, digits or `_`. `let` and
  `print` are ordinary names when used inside an expression.
- Binary operators `+ - * / %`, unary `-`, and parentheses.
- `* / %` bind tighter than `+ -`. Operators of equal precedence group left to
  right. Unary `-` binds tighter than any binary operator and may be repeated
  (`--3` is 3).
- `/` truncates toward zero (`-7 / 2` is `-3`). `%` gives the remainder of that
  division (`-7 % 2` is `-1`).
- Spaces may appear anywhere between tokens and are otherwise ignored. They
  are required only where two names or numbers would otherwise run together,
  for example after `let` and `print`.
- Test inputs never overflow 64-bit signed arithmetic.

## Errors

A line with an error prints exactly one line and has no other effect (a failed
`let` leaves the variable as it was).

- `ERROR n: syntax` when line n is not a valid statement. This includes
  an integer longer than 9 digits and any unexpected character. A line is
  checked for syntax completely before anything is evaluated, so a syntax
  error wins over the errors below.
- `ERROR n: undefined NAME` when a variable is used before any successful
  `let` for it.
- `ERROR n: division by zero` for `/` or `%` with a zero right-hand side.

Evaluation goes left to right: the left operand of an operator is fully
evaluated before the right one, and the first error met is the one reported.

## Example

Input:

```
let x = 4 + 2 * 3
print x
print (x - 1) / -3
let y = x % 4 - z

print y
print 10 / (x - 10) + q
let x = x *
print x * - -2
print 1 2
```

Output:

```
10
-3
ERROR 4: undefined z
ERROR 6: undefined y
ERROR 7: division by zero
ERROR 8: syntax
20
ERROR 10: syntax
```
