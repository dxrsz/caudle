# Task: arithmetic on large numbers

Write a Caudle program that reads commands from standard input, one per line,
and prints one result line per command, exactly as described here.

Numbers are non-negative integers written in decimal with 1 to 300 digits.
They are far too large for a 64-bit integer. Leading zeros are allowed in the
input. Results are printed without leading zeros (zero is `0`).

Fields are separated by one or more spaces; leading and trailing spaces are
allowed. Lines are numbered from 1. An empty line or a line of only spaces
prints nothing but still counts in the numbering.

| Line | Result |
|---|---|
| `ADD a b` | a + b |
| `SUB a b` | a - b, with a leading `-` when it is negative |
| `MUL a b` | a times b |
| `CMP a b` | `LT`, `EQ` or `GT` as a is less than, equal to or greater than b |
| `FACT n` | n factorial, for n from 0 to 400 |
| `POW a n` | a to the power n, for n from 0 to 200 (`POW 0 0` is 1); a has at most 20 digits |
| `DIGITS a` | the sum of the decimal digits of a |

Any other line prints `ERROR k`, where k is its line number. That covers an
unknown command word (command words are upper case), the wrong number of
fields, a field that is not 1 to 300 decimal digits, an `n` above its limit,
and an `a` that is too long for `POW`. The limits on `n` and on the length of
`a` in `POW` apply to the value and digit count as written, including leading
zeros for the digit count.

## Example

Input:

```
ADD 999999999999999999999 1
SUB 5 0012
MUL 123456789012345678901234567890 987654321098765432109876543210
CMP 0100 99
FACT 25

POW 2 100
DIGITS 99999999999999999999
FACT 401
ADD 1 x
add 1 2
SUB 7 7
```

Output:

```
1000000000000000000000
-7
121932631137021795226185032733622923332237463801111263526900
GT
15511210043330985984000000
1267650600228229401496703205376
180
ERROR 9
ERROR 10
ERROR 11
0
```
