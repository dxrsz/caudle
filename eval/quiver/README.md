# Quiver: a graph database, built ticket by ticket

The same method as [Depot](../depot/README.md), on a product chosen to be
harder on a small language: a graph database with a Cypher-like query
language. 55 tickets take it from evaluating `RETURN 1 + 2` to pattern
matching, aggregation, variable-length and shortest paths, indexes,
constraints, transactions, triggers, stored queries, several graphs,
permissions, undo, text search, graph algorithms (PageRank, Dijkstra,
components, topological order), error positions with a caret, and a speed
ticket on 20,000 nodes and 100,000 relationships.

One Claude Opus 5.5 agent, working alone, in Caudle. A Python program built
from the same tickets first is the reference: the Caudle developer was given
each ticket with the reference's exact output for its example, and graded on
hidden variants with the program as it stood at every ticket, and was asked
to keep an automated test suite.

- `CHARTER.md`, `tickets-*.txt`, `ticket`, `build_queue.py`, `gen_ref.py`,
  `grade.py`: as for Depot.
- `results/`: grades, time and size per ticket, and a summary.
- `built/`: the finished program, the reference in `python/`, and a Rust
  build of the same tickets in `rust/`.

See `../RESULTS.md`.
