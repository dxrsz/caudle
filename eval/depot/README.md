# Depot: one product, built ticket by ticket

The other evaluations here give a model one task. This one gives it a job:
72 feature tickets for a back-office system, in order, each visible only
when the one before is closed. It starts as a command loop and ends as about
12,000 lines covering products, stock, orders, invoicing, a double-entry
ledger, undo, a script language, queries, import and export, currencies,
permissions and year-end close. Later tickets cut across earlier work the way
real requests do: a rounding setting, error codes on every message, undo,
prices that include tax.

The developer is one Claude Opus 5.5 agent working alone, in Caudle. A Python
program built from the same tickets first is the reference.

- `CHARTER.md`: what every developer is told at the start.
- `tickets-*.txt`: the queue. `build_queue.py` packs it for the ticket tool.
- `ticket`: the tool a developer uses. It shows the current ticket and
  nothing later, checks the ticket's example, and on `done` snapshots the
  program and reveals the next.
- The Python developer went first, with no expected outputs. `gen_ref.py`
  then ran its program, as it stood at each ticket, on every example so far,
  and on a hidden variant of each example with different numbers. The Caudle
  developer was given each ticket with the Python program's exact output for
  its example.
- `grade.py` runs a developer's program as it stood when each ticket was
  closed on the hidden variants: the new ticket's ("new work") and every
  earlier one's ("still works").
- `results/`: the grades, time and size per ticket, and a summary.
- `built/`: the finished program, the reference in `python/`, and a Rust
  build of the same tickets in `rust/`.

See `../RESULTS.md` for what came of it.
