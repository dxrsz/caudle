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
any touch of one stopping the program (`TERN_RC_CHECK=1`).

Quiver makes 29.8 million blocks on its script; 1.6 million are never
freed, which is the graph still held when the program ends. Depot frees all
21.8 million of its.

An intermediate step, keeping results and small enum values out of the heap
under the collector (2.00 s to 1.69 s), was taken out again when counting
went in, and has not been redone on top of it.
