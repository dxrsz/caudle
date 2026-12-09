# Depot

Depot is a back-office system for a small wholesale distributor: products,
stock, customers, orders, invoicing, accounts. You are its developer.

Work arrives as tickets, one at a time, in order. Each ticket adds a feature
or changes existing behaviour. Everything earlier tickets asked for keeps
working unless a later ticket says otherwise. The product will keep growing
for a long time, to tens of thousands of lines, so organise the code the way
you would for a product you expect to maintain for years.

## How the program is used

Depot is driven by a script of commands on standard input, one per line, and
prints results on standard output. It keeps everything in memory; nothing
survives between runs. `./run` starts it (`./run < script`). Keep `./run`
working: it is how your work is checked.

- A blank line, or a line whose first character is `#`, is ignored.
- Words are separated by spaces. A word in double quotes may contain spaces:
  `product add P1 "Blue widget" 2.50`. There are no escapes inside quotes.
- A command that cannot be carried out prints exactly one line starting
  `error: ` and changes nothing. The program then carries on with the next
  line.
- Money is exact, held in cents, and printed with two decimals: `12.50`,
  `0.05`, `-3.00`. On input, `3` means 3.00 and `3.5` means 3.50; more than two
  decimals is an error.
- Quantities are whole numbers.
- The same input always gives the same output.

## Tickets

    ./ticket            the current ticket, and how many remain
    ./ticket check      run the current ticket's example through ./run
    ./ticket done       close the current ticket and reveal the next

You cannot see later tickets. Close a ticket only when it is finished: the
program is snapshotted at that moment. Carry on until none remain.

Each ticket has an example script, saved for you as `examples/NN.in`. Where
an expected output exists it is `examples/NN.out`, and `./ticket check`
compares against it. Earlier examples stay in `examples/`; where their
expected output has changed because of a later ticket, the file is updated.
