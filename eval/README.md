# Can a model that has never seen Caudle write it?

Six tasks. For each, a fresh Claude Opus 5.5 agent gets a folder holding only
the `caudle` binary, [SPEC.md](../SPEC.md) and the task's `TASK.md`. It has never
seen the language, the tests or this repository. It hands back a database.
`grade.sh` runs that database against hidden tests three ways: interpreted,
compiled, and as a release executable.

| Task | What it exercises |
|---|---|
| `orderbook` | State, structs, lists, input parsing. |
| `wordstats` | Text handling, counting, sorting. |
| `route` | Grids, shortest paths. |
| `calc` | A tokenizer, a recursive parser, error handling. |
| `bignum` | Digit-by-digit arithmetic on long numbers. |
| `amend` | Changing an existing database, including a struct every function uses. |
| `redact` | Rust interop: the `regex` crate. Added after round 2; not part of the criterion below. |

## What counts as success

Fixed before the first round was run:

1. **Correct.** In a final confirmation round of two independent agents per
   task, all 12 databases pass every hidden test in all three ways of running.
2. **Fluent.** Across those 12 runs, at least 80% of `put` commands are
   accepted. The tool's own log (`<db>/log`) is the count.
3. **No recurring gap.** No missing feature or confusing behaviour is reported
   by two or more of those agents.

Earlier rounds use one agent per task and exist to find what to fix.

Each task folder has `ref.py`, the Python reference that also generates the
tests (`python3 ref.py gen tests`). Results are in [RESULTS.md](RESULTS.md).
