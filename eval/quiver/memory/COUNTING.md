# After the collector: reference counting

The collector measured in `README.md` here has been replaced by reference
counting (see "Memory" in the top-level README). The same programs,
unchanged, on the same scripts, best of five:

| | Collector | Counting | Rust |
|---|---|---|---|
| Quiver speed ticket | 2.00 s, 850 MB | 0.90-1.10 s, 228 MB | 0.60 s, 322 MB |
| Depot speed ticket | 1.06 s | 0.34 s, 183 MB | 0.37 s, 121 MB |

Both give the reference's output on every hidden example they did before
(Quiver 55 of 55, Depot 71 of 72), also with freed blocks never reused and
any touch of one stopping the program (`CAUDLE_RC_CHECK=1`).

Quiver makes 29.8 million blocks on its script; 1.6 million are never
freed, which is the graph still held when the program ends. Depot frees all
21.8 million of its.

## Allocating less

Three changes on top of counting, none to the language or the programs:

| Step | Quiver blocks made | Quiver time |
|---|---|---|
| Counting alone | 29.8 million | 0.90-1.10 s |
| Results and small enum values kept out of the heap | 22.0 million | 0.92 s |
| A small list or map is one block | 15.1 million | 0.78-0.82 s |
| Locals dropped where their block ends; a returned local handed back | 15.1 million | 0.44 s |

The last was the largest and was not about allocation: the expression
evaluator has over a hundred locals across its `match` arms, and dropped
every one of them, mostly empty, each time it returned.

| Best of five | Caudle | Rust |
|---|---|---|
| Quiver speed ticket | 0.44 s, 194 MB | 0.55 s, 322 MB |
| Depot speed ticket | 0.25 s, 168 MB | 0.34 s, 121 MB |

Both programs still give the reference's output on every hidden example
they did before (55 of 55 and 71 of 72), with and without
`CAUDLE_RC_CHECK=1`. Depot frees every block; Quiver ends with 1.1 million
unfreed, which has not been traced.

These compare two programs an agent wrote, one per language, from the same
tickets. Neither was tuned by hand, and the Rust one was built with Cargo's
default release settings, so this says the Caudle build of this program is
now faster than the Rust build of that one, not that Caudle is faster than
Rust.
