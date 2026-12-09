# Tern

An MVP of a language built for a model to write and a machine to rebuild
quickly, rather than for a person to organise in files.

- **No source files.** A program is a database of definitions. A model changes
  it with `tern put`, addressed by definition name.
- **The database always type-checks.** A write is checked first and applied
  only if every definition still checks. There is no broken intermediate state.
- **A definition's interface is exactly its written signature.** Nothing is
  inferred across definitions, so editing a body rechecks and recompiles that
  one definition and nothing else.
- **Three renderings.** The model writes a short form. The database stores an
  explicit form (every binding typed, every overloaded operation named). A
  person reads a Python-like view with those details removed.
- **Interpreted and compiled, mixed per definition.** After an edit, `tern run`
  runs the edited definition in an interpreter and everything else as native
  code. A background step then compiles the edit. `tern build` makes an
  optimised executable.

The language itself is deliberately small (ints, bools, text, lists, structs,
functions). See [SPEC.md](SPEC.md) for the language and the commands.

## Try it

Needs `cargo` and a C compiler (`cc`). Tested on macOS arm64 only.

```
cargo build --release
alias tern=$PWD/target/release/tern

tern put examples/shop.tn      # load definitions; creates ./tern.db
tern ls                        # signatures: what a model reads instead of files
tern run --stats               # everything interpreted the first time
tern run --stats               # everything compiled (the first run compiled it in the background)

# edit one body: checked alone, runs at once, the rest stays native
printf 'fn discount(cents: int) -> int {\n  return cents / 4\n}\n' | tern put
tern run --stats

tern show money                # the stored form
tern view money                # the reading view
tern mv line_cents line_price  # rename everywhere; nothing is recompiled
tern build -o shop && ./shop
```

`tests/run.sh` runs every test program fully interpreted, fully compiled, half
and half both ways round, and as a release executable, and requires identical
output, faults and exit codes.

## What the stored form and the reading view look like

A model submits:

```
fn money(cents: int) -> text {
  let c = cents % 100
  var pad = ""
  if c < 10 { pad = "0" }
  return "$" + str(cents / 100) + "." + pad + str(c)
}
```

`tern show money` (stored):

```
fn money(cents: int) -> text {
  let c: int = cents % 100
  var pad: text = ""
  if c < 10 {
    pad = "0"
  }
  return text_concat(text_concat(text_concat(text_concat("$", int_to_text(cents / 100)), "."), pad), int_to_text(c))
}
```

`tern view money` (for people):

```
def money(cents: int) -> str:
    c = cents % 100
    pad = ""
    if c < 10:
        pad = "0"
    return "$" + str(cents // 100) + "." + pad + str(c)
```

## Measurements

One machine (Apple Silicon, clang 21), one run each unless noted.

A generated database of 2,001 functions and one struct (20,005 lines as text):

| Step | Time |
|---|---|
| Load all 2,002 definitions (`put`) | 167 ms |
| Compile everything from nothing (`warm`) | 3.0 s |
| Edit one function body: `put` (1 of 2,002 definitions checked) | 19 ms |
| Run straight after that edit (2,000 native, 1 interpreted) | 12 ms |
| Background compile of the edit (compile 26 ms, relink and load 166 ms) | 199 ms |
| Add a field to a struct that every function uses, then `warm` | 2.7 s |
| Rename a function | 53 ms, nothing recompiled |
| Optimised executable (`build`) | 2.3 s |

A compute benchmark (`examples/bench.tn`: sieve to 5,000,000, longest Collatz
chain under 1,000,000, 10 queens), best of 3:

| | Time |
|---|---|
| Tern, interpreted | 3.79 s |
| Tern, development compiled | 0.35 s |
| Tern, `build` | 0.12 s |
| The same program hand-written in C, `-O2` | 0.10 s |
| The same program in Python 3 | 6.13 s |

## How it works

| Part | File |
|---|---|
| Parser and syntax tree | `src/syntax.rs` |
| Checking and expansion to the stored form | `src/check.rs` |
| Stored form and reading view | `src/print.rs` |
| Database, write rules, rename, compiled-code keys | `src/db.rs` |
| Interpreter | `src/interp.rs` |
| C generation (development and release) | `src/cgen.rs` |
| Calling `cc`, loading libraries | `src/native.rs` |
| Runtime, shared by all three ways of running | `src/rt.c` |

- Each function compiles to its own object file, cached under a key made from
  its own text and the interfaces it uses, with definitions named by id. So a
  body edit elsewhere, or a rename, leaves the key unchanged.
- Development code calls other definitions through a table indexed by
  definition id. A null entry means "interpreted", and the call goes back
  into the interpreter. That is what lets one edited definition run
  interpreted among native ones.
- All objects are linked into one shared library. One library, not one per
  function, because macOS spends about 75 ms checking each new library the
  first time it is loaded.
- Every value is one 64-bit word in all modes, and every operation with a
  tricky edge (division, bounds checks, lists, text, faults) exists once, in
  `rt.c`. Generated C gives each intermediate value its own temporary so the
  evaluation order matches the interpreter.

## Storage

```
tern.db/
  defs/<id>.tn   one definition per file: the source of truth, plain text for git
  index          id, hash, dependencies and signature per definition (derived)
  lock           OS file lock: shared while reading, exclusive while writing
  journal        present only while a write is being applied
  cache/         generated C, object files, the linked library (derived)
```

- A write is put in full into `journal.tmp`, flushed, and renamed to
  `journal`. That rename is the commit. The files are then updated and the
  journal removed. If the process dies in between, the next command of any
  kind finishes the write. `tests/run.sh` kills writes at each point and
  checks the result.
- The lock is an OS lock, so a writer that dies cannot leave it held.
- Commands read the index and open a definition's file only when they need
  its body. `ls`, `put` of one function and `run` take 5 to 20 ms at 2,000
  definitions.
- Commit `defs/` to git. `index` and `cache/` can be ignored; after `defs/`
  changes underneath the tool (a checkout or merge), run `tern reindex` and
  `tern check`.

## Limits of this MVP

- Memory is never freed. There is no manual memory control, no floating point,
  no maps, generics, closures, modules or concurrency. It is not yet a systems
  language; it shows the tooling shape around a small one.
- Comments inside function bodies are dropped on write. Only the comment block
  above a definition is kept.
- The reading view is output only.
- Faults do not report a line number.
- Development-compiled code was about 3x slower than the release build on the
  benchmark above (indirect calls, no inlining across definitions).
- Changing a widely used struct recompiles every function that uses it.
- The interface is a command-line tool, not a server. Background compiles are
  not locked against each other; the last one to finish wins.
- The Linux paths are written but untested.
