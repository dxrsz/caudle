# Brief: an interpreter for a small Lisp

A Lisp read from standard input and evaluated, with output printed.

- Integers of any size, booleans, symbols, strings, lists, and functions.
- Special forms: `define`, `lambda` (with lexical closures, which Caudle itself
  does not have: you will have to represent environments), `if`, `cond`,
  `let`, `quote`, `begin`, `set!`.
- Built-ins: arithmetic, comparison, `car cdr cons list null? length append
  map filter reduce apply display newline`, string functions of your choice.
- Proper tail calls for at least self-recursion, so a loop of a million
  iterations does not run out of stack. Find out how deep Caudle's own
  recursion can go in each way of running, and report it.
- Clear error messages for malformed input and run-time errors, without
  stopping the interpreter where that is reasonable.

Test it with real programs: factorial of 200, Fibonacci, a prime sieve,
quicksort on a list, the eight queens count, a closure-based counter, mutual
recursion. Aim for several hundred lines of Caudle. No network. No Rust.
