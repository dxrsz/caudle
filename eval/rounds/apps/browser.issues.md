# Caudle issues found building a Markdown renderer for the browser

Paths are relative to this folder. All repros run from their own folder.

## Bugs

### 1. After a fault, a WebAssembly module is slowly poisoned. It stops working for good after a few thousand faults (crash)

- Severity: **crash**, plus a memory leak.
- Repro: `repro/fault_leak/repro.sh`. The program is a 10-line function
  `work(n, fail)` that builds about n KB of text and then faults if `fail`
  is set. The script builds it as compiled wasm and as interpreted wasm and
  drives both from Node.
- What happened:
  - Each faulting call leaks everything that call allocated. The generated
    wrapper's `caudle_host::reset(mark)` never runs because the fault becomes
    a trap. Measured: 20 faulting calls of about 1 MB each took memory from
    3 MB to 44 MB, in both flavours. With the Markdown renderer, a 2 KB
    document that faults late leaks about 640 KB per fault.
  - The leak does more than waste memory. After **5037** faulting calls
    (compiled) or **1422** (interpreted), every later call, including good
    ones, fails with `RuntimeError: memory access out of bounds`. The
    instance is dead until the page reloads. My guess, not verified: the
    wasm stack pointer is not restored after a trap, so each fault leaks
    stack space too.
- Expected: SPEC.md and the example present a fault as stopping *that call*
  ("A Caudle fault becomes a Rust panic, which stops the WebAssembly call").
  A page that shows user-supplied Markdown will fault now and then, and it
  should not need a reload after that.

### 2. Interpreted WebAssembly cannot recurse even 1000 deep, and overflowing can break the instance for good (crash)

- Severity: **crash**.
- Repro: `repro/deep_recursion/repro.sh`. The program is
  `fn depth(n) = depth(n-1) + 1`.
- What happened:

| depth | native release / compiled `run` | native `run --interp` | compiled wasm | interpreted wasm |
|---|---|---|---|---|
| 1,000 | ok | ok | ok | `RuntimeError: memory access out of bounds` |
| 100,000 | ok | ok | ok | same error |
| 1,000,000 | ok | Rust abort: `thread 'main' has overflowed its stack` (exit 134, not a Caudle fault) | not tried | not tried |

  After the out-of-bounds error, the interpreted instance fails every later
  call, even `depth(10)`.
- With the real renderer: 600 nested block quotes (`>>>>…`), about 1800 Caudle
  frames, give `RangeError: Maximum call stack size exceeded` in interpreted
  wasm. Compiled wasm gets the same error at 5000. That instance did
  recover, but it leaked memory. Native handles all of these.
- Expected: SPEC.md says "Recursion thousands of calls deep is fine." That
  is not true in the browser flavours, and native `--interp` ends in a Rust
  abort instead of a fault. At the least, overflow should be a fault that
  leaves the instance usable.

### 3. Native programs never free memory (wrong result in practice: unbounded memory; unsure whether intended)

- Severity: data-independent memory blow-up. I am not sure this is a bug; it
  may be the design, but SPEC.md says nothing about it.
- Repro: `repro/garbage.cdl`. The loop builds and drops one million
  1000-byte texts. RSS reaches 1.0 GB in both release and `--interp`.
- Effect on the app: rendering an 8 MB document uses 2.6 GB RSS natively
  and in wasm. Inside one wasm call the same happens: a 1 MB document peaks
  at about 300 MB of linear memory. A 16 MB document runs out of wasm32
  memory, a plain trap with no Caudle message. Between wasm calls, memory is
  given back correctly: 20,000 renders did not grow it.
- Expected: either reclamation, or a sentence in SPEC.md ("Costs" section)
  saying memory is only freed when the program, or the wasm call, ends.

### 4. `rm` or `mv` of a function a bundle names leaves the bundle stale for every later `put` (confusing but correct)

- Severity: confusing. Each `put` does print a note.
- Repro: `repro/stale_bundle.sh`.
- What happened: `rm b`, or `mv a c`, succeeds while a bundle names `b`
  or `a`. From then on every `put` prints
  `bundle … not updated: no definition named 'b'`, and the file keeps the
  old code. An open page silently keeps running old definitions.
  `rm` refuses for definitions that other definitions use, but not for ones
  a bundle uses.
- Expected: `rm` refused like other uses, or the bundle updated without
  that name, or `mv` updating the bundle's name list.

### 5. Text results crossing into Rust in wasm silently replace invalid UTF-8 (confusing but correct)

- Severity: confusing. Native output differs byte-for-byte from wasm output
  for non-UTF-8 input.
- Repro: `tests/bad/invalid_utf8.md`. Run native `run` against it, then
  `node wasm/run.mjs call <compiled.wasm> 0 tests/bad/invalid_utf8.md`.
  Native keeps bytes `\xc3`, `\xff\xfe`; wasm returns U+FFFD.
- Cause: the generated bindings return `String`, built with
  `from_utf8_lossy`. Input accepts `&[u8]` with no check. A `rust fn`
  taking `text` *faults* on non-UTF-8, so the two boundaries behave
  differently. SPEC.md says text is bytes and does not mention this.

## Spec problems

- "characters `'a'`, `'\n'`, `'\''`, `'\\'`, `'\0'`" and "escapes
  `\n \t \" \\`": there is no `\r` escape in either form. I needed `13`.
  The error message also mentions `'\t'` for characters, which the spec
  does not list.
- "Recursion thousands of calls deep is fine." Not true for interpreted
  wasm (bug 2).
- "Running in a browser" does not say what happens to memory or to the
  instance after a fault (bug 1). It also does not say that text results
  become Rust `String` lossily (bug 5). Nothing at all is said about memory
  reclamation (bug 3).
- "`show` prints what you would write, with one difference: every `let`
  and `var` carries its type." A second difference: `x += 1` comes back as
  `x = x + 1`, and some definitions lose their doc comment in the order
  shown. Harmless, but it surprised me when diffing.
- `caudle help build` / `help bundle` print the general help. Fine, but the
  spec says "see `caudle help`" for these commands and the help is short on
  `--wasm` details, for example that `caudle_hot.rs` re-exports
  `caudle::embed` as `caudle_host`.
- Hot-load error for a truncated bundle that lacks an exported function
  says "`outline` is not in the definitions; rebuild the page". Rebuilding
  the page is the wrong advice when the bundle itself is cut short.

## Friction

- Building the wasm crate the first time and reading the generated `.rs`
  to learn the binding types (`impl IntoCaudle<Text>` accepts `&[u8]`,
  results are `String`, `Vec<(i64, String,)>`) cost about 10 minutes. A
  line in SPEC.md would save that.
- The generated files produce `dead_code` warnings (`HOT` unused) in every
  cargo build.
- My own mistakes, with good messages from Caudle: `let` reassignment, and
  a `sed` edit that broke a struct literal. Error messages for interface
  changes (for example "this `match` does not cover Image, Break … resubmit
  it in the same write") were excellent.

## What I built

- `app.db`: a Markdown-to-HTML renderer, 55 definitions, about 960 lines
  as shown. It covers:
  - ATX headings with unique slug ids, paragraphs, emphasis and strong,
    code spans, fenced code (backtick and tilde, info string).
  - Links with unsafe-scheme filtering, images, hard breaks (`\` at end of
    line), thematic breaks.
  - Ordered and unordered lists with nesting, tight and loose lists, and
    start numbers. Nested block quotes. HTML escaping everywhere.
  - Helpers `word_count`, `outline` (`list[(int, text)]`), `slugify`, and
    `render_checked` (`result[text]`).
- How it grew: 6 stages of `put`. Along the way I changed signatures
  (`ids: map` to `ctx: Ctx`), added enum variants, did `rm` and `mv`, and
  ran a hot-reload script that changes a struct's fields and an internal
  signature.
- `tests/ref.py`: an independent Python reference of the same rules.
  `tests/gen.py` writes 35 hand-written documents (nasty ones: HTML
  injection, `javascript:` links, unclosed fences, 3000 stars, 2000
  brackets, tabs, CRLF, lone CR, unicode, 60-deep lists) and 600 fuzz
  documents.
- `tests/all.sh`: all **635 documents give identical output** in the
  Python reference, `run --interp`, compiled `run`, `--mix 0`, `--mix 1`,
  a release `build`, compiled wasm and interpreted wasm. 1 MB and 8 MB
  documents also match in every mode. No differences between modes were
  found apart from bugs 2 and 5.
- `tests/hot.sh`, then `node wasm/run.mjs hot`: one running interpreted
  instance is given 15 bundles in turn:
  - Accepted bundles, each matching native output for the same database
    state: a changed exported body, a changed helper body, a changed
    internal signature plus `mv`, and a struct field added.
  - Refused bundles, with the old code still running: a changed exported
    signature, a hand-made type error, a syntax error, an unknown function,
    and a half bundle.
  - A faulting helper traps, then a fix loads and works.
  - Enum variants added and removed, loading old and new bundles both ways.
- `cuts` mode: a bundle cut at 614 points across the file and at every
  byte of its last 400. Only the complete file, or the file minus its final
  newline, was accepted. No cut ever changed behaviour.
- Memory: 20,000 compiled and 2,000 interpreted renders in wasm grew
  memory by at most one page.
- Not done: no real browser (Node only, as the brief says). `print` in
  wasm was not exercised, because my functions do not print. A full
  CommonMark conformance check was out of scope; my dialect is documented
  in `tests/ref.py`.
