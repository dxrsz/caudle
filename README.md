# Caudle

A programming language designed for a model to write, not a person.

Languages are shaped by their authors' limits. People need files to find
their way around, editors to change text, a build step they run when they
remember to, and a test suite they run when they can afford to wait. A model
has none of those limits and different ones: it pays for every token it
reads, it cannot see a screen, it edits by sending text, and it works best
when each step tells it at once whether the step was right.

Caudle starts from those. A program is a database of definitions, changed
through a command-line API in which every write is checked, stored
atomically and followed by exactly the tests it could have affected.

![The model sends definitions; caudle checks, stores and tests them in one step](docs/img/overview.svg)

| A language for people assumes | Caudle, for a model |
|---|---|
| Code lives in files the author navigates | [A database of definitions, addressed by name](#1-a-database-of-definitions-not-files) |
| The author edits text, then finds out later whether it compiles | [The tool is an API; a write that does not check changes nothing](#2-the-tool-is-the-api-and-every-write-is-atomic) |
| Tests run when the author asks | [Every write reruns exactly the tests it affects](#3-tests-rerun-themselves) |
| Choose: a fast edit loop or fast code | [Interpreted and compiled, mixed per definition](#4-interpreted-and-compiled-per-definition) |
| One source text serves writer, reader and compiler | [One stored definition, three renderings](#5-one-definition-three-renderings) |
| Aliasing, managed by discipline, a collector or a borrow checker | [Every value is its own](#6-every-value-is-its-own) |
| Wide changes are made by hand or with editor refactorings | [Wide changes are commands](#7-wide-changes-are-commands) |
| Documentation is written for people to learn from | [A 25 KB reference and errors that state the fix](#8-a-reference-and-errors-written-for-the-reader) |

[SPEC.md](SPEC.md) is the reference a model is handed. [eval/](eval/README.md)
measures whether any of this pays off, including where it does not.

## An example: Glyphfall

[examples/typer.cdl](examples/typer.cdl) is a typing game in about 1,100 lines
of Caudle: words fall on a town at night and are typed away.
**[Play it in your browser](https://dxrsz.github.io/caudle/)**.

![Glyphfall](examples/typer.png)

- The rules (aiming by first letter, combo and multiplier, levels, lives) are
  plain functions on a `Game` struct, with a dozen tests that run without a
  window, one of them a perfect player playing for a minute.
- `draw` turns a game into a list of shapes: the bitmap font, sparks, beams,
  rings, screen shake and flashes are all decided in Caudle. A window
  (through the Rust crate `minifb`) or a browser canvas only fills in pixels.
- The same file runs natively and, compiled to WebAssembly, in a page
  ([examples/typer-web](examples/typer-web)): 230 KB, no JavaScript
  libraries.

```
caudle --db typer.db put examples/typer.cdl      # checks it and runs its tests
caudle --db typer.db run                         # return to start, then type
CAUDLE_AUTOPLAY=9 caudle --db typer.db run       # watch it play itself
sh examples/typer-web/build.sh                   # the page, in examples/typer-web/site
```

## 1. A database of definitions, not files

![Files against a database of definitions](docs/img/database.svg)

There are no source files. Each function, struct, enum, constant and test is
one entry, and a larger program is organised by **scopes** in the names
themselves: `money::rules::total`.

- A model never decides which file something goes in, never maintains
  imports, and never rewrites part of a file by line number or by matching
  text. It names a definition and sends its replacement.
- A name in a body means the nearest definition of that name: same scope,
  then each enclosing scope, then the top level. Helpers are used by plain
  name.
- What a name means is settled when the definition is written, and stored by
  id. Adding a nearer definition later does not change stored code, and a
  rename rewrites one entry however many others use it.
- A definition's interface is exactly its written signature. Nothing is
  inferred across definitions, so editing a body can never break another
  definition.

```
$ caudle index
struct Order { qty: int, price: int }
fn main()
money::    (5 definitions)
  fn percent(total: int, p: int) -> int
  fn show(cents: int) -> text    // Cents as text.
  rules::    (3 definitions)
    struct Rate { pct: int }
    fn total(o: Order, r: Rate) -> int
```

Past 300 definitions `caudle index` prints an outline to descend through: a
generated system of 3,687 definitions comes out as 114 lines.

## 2. The tool is the API, and every write is atomic

A model does not open, search and patch text. It calls the tool:

| To | Command |
|---|---|
| see what exists | `caudle index [SCOPE]`, `caudle ls` |
| read a definition, ready to edit | `caudle show NAME` |
| search by name, signature, body text, direct use or reach | `caudle find --name / --sig / --text / --uses / --reaches` |
| add or replace definitions | `caudle put` |
| rename, move a scope | `caudle mv` |
| change a signature or struct everywhere | `caudle add-param`, `rm-param`, `add-field`, `rm-field` |
| the same text edit in many definitions | `caudle replace OLD NEW` |
| run, build | `caudle run`, `caudle build -o FILE` |

![What happens on a put](docs/img/write.svg)

- **The database always type-checks.** A write is checked first and applied
  only if every definition still checks. If not, nothing changes and every
  error is listed at once. There is no half-edited state for a model to lose
  track of.
- **Only what could break is checked.** A body edit checks one definition. A
  changed signature or struct rechecks its users, which must be fixed in the
  same write.
- **A write is durable or absent.** It is committed by renaming a journal
  file; a process killed midway is finished by the next command.
- **The stored text must read back.** A write is refused unless what is about
  to be stored parses, checks and prints as the same definition.

On a generated database of 2,002 definitions, a body edit takes 22 ms.

## 3. Tests rerun themselves

A test is a definition: `test name { expect f(2) == 4 }`. There is no test
command to remember, because every write ends by saying where the tests
stand:

```
$ caudle put fix.cdl
ok  fn label(o: Order) -> text (replaced, interface unchanged)
tests: 3 unaffected, 2 rerun in 0 ms: 2 pass
```

![Only the tests that reach the edited definition are rerun](docs/img/tests.svg)

- When a test passes, the definitions it actually called are recorded. A
  later write reruns it only if one of those changed, or a type or context
  they use.
- That is sound because a Caudle program has no state a definition does not
  declare: no globals, no shared mutable objects. (The exception is Rust
  reached through `rust fn`, for which `caudle test --all` exists.)
- Results are keyed by a hash of what they depend on, so undoing a change
  gives the old results back without running anything.
- Each test runs interpreted in its own process: nothing is built first, and
  a fault or endless loop stops that test only.

On the 3,687-definition system with 600 tests, against the same tests as
`#[test]` functions in a Rust version of it:

| After | Caudle: the write and its report | Rust: `cargo test` |
|---|---|---|
| changing one rule's function | 0.03 s (1 test rerun) | 0.63 s (600 run) |
| changing `percent`, which most rules reach | 0.51 s (488 rerun) | 0.62 s |
| putting that change back | 0.02 s (none rerun) | 0.62 s |
| changing something no test runs | 0.02 s (none rerun) | 0.63 s |

## 4. Interpreted and compiled, per definition

![An edited definition runs interpreted among native ones](docs/img/run.svg)

A model iterates in many small steps, so the time from edit to result
matters more than it does for a person, and it should not cost run-time
speed.

- After an edit, `caudle run` runs the edited definition in an interpreter
  and everything else as native code. Calls go through a table indexed by
  definition id; an empty entry means "interpreted".
- A background step then compiles the edit: each function is its own object
  file, cached under a key made of its text and the interfaces it uses.
- `caudle build` compiles the whole program through optimised C. On a compute
  benchmark it runs within 10% of the same program hand-written in C.
- Every operation with a tricky edge exists once, in a runtime shared by all
  modes. The tests run every program interpreted, compiled, half and half
  both ways round and as a release build, and require identical output,
  faults and exit codes.

## 5. One definition, three renderings

![Short form, stored form and reading view](docs/img/renderings.svg)

A person's language has one text that must serve the writer, the reader and
the compiler. Caudle separates them.

- **Short form** (`caudle show`): what a model reads and writes. Short,
  because the model pays per token.
- **Stored form** (`caudle show --stored`): every binding typed and every
  built-in operation named (`@text_concat`, `@int_to_text`). A definition
  that shadows a built-in later cannot change what stored code means.
- **Reading view** (`caudle view`): a Python-like rendering for the person
  reviewing the work. Output only.

Formatting is not the author's job either: whatever layout a model submits,
`show` prints one canonical form back.

## 6. Every value is its own

![Shared objects against values that are their own](docs/img/values.svg)

A list, map or struct given another name, passed or stored is a separate
value. Nothing changes behind a name.

- **A call's effects are in its signature.** A function changes its caller's
  value only through a parameter it declares `mut`. A model reading a call
  does not have to work out what else might have been changed.
- **No collector and no borrow checker.** A value cannot come to hold
  itself, so reference counting frees everything, with no pauses, and there
  are no lifetimes to satisfy.
- **Copies are free until changed.** Another name for a list is the same
  block with its count raised; it is copied only when changed while shared,
  and changed in place otherwise.
- **Threads without locks, and without paying for them.** `par_map(xs, f)`
  runs `f` over a list on every core. Because no task can change a value
  another holds, there is nothing to lock and nothing to mark `Send` or
  `Sync`. Only the blocks handed to the tasks are counted atomically (they
  are flagged when shared, as Koka does); everything else keeps the plain
  count, so single-threaded code runs as it did. The program prints and
  faults exactly as if the tasks had run in order.
- **Tasks and channels on the same footing.** `task::spawn(|| work(x))`
  starts a thread and `chan::send` / `chan::recv` pass values between them.
  What crosses is shared, never copied, and still cannot be changed by one
  task under another, so a server with a task per connection needs no locks
  either. `net::`, `http::`, `fs::` and `proc::` are built on this.
- **Interfaces without a second kind of thing.** `fn largest[T](xs: list[T])
  -> T where compare: fn(T, T) -> int` says what `T` must come with. A call
  leaves it out and the function is found by name beside the type
  (`geo::compare` for `geo::Point`); the call can also give it, so one type
  can be ordered two ways. In the database the call is stored with the
  function it found, so a rename or a changed signature reaches every use.
- There is no null (`option[T]`), no exceptions (`result[T]` and `?`), and
  no shadowing.

## 7. Wide changes are commands

![add-param threads a parameter through every chain of callers](docs/img/addparam.svg)

With no globals, a value needed deep in a program has to get there. In
testing, every model given a free hand avoided threading one through
hundreds of functions by hand. So the tool does it.

- **`caudle add-param`** adds a parameter and walks up every chain of
  callers, passing the value where a function has it and adding the
  parameter where it does not. `add-field`, `rm-field` and `rm-param` do the
  same for structs and removals.
- **Contexts.** `context zone: text = "UTC"` declares a value code reads
  without being passed it; `with zone = req.zone { ... }` sets it for
  everything the block calls. Unlike a global it is a definition: its
  readers are known, and changing it rechecks them.
- **`caudle replace OLD NEW`** makes the same text edit in every definition
  that has it, as one checked write.

## 8. A reference and errors written for the reader

- [SPEC.md](SPEC.md) is 25 KB: one statement per fact, no tutorial. A model
  that has never seen Caudle reads it once and writes working programs.
  Cutting it from 81 KB took a quarter off the time and tokens of small
  tasks with no loss of correctness. Edge cases are in
  `caudle help reference`, read only when needed.
- An error says what to write instead:

  ```
  error in fn `main`: line 3: `+` cannot be applied to text and int; make the other side text first: `"n = " + str(n)`
  error in fn `main`: line 4: `xs` was declared with `let`, so it never changes; declare it with `var`
  ```

- The standard library (`map`, `filter`, `group_by`, `sorted_by`, json, csv,
  dates, ...) is ordinary Caudle in the scope `std`, so `caudle show
  std::NAME` answers any question about it.
- A definition can be a `rust fn` whose body is Rust, with crates from
  crates.io, for anything the language lacks. See [Rust interop](#rust-interop).

## Watching it work

```
caudle watch
```

serves a page on this machine that shows the database as a model works on
it: the scopes as a tree, each definition in all three renderings, what it
uses and what uses it, which tests ran it and how each test stands, and the
commands as they are run. With "follow changes" on, the page jumps to each
definition as it is written and marks the lines that changed. It reads the
database and writes nothing.

## Does it pay off?

Measured with Claude Opus agents that had never seen Caudle, given only the
binary and SPEC.md. Details and every unfavourable result are in
[eval/RESULTS.md](eval/RESULTS.md).

- **Small tasks: no.** On two tasks of about 200 lines, all three languages
  passed every hidden test; Caudle took about 74 s against Rust's 56 and
  Python's 54. A short task is the worst case: the model must first read
  the reference, and a test suite that takes a second leaves nothing for
  incremental testing to save.
- **One wide change in a large codebase: level.** With `add-param` and
  contexts, Caudle matched Rust on a change through a 3,687-definition
  system, apart from the cost of reading the reference.
- **A long job: yes, against Rust.** One agent per language built the same
  product, [Depot](eval/depot/README.md), through 72 ordered tickets to
  about 12,000 lines: Caudle 66 minutes, Rust 94, Python 61, with Caudle and
  Rust equally correct. The gap to Rust widened as the program grew, from
  19% over the first quarter of the tickets to 44% over the last. A second
  product, [Quiver](eval/quiver/README.md), gave Caudle 53 minutes, Rust 64,
  Python 53. A later Caudle re-run of each took 70 and 63 minutes, so Quiver
  is within noise of Rust. One run per language each time.

## Try it

Needs `cargo` and a C compiler (`cc`). Tested on macOS arm64 only.

```
cargo build --release
alias caudle=$PWD/target/release/caudle

caudle put examples/shop.cdl      # load definitions; creates ./caudle.db
caudle index                     # signatures: what a model reads instead of files
caudle run --stats               # everything interpreted the first time
caudle run --stats               # everything compiled (the first run compiled it in the background)

# edit one body: checked alone, runs at once, the rest stays native
printf 'fn discount(cents: int) -> int {\n  return cents / 4\n}\n' | caudle put
caudle run --stats

caudle show money                # the definition, ready to edit and put back
caudle show --stored money       # the explicit form the database keeps
caudle view money                # the reading view
caudle mv line_cents line_price  # rename everywhere; nothing is recompiled
caudle build -o shop && ./shop
```

Tests: `tests/run.sh` runs every test program in every mode and kills writes
midway to check recovery. `tests/rust.sh` covers Rust interop (needs the
network once), `tests/tracker.sh` the web application below, `tests/wasm.sh`
and `tests/web.sh` the browser builds. `tests/parity.sh` checks that no
feature is left to one way of running: a lint over every feature, and random
programs run every way. GitHub Actions runs all of them.

## Rust interop

```
crate regex = "1"

rust type Regex = regex::Regex

rust fn compile(pattern: text) -> Regex {
    regex::Regex::new(pattern)
}

rust fn find_all(re: Regex, s: text) -> list[text] {
    re.find_iter(s).map(|m| m.as_str()).collect::<Vec<_>>()
}

rust fn replace_all(re: Regex, s: text, with: text) -> text = regex::Regex::replace_all
```

The approach follows [Crubit](https://github.com/google/crubit) in one
respect: nobody writes FFI by hand, and the compiler is the judge of whether a
binding is right. It differs in how much is automatic. Crubit reads a whole
library's API and generates bindings for it. Caudle generates the binding for
each function you name, from the signature you give it:

- For every `rust fn`, Caudle writes an `extern "C"` wrapper that converts the
  arguments to Rust types, runs the body, and converts the result back.
  Conversion is by trait, so `rustc` rejects a body whose result cannot become
  the declared Caudle type.
- `Err` and panics become Caudle faults, with the Caudle source line attached.
- A `rust type` is a leaked `Box` that Caudle holds as a pointer. Passing one
  value twice to the same call is refused at run time, because the body would
  get two `&mut` to it.
- All Rust definitions and crates go into one generated Cargo project. It is
  built when a Rust definition is written, so a Rust compile error refuses the
  write, and editing Caudle code never rebuilds it.
- The built library exports the same calling convention as compiled Caudle
  functions, so the interpreter, development code and release builds call it
  the same way. Release builds link it statically.

Rust can call back into Caudle. A `rust fn` may take a Caudle function as a
parameter and gets a Rust closure for it, so Rust code that owns a loop can
drive a Caudle program. Caudle values Rust has no type for (structs, enums, maps)
cross as opaque `caudle::Any` values that Rust can hold and hand back, which is
how a callback gets its state.

- A function value is its definition id. Calling one goes through the same
  table that lets compiled and interpreted definitions call each other, so a
  callback may land in compiled or interpreted code.
- A Rust value lent to a `rust fn` cannot be used again until that call
  returns. Otherwise a callback could reach the same value while its caller
  holds `&mut` to it. This is checked at run time and is a fault.
- Callbacks from another thread are refused: the runtime is single-threaded.

What it does not do: bind a crate's API without you naming the functions,
or give Rust a view inside Caudle structs.

### A game

[examples/breakout.cdl](examples/breakout.cdl) is Breakout in about 300 lines of
Caudle, drawn through the Rust crate `minifb`. Eight short `rust fn`s open a
window, fill rectangles, show a frame and read keys; state, physics,
collisions, scoring and drawing are Caudle, using structs, an enum, floats and
tuples.

![Breakout](examples/breakout.png)

```
caudle --db breakout.db put examples/breakout.cdl
caudle --db breakout.db run                        # arrows or A/D, space, escape
caudle --db breakout.db build -o breakout && ./breakout
CAUDLE_AUTOPLAY=1 ./breakout                       # watch it play itself
```

Here Caudle owns the game loop and calls Rust each frame. On macOS a window must
be created on the first thread, so `caudle run` runs the program there.

### A web application

[examples/tracker.cdl](examples/tracker.cdl) is an issue tracker served over
HTTP, about 480 lines, on the Rust crate `tiny_http`. Here Rust owns the
control flow: `serve` runs the accept loop and calls the Caudle function
`handle` for each request, and `each_line` reads the log file and calls
`replay` for each line. Routing, validation, state, the storage format, JSON
and HTML are Caudle, using enums with `match`, `result` with `?`, maps, tuples
and `sort_by`.

```
caudle --db tracker.db put examples/tracker.cdl
caudle --db tracker.db run &
curl -d 'title=First+issue&labels=bug' localhost:8087/issues
curl 'localhost:8087/issues?status=all'
curl -X POST localhost:8087/shutdown
```

`tests/tracker.sh` starts it interpreted, compiled and as a release
executable, sends each the same 29 requests with `curl`, restarts it to check
the log replays, and requires identical responses.

### The same Caudle in the browser

[examples/tracker-web](examples/tracker-web) is a front-end for the tracker
written with [Leptos](https://leptos.dev), a Rust framework that runs in the
browser as WebAssembly. The page does not reimplement the server's rules. It
calls them: six functions from the tracker's database are compiled to
WebAssembly and linked into the Leptos app.

| Caudle function | On the server | In the page |
|---|---|---|
| `check_title`, `check_comment` | reject a bad request | show the same message as you type |
| `normalize_labels` | decide what is stored | preview what will be stored |
| `matches` | filter `GET /issues` | filter the list on every keystroke, with no request |
| `rank_labels` | build `/stats` | the label buttons and their counts |
| `form_body` | (its `url_encode` writes the log) | encode what is posted |

![The tracker front-end](examples/tracker-web/screenshot.jpg)

```
caudle --db tracker.db put examples/tracker.cdl
examples/tracker-web/build.sh tracker.db     # caudle build --wasm, then trunk
caudle --db tracker.db run                     # then open http://127.0.0.1:8087/app/
```

`caudle build --wasm DIR NAME...` takes the named functions and everything they
use, and writes a WebAssembly object and a Rust file of typed bindings, so the
Leptos code calls `shared::check_title(title.get())` and gets a
`Result<String, String>`.

- It goes through the same C the release build uses, compiled for `wasm32`.
  The browser has no C library, so a 200-line shim supplies the dozen
  functions the runtime needs; memory, output and float formatting come from
  Rust.
- Each call into Caudle runs in an arena that is emptied when the call returns,
  after the result has been copied into Rust values. So only data crosses
  (numbers, text, lists, tuples, results), and a page left open does not grow.
- A function that reaches a `rust fn` is refused, with the reason: the
  server's Rust is not part of a browser build.
- The UI itself is Rust. Leptos views are a Rust macro, and Caudle does not
  write them; it supplies the logic behind them.

#### Changing the logic of an open page

Built with `--hot`, the page carries Caudle's parser, checker and interpreter
and fetches the definitions as text. `caudle put` rewrites that text, the page
notices within a second, and loads the new definitions into itself. It is not
rebuilt and does not reload, so what has been typed stays typed.

```
examples/tracker-web/build.sh tracker.db --hot
caudle --db tracker.db run            # open http://127.0.0.1:8087/app/ and type a title
caudle --db tracker.db show check_title > t.cdl   # edit a rule in t.cdl, then:
caudle --db tracker.db put t.cdl       # the open page now applies the new rule
```

![After a put, with the typed text still in place](examples/tracker-web/hot-reload.jpg)

- `caudle bundle -o FILE NAME...` registers a file that holds the definitions
  of the named functions and everything they use. Every `put`, `rm` and `mv`
  rewrites it.
- `caudle build --wasm` writes both flavours with the same Rust interface, so
  the Leptos code is identical and a Cargo feature picks one. Interpreted,
  only the runtime is compiled; the page links the `caudle` library.
- The bindings record the signatures they were generated for. If a function
  the page calls is missing or has changed shape, the new definitions are
  refused, the old ones keep running, and the page says to rebuild.
- All definitions are interpreted in this mode. Mixing compiled and
  interpreted definitions, as the native tool does, is not attempted in the
  browser.
- The interpreter adds about 320 KB to the page, and the tracker's server
  keeps its own definitions until it is restarted: only the page is live.

`tests/wasm.sh` runs a set of Caudle functions as WebAssembly under Node both
ways, compiled and interpreted, requires them to agree, then swaps
definitions in the running interpreted module and checks a reshaped function
is refused. `tests/web.sh` builds the front-end both ways and checks the
server hands it out.

## Measurements

One machine (Apple Silicon, clang 21), one run each unless noted.

A generated database of 2,001 functions and one struct (20,005 lines as text):

| Step | Time |
|---|---|
| Load all 2,002 definitions (`put`) | 175 ms |
| Compile everything from nothing (`warm`) | 3.0 s |
| Edit one function body: `put` (1 of 2,002 definitions checked) | 22 ms |
| Run straight after that edit (2,000 native, 1 interpreted) | 13 ms |
| Background compile of the edit (compile 24 ms, relink and load 167 ms) | 197 ms |
| Rename a function | 17 ms, nothing recompiled |
| Optimised executable (`build`) | 2.3 s |

A compute benchmark (`examples/bench.cdl`: sieve to 5,000,000, longest Collatz
chain under 1,000,000, 10 queens), best of 3:

| | Time |
|---|---|
| Caudle, interpreted | 3.81 s |
| Caudle, development compiled | 0.35 s |
| Caudle, `build` | 0.12 s |
| The same program hand-written in C, `-O2` | 0.11 s |
| The same program in Python 3 (measured on an earlier build) | 6.13 s |

Rust: the first `put` of `examples/rust.cdl` took about 3 s with the `regex`
crate already downloaded; a `put` of Rust functions with no crates took 0.3 s.

## How it works

| Part | File |
|---|---|
| Parser and syntax tree | `src/syntax.rs` |
| Checking and expansion to the stored form | `src/check.rs` |
| Stored form, short form and reading view | `src/print.rs` |
| Database, write rules, journal, rename, compiled-code keys | `src/db.rs` |
| Interpreter | `src/interp.rs` |
| C generation (development and release) | `src/cgen.rs` |
| Calling `cc`, loading libraries | `src/native.rs` |
| WebAssembly builds and their Rust bindings | `src/wasm.rs`, `src/wasm_libc.c` |
| The interpreter embedded in a page | `src/embed.rs` |
| Rust glue generation and Cargo | `src/rust.rs` |
| Runtime, shared by all ways of running | `src/rt.c` |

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
  tricky edge (division, bounds checks, lists, maps, text, faults) exists
  once, in `rt.c`. Generated C gives each intermediate value its own temporary
  so the evaluation order matches the interpreter.
- The stored form marks built-in operations with `@`. A definition may share
  a name with a built-in, and code stored before it existed keeps its meaning.

## Storage

```
caudle.db/
  defs/<id>.cdl   one definition per file: the source of truth, plain text for git
  index          id, hash, dependencies and signature per definition (derived)
  lock           OS file lock: shared while reading, exclusive while writing
  journal        present only while a write is being applied
  log            one line per command: time, command, outcome
  cache/         generated C, object files, libraries, the Rust project (derived)
```

- A write is put in full into `journal.tmp`, flushed, and renamed to
  `journal`. That rename is the commit. The files are then updated and the
  journal removed. If the process dies in between, the next command of any
  kind finishes the write.
- The lock is an OS lock, so a writer that dies cannot leave it held.
- Commands read the index and open a definition's file only when they need
  its body.
- Inside a file, another definition is referred to by id (`#f12`, `#T7`),
  not by name, and a first line lists those ids. Names are put back when a
  definition is shown. A rename therefore rewrites one file, the renamed
  definition's, however many others use it; the cost is that `defs/` is
  harder to read directly and in a git diff than `caudle show`.
- A write is refused unless the text about to be stored reads back as the
  same definition: parsed, checked and printed again, it must come out
  identical. A printer bug then stops one write instead of leaving a
  database that cannot be opened.
- Commit `defs/` to git. `index` and `cache/` can be ignored; after `defs/`
  changes underneath the tool (a checkout or merge), run `caudle reindex` and
  `caudle check`.

## Memory

Every block counts the references to it and is freed when the last one goes.
There is no collector, and nothing pauses.

- Caudle values are untagged 64-bit words, so the runtime cannot tell a
  reference from a number. Each block records which of its words are
  references instead, set from the types by whatever made it: a mask for a
  struct, tuple or enum value, and a flag for a list's items and a map's
  keys and values.
- One rule holds in the runtime, in compiled code and in the interpreter: a
  function borrows its arguments and owns what it returns. A list, map or
  struct that keeps a value takes a reference of its own.
- A function owns its locals and drops them at its one exit. Reading a local
  to pass it on costs nothing; only keeping a value does.
- The text of a literal is never counted or freed.
- A `rust fn` is lent its arguments for the length of the call. A
  `caudle::Any` takes a reference that is never given back, because Rust may
  store it anywhere.
- `CAUDLE_RC_STATS=1` reports at exit how many blocks were made and how many
  were never freed. `CAUDLE_RC_CHECK=1` never reuses a freed block and stops
  the program if one is touched again; the tests run every mode under it.
- Counting frees everything, because values are their own (see SPEC.md,
  "Values, and changing them"): a value cannot come to hold itself, so there
  is no ring of references for counting to miss.
- Sharing is what makes a copy cheap. Another name for a list is the same
  block with its count raised; the block is copied when it is changed while
  the count is above one, and changed where it is otherwise. Compiled code
  and the interpreter reach what they change through the address of the
  word that holds it, making each block on the way their own first. A `mut`
  parameter is such an address.

Compiled code allocates as little as it can around that:

- A release build keeps a `result`, and a value of an enum whose variants
  have at most one field, out of the heap while it is in a local, a
  parameter or a function's result. It becomes a block only when stored in
  a list, map, struct or another value.
- A list's first 16 items and a map's first 8 entries are in its own block.
  A map that small is searched in order, with no table.
- A local is dropped where the block that declared it ends, so a large
  function pays only for the locals of the path it took. Returning a local
  hands it back with no count changed.

The two large programs built for the evaluation, unchanged, on their speed
scripts (one machine, best of five; the Rust versions are what an agent
wrote for the same tickets, built with `cargo build --release`):

| | Collector | Counting | With the above | Rust |
|---|---|---|---|---|
| Depot, 20,000 orders | 1.06 s | 0.34 s | 0.25 s, 168 MB | 0.34 s, 121 MB |
| Quiver, 100,000 relationships | 2.00 s, 850 MB | 1.0 s | 0.44 s, 194 MB | 0.55 s, 322 MB |

Those figures are from before values became their own. Ported to that, the
same two programs take 0.30 s and 168 MB, and 0.44 s and 172 MB (see
`eval/RESULTS.md`).

## Limits

- Recursion depth differs between ways of running. Each reports running out
  of stack as a fault, but a program that just fits in one may not in another,
  and interpreted code in a browser stops at 700 calls.
- A struct has at most 64 fields, since each block's record of its
  references is one word.
- Changing a value that something else still shares copies it, one level.
  Taking a large list out of a struct into a `var`, changing it and putting
  it back therefore copies the list; changing it by its path
  (`push(book.pages, p)`) does not.
- `rust type` values are never freed, nor is any Caudle value handed to Rust as
  `caudle::Any`.
- Threads (`par_map`, `task::`) run at once in a program made by `caudle
  build` that links no Rust (and under `caudle run --built`). Under `caudle
  run` and in tests, tasks take turns: one runs until it waits.
  In the browser `par_map` runs in order and starting a task is a fault. A fault in
  any task ends the program; there is no async and no way to stop a task.
- No TLS: `http::` reaches `https://` through the system `curl`. No file
  seek, truncate or fsync, so `kv::` keeps its values in memory and survives
  a killed process but not necessarily a power cut. Sockets and threads are
  tested on macOS only.
- Tests are interpreted and each runs in its own process: quick to start,
  slower than compiled code for heavy computation. A test that reaches the
  outside world through Rust can be skipped when it should not be.
- Floats and big integers are stored as calls into the runtime. In release
  builds the C compiler inlines them; in development builds each operation is
  a call.
- In the browser, Caudle cannot call Rust or keep values between calls, and a
  fault stops the page's WebAssembly call with no recovery.
- Functions are values: named ones, and ones written in place (`|x| x + n`),
  which copy in the variables they use and cannot change them. A function
  held in a struct field or list is called where it is (`ops[name](x)`). It is not yet a systems language; it shows the tooling shape
  around a small one.
- Comments inside a body are kept, but a comment at the end of a line of code
  moves to the line above it, and comments inside a struct, an enum or a
  list set out over several lines are dropped.
- The reading view is output only.
- Development-compiled code was about 3x slower than the release build on the
  benchmark above (indirect calls, a location store per statement, no inlining
  across definitions). Release builds do not report where a fault happened.
- Changing a widely used struct recompiles every function that uses it.
- A write that touches Rust holds the database lock while Cargo runs.
- The interface is a command-line tool, not a server. Background compiles are
  not locked against each other; the last one to finish wins.
- The Linux paths are written but untested.
