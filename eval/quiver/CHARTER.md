# Quiver

Quiver is a graph database with a query language modelled on Cypher, the
language of Neo4j. You are its developer.

Work arrives as tickets, one at a time, in order. Each ticket adds a feature
or changes existing behaviour. Everything earlier tickets asked for keeps
working unless a later ticket says otherwise. The product will keep growing
for a long time, to tens of thousands of lines, so organise the code the way
you would for a product you expect to maintain for years, and keep an
automated test suite as you go, as a professional would.

Where a ticket is silent on a detail of the query language, do what Cypher
does in Neo4j. Where it is silent on output, follow the conventions below
and the product's existing output.

## How the program is used

Quiver reads statements on standard input, one per line, and prints each
one's result on standard output. It keeps the graph in memory; nothing
survives between runs. `./run` starts it (`./run < script`). Keep `./run`
working: it is how your work is checked.

- A blank line, or a line whose first characters are `//`, is ignored.
- Keywords and function names are not case-sensitive. Labels, relationship
  types, property names and variables are.
- A statement that cannot be carried out prints exactly one line starting
  `error: ` and changes nothing at all, even if part of it had already been
  done. The program then carries on with the next line.
- The same input always gives the same output.

## Values and how they print

- Whole numbers; decimal numbers (printed with at most six decimal places,
  trailing zeros removed, but always at least one: `2.0`, `0.333333`); text,
  printed in double quotes (`"Ann"`); `true`, `false`; `null`.
- Lists print as `[1, "a", null]`; maps as `{name: "Ann", n: 1}` with keys
  in alphabetical order.
- Nodes are numbered `n1`, `n2`, ... and relationships `e1`, `e2`, ... in the
  order they are created; a number is never used again.
- A node prints as `(n1:Person:Admin {age: 30, name: "Ann"})`: labels in
  alphabetical order, properties in alphabetical order, and the braces left
  out when it has none. A relationship prints as `[e1:KNOWS {since: 2020}]`.

## Results

- A statement that returns rows prints a table: a header line of column
  names, a line of dashes (one run per column, as wide as the column), then
  a line per row. Columns are separated by two spaces and are as wide as
  their widest cell, header included. Numbers are right-aligned, everything
  else left-aligned. No line ends in spaces. A result with no rows prints
  the header and dashes and then `(no rows)`.
- A column is named by its `AS` name, or else by the text of its expression
  as written.
- A statement that changes the graph prints, after any table, one line
  saying what it did, listing only what happened, in this order:
  `created 2 nodes, created 1 relationship, set 3 properties, added 1 label,
  removed 1 property, removed 1 label, deleted 1 node, deleted 2 relationships`
  (singular or plural as fits). A statement that changes nothing and returns
  nothing prints `no changes`.

## Tickets

    ./ticket            the current ticket, and how many remain
    ./ticket check      run the current ticket's example through ./run
    ./ticket check all  run every example so far
    ./ticket done       close the current ticket and reveal the next

You cannot see later tickets. Close a ticket only when it is finished: the
program is snapshotted at that moment. Carry on until none remain.

Each ticket has an example script, saved for you as `examples/NN.in`. Where
an expected output exists it is `examples/NN.out`, and `./ticket check`
compares against it. Earlier examples stay in `examples/`; where their
expected output has changed because of a later ticket, the file is updated.
