# Caudle

A small language built for a model to write and a machine to rebuild quickly,
rather than for a person to organise in files.

- **No source files.** A program is a database of definitions. A model changes
  it with `caudle put`, addressed by definition name.
- **The database always type-checks.** A write is checked first and applied
  only if every definition still checks. There is no broken intermediate state.
- **A definition's interface is exactly its written signature.** Nothing is
  inferred across definitions, so editing a body rechecks and recompiles that
  one definition and nothing else.
- **Three renderings.** The model writes a short form. The database stores an
  explicit form (every binding typed, every built-in operation named). A
  person reads a Python-like view with those details removed.
- **Every value is its own.** A list, map or struct given another name,
  passed or stored is a separate value; nothing changes behind a name. A
  function changes its caller's value only through a parameter it declares
  `mut`. So what a call can change is read off its signature, memory needs
  no collector, and no value can refer to itself.
- **A standard library in the language itself.** Functions for lists, maps
  and text (`map`, `filter`, `group_by`, `sorted_by`, ...) are ordinary
  generic Caudle definitions in the scope `std`, in every database, called by
  their plain names. A build compiles only what `main` reaches.
- **Interpreted and compiled, mixed per definition.** After an edit, `caudle run`
  runs the edited definition in an interpreter and everything else as native
  code. A background step then compiles the edit. `caudle build` makes an
  optimised executable.
- **Rust and crates.io from inside the language.** A definition can be a
  `rust fn` whose body is Rust; `crate regex = "1"` adds a dependency. The
  glue is generated and `rustc` checks it when the definition is written.

[SPEC.md](SPEC.md) is the reference, written to be handed to a model and kept as short as it can be. Everything else is in `caudle help TOPIC` ([docs/](docs/)): `rust`, `browser`, `perf`, `refactor`, and `reference` for the long form with the edge cases.
[eval/](eval/README.md) tests whether a model that has never seen Caudle can
write it from that file alone.

## Try it

Needs `cargo` and a C compiler (`cc`). Tested on macOS arm64 only.

```
cargo build --release
alias caudle=$PWD/target/release/caudle

caudle put examples/shop.cdl      # load definitions; creates ./caudle.db
caudle ls                        # signatures: what a model reads instead of files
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

caudle --db rust.db put examples/rust.cdl    # Rust functions and the regex crate
caudle --db rust.db run < /dev/null
```

Tests: `tests/tracker.sh` is the end-to-end test of the web application
below. `tests/run.sh` runs every test program fully interpreted, fully
compiled, half and half both ways round, and as a release executable, and
requires identical output, faults and exit codes. It also kills writes midway
to check recovery. `tests/rust.sh` covers Rust interop (needs the network once).

## The three renderings

A model submits:

```
fn money(cents: int) -> text {
  let c = cents % 100
  var pad = ""
  if c < 10 { pad = "0" }
  return "$" + str(cents / 100) + "." + pad + str(c)
}
```

`caudle show --stored money` (what is kept):

```
fn money(cents: int) -> text {
  let c: int = cents % 100
  var pad: text = ""
  if c < 10 {
    pad = "0"
  }
  return @text_concat(@text_concat(@text_concat(@text_concat("$", @int_to_text(cents / 100)), "."), pad), @int_to_text(c))
}
```

`caudle view money` (for people):

```
def money(cents: int) -> str:
    c = cents % 100
    pad = ""
    if c < 10:
        pad = "0"
    return "$" + str(cents // 100) + "." + pad + str(c)
```

`caudle show money` prints the first form again, with the binding types kept.

## Scopes, index and find

There are no files, so a larger program is organised by name. A definition's
name may be a path, `money::convert::to_cents`, and the parts before the last
are scopes.

- A name in a body means the nearest definition of that name: in the same
  scope, else the one around it, out to the top level. Common helpers go at
  the top or in an enclosing scope and are then used by plain name, with no
  import lists. `::name` reaches the top level past a nearer definition.
- That is settled when a definition is written and stored by id. Adding a
  nearer definition of the same name later does not change what stored code
  means, and moving a scope (`caudle mv old:: new::`) rewrites only the moved
  definitions, however many others use them.
- `caudle index` prints the scopes as a tree with each definition's signature.
  Past 300 definitions it prints an outline: a generated system of 3,687
  definitions comes out as 114 lines, from which `caudle index SCOPE` descends.
- `caudle find` searches by name, by text in a signature or body, by direct
  use, and by reach (`--reaches percent`: everything that uses `percent`
  through any chain of calls).
- `show`, `rm` and `mv` take a scope where they take a name.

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

## Tests that run themselves

A test is a definition in the database: `test name { expect f(2) == 4 }`.
There is no command to run before knowing where the tests stand, because
every write ends by reporting it:

```
$ caudle put fix.cdl
ok  fn label(o: Order) -> text (replaced, interface unchanged)
tests: 3 unaffected, 2 rerun in 0 ms: 2 pass
```

- When a test passes, the definitions it actually called are recorded. A
  later write reruns it only if one of those has changed, or a type or
  context they use. A change to a function a test never ran cannot change
  its result, so it is not run. This is sound because a Caudle program has no
  state that a definition does not declare; the exception is Rust reached
  through `rust fn`, for which `caudle test --all` exists.
- A test that failed stopped part-way, so it is rerun when anything it could
  reach changes.
- Results are keyed by a hash of what they depend on: undoing a change gives
  the old results back without running anything.
- Each test runs in its own process, interpreted, so a fault or an endless
  loop stops that test only, and nothing is built first.

Measured on the generated 3,687-definition system with 600 tests, one per
rule, against the same tests as `#[test]` functions in the Rust version
(whose build is unusually quick: the code is small functions with no
dependencies):

| After | Caudle: the write and its report | Rust: `cargo test` |
|---|---|---|
| changing one rule's function | 0.03 s (1 test rerun) | 0.63 s (600 run) |
| changing `percent`, which most rules reach | 0.51 s (488 rerun) | 0.62 s |
| putting that change back | 0.02 s (none rerun) | 0.62 s |
| changing something no test runs | 0.02 s (none rerun) | 0.63 s |

A local change is where the difference is: Caudle answers in the time it takes
to store the definition. When a change really does reach most tests, the two
are level here, because starting a process per test costs about what this
project's Rust build does.

## Wide changes: contexts, add-param, replace

Caudle has no global variables, which makes a function's signature its whole
interface and is what lets a write be checked against just the definitions
that depend on it. The price is that a value needed deep in a program has to
get there. In testing, every model given a free hand avoided threading one
through hundreds of functions: in Rust with a thread-local, and once in Caudle
by hiding a static inside a `rust fn`. Three things answer that.

- **Contexts.** `context zone: text = "UTC"` declares a value that code reads
  like a variable without being passed it. `with zone = req.zone { ... }`
  sets it for everything the block does and calls, and every way out of the
  block puts the old value back. It is a definition like any other: readers
  depend on it, so `caudle find --reaches zone` lists them, and changing its
  type rechecks them. It works the same interpreted, compiled and in a page.
- **`caudle add-param`.** When the value should be a parameter, say so:
  `caudle add-param 'zone: text' format_time --from Request.zone` adds the
  parameter and walks up every chain of callers, passing `req.zone` where a
  function is given a `Request` and adding the parameter where it is not. On
  the 3,687-definition test system one command changed 821 functions and
  1,703 calls in 0.2 s, as one checked write.
- **`caudle replace OLD NEW`.** The same text edit in every definition that
  has it, shown before it is made and checked like any write.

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

What it does not do: bind a crate's API without you naming the functions, give
Rust a view inside Caudle structs, or let a callback capture variables (there
are no closures; state is passed as an argument).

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

## Can a model write it unseen?

Six tasks, each given to a fresh Claude Opus 5.5 agent with only the binary,
SPEC.md and the task, over four rounds with the language improved between
them. In all 36 runs the agent's database passed every hidden test
interpreted, compiled and as a release build, and from the second round on no
write was rejected. A seventh task using the `regex` crate through Rust
interop also passed. One of the three success conditions set beforehand, that
no missing feature be named by two agents, was not met.
See [eval/RESULTS.md](eval/RESULTS.md).

Against other languages the picture is less kind. On the same six tasks in
Python and Rust, all three languages passed everything, and Caudle cost about
13,000 more tokens per task than Rust (well over half of it SPEC.md) for no gain. On a
change touching 160 of 375 definitions in a generated codebase, Rust agents
finished in two thirds of the time with half the tool calls, and when not
told otherwise they avoided the wide change altogether with a thread-local.
The database gave the model nothing a file tree does not, because the only
structural command it offers is a rename.

Scopes, `caudle index` and `caudle find` were added after that, and the change
repeated on a system ten times larger (3,687 definitions). The agents used
them and found everything, but Rust with `grep` was still cheaper: about
78,500 tokens and 52 seconds against 96,700 and 66. Ten times the code cost
both languages about the same as the small system.

Two more rounds followed, each adding what the last one pointed at:
`caudle add-param` (used unprompted by every agent; saved time, not tokens) and
contexts (both agents chose one, changed nine definitions, and took 50
seconds against Rust's 36 with a thread-local and 52 passing the argument).
That leaves Caudle level with Rust on this task apart from reading the
reference, about 16,000 tokens and 14 seconds, which is the cost of a
language the model was not trained on. Nothing measured shows the database
beating files on a single change.

Over a whole job it did better. One agent per language built the same
product, [Depot](eval/depot/README.md), through 72 ordered feature tickets,
ending near 12,000 lines. Caudle took 66 minutes, Rust 94 and Python 61, with
Caudle and Rust equally correct on hidden tests, and the gap between them
widened as the program grew: 19% over the first quarter of the tickets, 44%
over the last.

A second product, [Quiver](eval/quiver/README.md), a graph database with a
Cypher-like query language built over 55 tickets, gave the same direction on
harder ground: Caudle 53 minutes, Rust 64, Python 53, with Caudle and Rust both
perfect on the hidden tests. Rust's finished program is three times faster
than Caudle's. One run per language on each product. All of it is in
[eval/RESULTS.md](eval/RESULTS.md).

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
  and interpreted code in a browser stops at 1,000 calls.
- A struct has at most 64 fields, since each block's record of its
  references is one word.
- Changing a value that something else still shares copies it, one level.
  Taking a large list out of a struct into a `var`, changing it and putting
  it back therefore copies the list; changing it by its path
  (`push(book.pages, p)`) does not.
- `rust type` values are never freed, nor is any Caudle value handed to Rust as
  `caudle::Any`.
- There is no concurrency. Functions take type parameters
  (`fn last[T](xs: list[T]) -> T`); structs and enums do not.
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
