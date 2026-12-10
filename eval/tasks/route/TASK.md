# Task: cheapest routes on a grid

Write a Caudle program that reads a grid and some queries from standard input
and prints cheapest-route costs, exactly as described here.

## Input

- Line 1: `R C`, the number of rows and columns (1 to 50 each).
- The next R lines: C characters each. `#` is a wall. `S` is the start (exactly
  one). `E` is the end (exactly one). A digit `1`-`9` is an open cell that costs
  that much to enter. Entering `S` or `E` costs 0.
- Every following line is a query. Lines are numbered from 1 for the whole
  input (line 1 is `R C`).

A route moves between open cells that share an edge (up, down, left, right).
Its cost is the sum of the costs of the cells it enters; the cell it begins on
is not counted.

## Output

1. `COST n`, the cost of the cheapest route from `S` to `E`, or `NO PATH`.
2. `REACHABLE n`, the number of cells (including `S`) that can be reached from `S`.
3. One line per query line, in order:
   - A query is two integers `r c` (row and column, both starting at 0)
     separated by one or more spaces, with optional leading and trailing
     spaces. Each integer is 1 to 4 decimal digits.
   - If the cell is reachable from `S`: `DIST r c n` with the cheapest cost.
   - If it is inside the grid but is a wall or cannot be reached: `UNREACHABLE r c`.
   - If the line is empty or only spaces: print nothing.
   - Anything else (wrong number of fields, not integers as described, or
     outside the grid): `BAD k`, where k is the line number.
   - `r` and `c` are printed without leading zeros.

## Example

Input:

```
3 5
S1#9E
92#1#
11111
0 1
2 4
0 2
1 4
7 7
x 1

 02  3
```

Output:

```
COST 16
REACHABLE 12
DIST 0 1 1
DIST 2 4 7
UNREACHABLE 0 2
UNREACHABLE 1 4
BAD 9
BAD 10
DIST 2 3 6
```
