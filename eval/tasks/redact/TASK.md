# Task: redact text with regular expressions (uses Rust)

Write a Caudle program that reads lines from standard input and prints each one
redacted, then a summary, exactly as described here.

Caudle has no regular expressions of its own. **Use the `regex` crate from
crates.io through Caudle's Rust interop** (see `caudle help rust`). Keep the
program's control flow, counting and output in Caudle; use Rust only for the
matching and replacing.

## Rules

For each input line, in this order:

1. Replace every email address with `<email>`. An email address is a match of
   `[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}`.
2. In what is left, replace every match of `[0-9]{3,}` (a run of three or more
   digits) with `#`.
3. Print the resulting line.

Matches are found left to right and do not overlap, as `regex` does by default.

After the last line print `EMAILS e NUMBERS n LINES k`, where e and n are the
total numbers of replacements of each kind and k is the number of input lines
in which at least one replacement of either kind was made.

## Example

Input:

```
Mail bob@example.com or call 5551234.
Order 12 shipped to a.b+c@mail.co.uk, ref 000123456
nothing here
x@y.z and 99 and 100
```

Output:

```
Mail <email> or call #.
Order 12 shipped to <email>, ref #
nothing here
x@y.z and 99 and #
EMAILS 2 NUMBERS 3 LINES 3
```
