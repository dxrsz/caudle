# A wide change in a larger codebase

The other tasks here are small programs written from nothing. This one asks
what the design is for: a change that touches a large part of an existing
codebase.

`gen.py` writes the same pricing system as Caudle definitions, as a Rust crate
(one module per rule) and as a Python reference: 60 pricing rules over shared
helpers, 375 definitions, about 2,000 lines. It also writes the system with
the change already made, which is how the task is known to be fair, and
hidden tests from that. `TASK.md` is what a model is given.

The change: an order gains a rounding mode, and every percentage worked out
while pricing it must round that way. `percent` is called by two other shared
helpers and by most rules, some twice, some never. Made by passing the mode
down, it alters about 160 of the 375 definitions.

    python3 gen.py OUT 60 7
    for i in OUT/tests/*.in; do python3 OUT/after/ref.py < $i > ${i%.in}.out; done
    python3 OUT/after/ref.py < OUT/sample.in > OUT/sample.out
    sh kit.sh OUT KITS                      # work directories for four runs
    sh grade.sh OUT KITS/caudle-1/caudle --db KITS/caudle-1/work.db run

`gen_large.py` is the same system at ten times the size (600 rules in twelve
families, 3,687 definitions), in scopes for Caudle and nested modules for Rust,
with some percentages worked out outside the shared helper. `TASK_LARGE.md`
and `kit_large.sh` go with it; they are used the same way.

Results are in `results.tsv` and `results_large.tsv` and discussed in
`../RESULTS.md`.
