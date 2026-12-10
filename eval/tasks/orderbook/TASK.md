# Task: a limit order book in Caudle

Write a Caudle program that reads commands from standard input (one per line) and
prints results to standard output, exactly as described here.

## Input lines

Fields are separated by one or more spaces; leading and trailing spaces are allowed.
Lines are numbered from 1. A line that is empty or only spaces is ignored (it prints
nothing) but still counts in the numbering. Command words are upper case.

| Line | Meaning |
|---|---|
| `BUY id price qty` | New buy order. |
| `SELL id price qty` | New sell order. |
| `CANCEL id` | Cancel a resting order. |
| `BOOK` | Print the book. |
| `TOP` | Print the best prices. |

A line is **rejected** when any of these holds: the command word is not one of the five;
the number of fields is wrong for that command; a `price` or `qty` is not made of 1 to 9
decimal digits only, or is zero; a `BUY`/`SELL` reuses an `id` that an earlier accepted
`BUY`/`SELL` already used (even if that order has since traded away or been cancelled).
A rejected line prints `REJECT n`, where `n` is its line number, and has no other effect.

## Matching

An accepted order first trades against resting orders on the other side, then any
remaining quantity rests in the book.

- An incoming `BUY` at price P trades with resting sells priced `<= P`, taking the lowest
  price first. An incoming `SELL` at price P trades with resting buys priced `>= P`,
  taking the highest price first. Among resting orders at the same price, the one that was
  accepted earlier trades first.
- Each trade is for the smaller of the two remaining quantities, at the **resting**
  order's price, and prints `TRADE buyId sellId price qty`.
- Matching repeats until the incoming order is filled or nothing on the other side
  qualifies. A resting order whose quantity reaches zero leaves the book.

## Other commands

- `CANCEL id`: if that order is resting, remove it and print `CANCELLED id qty` with its
  remaining quantity; otherwise print `NOTFOUND id`.
- `BOOK`: print `BIDS`, then one line per buy price level, highest price first, as
  `price totalQty orderCount`; then `ASKS`, then one line per sell price level, lowest
  price first, in the same form.
- `TOP`: print `TOP bid ask` with the highest resting buy price and the lowest resting
  sell price; print `-` in place of a side that is empty.

## End of input

After the last line, print
`SUMMARY trades=T volume=V notional=N resting=R`, where T is the number of trades, V the
sum of traded quantities, N the sum of price times quantity over all trades, and R the
number of orders still resting.

Inputs have at most 3000 lines.

## Example

Input:

```
BUY a 100 5
SELL b 101 3
TOP
SELL c 99 7
BOOK
CANCEL b
CANCEL a
BUY d 0 4

BUY c 105 1
```

Output:

```
TOP 100 101
TRADE a c 100 5
BIDS
ASKS
99 2 1
101 3 1
CANCELLED b 3
NOTFOUND a
REJECT 8
REJECT 10
SUMMARY trades=1 volume=5 notional=500 resting=1
```
