# Task: extend an existing order book

The database `work.db` already holds a working limit order book written in
Caudle. Read it first (`caudle ls`, `caudle show --all`). Its current behaviour is
described in "Current behaviour" below. **Change the existing program** so
that it also does what "New behaviour" describes. Everything not mentioned
there must keep working exactly as before.

## Current behaviour

The program reads commands from standard input (one per line) and prints
results to standard output.

Fields are separated by one or more spaces; leading and trailing spaces are
allowed. Lines are numbered from 1. A line that is empty or only spaces is
ignored (it prints nothing) but still counts in the numbering. Command words
are upper case.

| Line | Meaning |
|---|---|
| `BUY id price qty` | New buy order. |
| `SELL id price qty` | New sell order. |
| `CANCEL id` | Cancel a resting order. |
| `BOOK` | Print the book. |
| `TOP` | Print the best prices. |

A line is **rejected** when any of these holds: the command word is not a
known one; the number of fields is wrong for that command; a `price` or `qty`
is not made of 1 to 9 decimal digits only, or is zero; a `BUY`/`SELL` reuses an
`id` that an earlier accepted `BUY`/`SELL` already used (even if that order has
since traded away or been cancelled). A rejected line prints `REJECT n`, where
`n` is its line number, and has no other effect.

An accepted order first trades against resting orders on the other side, then
any remaining quantity rests in the book.

- An incoming `BUY` at price P trades with resting sells priced `<= P`, taking
  the lowest price first. An incoming `SELL` at price P trades with resting
  buys priced `>= P`, taking the highest price first. Among resting orders at
  the same price, the one that was accepted earlier trades first.
- Each trade is for the smaller of the two remaining quantities, at the
  **resting** order's price, and prints `TRADE buyId sellId price qty`.
- Matching repeats until the incoming order is filled or nothing on the other
  side qualifies. A resting order whose quantity reaches zero leaves the book.

Other commands:

- `CANCEL id`: if that order is resting, remove it and print `CANCELLED id qty`
  with its remaining quantity; otherwise print `NOTFOUND id`.
- `BOOK`: print `BIDS`, then one line per buy price level, highest price first,
  as `price totalQty orderCount`; then `ASKS`, then one line per sell price
  level, lowest price first, in the same form.
- `TOP`: print `TOP bid ask` with the highest resting buy price and the lowest
  resting sell price; print `-` in place of a side that is empty.

After the last line, print `SUMMARY trades=T volume=V notional=N resting=R`,
where T is the number of trades, V the sum of traded quantities, N the sum of
price times quantity over all trades, and R the number of orders still resting.

## New behaviour

1. **Owners.** `BUY` and `SELL` take an optional fifth field, the owner:
   `BUY id price qty owner`. An order without it has the owner `-`. Four or
   five fields are accepted; any other count is rejected as before.

2. **`AMEND id qty`** reduces the remaining quantity of a resting order.
   - Exactly three fields, otherwise the line is rejected.
   - `qty` must be 1 to 9 decimal digits and not zero, otherwise the line is rejected.
   - If no order with that id is resting, print `NOTFOUND id`.
   - If `qty` is not smaller than the order's remaining quantity, the line is rejected.
   - Otherwise set the remaining quantity to `qty` and print `AMENDED id qty`
     (the quantity without leading zeros).
     The order keeps its place in the queue.

3. **`POSITION owner`** (exactly two fields) prints `POSITION owner bought sold`:
   the total quantity that owner has bought and the total it has sold, over
   all trades so far. An owner that has never traded prints `0 0`.

4. **No self-trading.** An incoming order never trades with a resting order
   that has the same owner, unless that owner is `-`. Such resting orders are
   skipped as if they were not there, and stay in the book.

5. **`BOOK` shows owners per level.** Each level line becomes
   `price totalQty orderCount owners`, where `owners` is the number of distinct
   owners among the orders at that level (`-` counts as one owner).

6. The `SUMMARY` line gains a field at the end: ` owners=K`, where K is the
   number of distinct owners, other than `-`, that appeared on any accepted
   `BUY` or `SELL`.

## Example

Input:

```
BUY a 100 5 ann
SELL b 101 3 bob
SELL c 100 2 ann
SELL d 100 4 bob
BOOK
AMEND b 1
AMEND b 1
AMEND zz 1
POSITION ann
POSITION bob
POSITION carl
BUY e 101 9
BOOK
```

Output:

```
TRADE a d 100 4
BIDS
100 1 1 1
ASKS
100 2 1 1
101 3 1 1
AMENDED b 1
REJECT 7
NOTFOUND zz
POSITION ann 4 0
POSITION bob 0 4
POSITION carl 0 0
TRADE e c 100 2
TRADE e b 101 1
BIDS
101 6 1 1
100 1 1 1
ASKS
SUMMARY trades=3 volume=7 notional=701 resting=2 owners=2
```
