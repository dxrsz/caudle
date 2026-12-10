# What memory management costs Quiver

A measurement, not a new implementation: the C that `caudle build` generates
for the finished Caudle Quiver (`cache/release.c`) is patched to model other
ways of managing memory, and each variant runs the speed ticket
(`speed.txt`: 20,000 nodes, 100,000 relationships). All print the same
output. Best of five runs, one machine.

| Variant | Time | What it models |
|---|---|---|
| Caudle as built | 2.10 s | the collector as it is |
| Collector never runs | 0.95-1.17 s | `malloc` for every block, nothing freed |
| Bump allocation, nothing freed | 0.61 s | memory management at no cost (the ceiling) |
| Owned containers | 0.91-0.99 s | structs, enums, tuples and results held inline; every list, map and text allocated and freed singly (18.0 million pairs) |
| Owned containers, flat | 0.81 s | as above, with a list's or map's header inline in its owner and a map's two arrays as one (11.2 million pairs) |
| Rust Quiver | 0.65 s | 6.1 million allocator calls |

The program allocates 29.8 million blocks (1,986 MB) and has 2.3 million
(128 MB) live at the end. 11.8 million are struct-like (`tr_alloc`), the
rest lists, maps and text. By the function that made them, the largest are
`matcher::copy_row` (17% of bytes), `eval::expr` (17%), `matcher::step`
(9%) and `matcher::all` (8%).

Limits: the "owned" variants pair each container allocation with a real
`malloc` and `free` of the same size (freed 1 or 4,096 allocations later)
and still take the program's own storage from the bump allocator, so they
measure the cost of the allocator calls and nothing else. They do not model
copies that value semantics would add where the program shares today, nor
the copies it would remove (`copy_row` exists because rows are shared).
Inline structs are modelled as free.

- `patch.py`: writes `base.c`, `nogc.c`, `bump.c` from `caudle.db/cache/release.c`.
- `owned.py N`: the owned-containers variant, freeing N allocations later.
- `site.py`, `top.py`: allocations by the Caudle function that made them.
- `cnt.c`: counts the allocator calls of any program (macOS interposer).

Build each with the flags `caudle build` uses, linking the Rust glue library
from `caudle.db/cache/` (Quiver has two `rust fn`s).

These numbers are from before release builds kept results and small enum
values out of the heap; see `../../RESULTS.md` for the figures after.

