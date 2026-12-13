# Results

## Round 1 (one Opus 5.5 agent per task, first version of the language)

| Task | Hidden tests | `put` commands | Rejected | Lines written |
|---|---|---|---|---|
| orderbook | 8/8 | 1 | 0 | 266 |
| wordstats | 8/8 | 6 | 3 (deliberate probes) | 153 |
| route | 8/8 | 1 | 0 | 213 |
| calc | 6/6 | 1 | 0 | 291 |
| bignum | 6/6 | 1 | 0 | 308 |
| amend | 8/8 | 1 | 0 | 344 |

Every database passed interpreted, compiled and as a release build. Five of
six agents wrote the whole program in one accepted write. The programs, logs
and feedback are in `rounds/r1/`.

Correctness was not the problem. The same gaps were reported again and again:

| Reported by | Gap | Change made |
|---|---|---|
| 5 of 6 | `show` printed nested `text_concat(...)`, hard to edit | `show` prints the short form; `--stored` prints the explicit one |
| 5 of 6 | Spec silent on `input()` line rules, `--db`, scoping details | Spec rewritten |
| 5 of 6 | No map; parallel lists and linear search instead | `map[K, V]` |
| 4 of 6 | No split, trim, join, character literals, min/max | Text and list library, `'a'` literals |
| 4 of 6 | Faults did not say where | Faults name the function and show the source line |
| 3 of 6 | Only the first error in a definition was reported | All independent errors are reported |
| 2 of 6 | No sort, no ordering of text | `sort`, `order`, `<` on text |
| 2 of 6 | No `for x in xs` | Added, with `+=` and friends |
| 1 of 6 | No sum types or Result | Not added |

One more change came from writing the tests: with 28 new built-ins, three
functions in a 16-function program clashed with built-in names. A definition
may now share a name with a built-in, and the stored form marks built-ins
with `@` so existing code cannot change meaning.

## Round 2 (one agent per task, after those changes)

| Task | Hidden tests | `put` commands | Rejected | Lines written (round 1) |
|---|---|---|---|---|
| orderbook | 8/8 | 1 | 0 | 191 (266) |
| wordstats | 8/8 | 1 | 0 | 75 (153) |
| route | 8/8 | 1 | 0 | 199 (213) |
| calc | 6/6 | 3 | 0 | 274 (291) |
| bignum | 6/6 | 1 | 0 | 273 (308) |
| amend | 8/8 | 1 | 0 | 316 (344) |

No write was rejected. What agents still reported, and what changed:

| Reported by | Gap | Change made |
|---|---|---|
| 3 of 6 | `fields` also splits on tabs; tasks wanted spaces only | `fields(t, seps)` |
| 2 of 6 | `is_int` accepts a sign; no plain digits check | `is_digits`, `is_digit`, `is_alpha`, `is_space` |
| 2 of 6 | A missing `return` was only reported after other errors were fixed | Reported together |
| 2 of 6 | No priority queue or tuples | Not added |
| 1 each | Reassigning a parameter suggested `var`; `i++` gave a bare syntax error; a broken dependent was not quoted; resubmitting a file listed every definition | Messages fixed; unchanged definitions are skipped |
| 1 each | No conditional expression, no custom sort, no set, no `caudle diff` | Not added |

## Round 3 (two agents per task: the first attempt at the criterion)

| Task | Run A | Run B | `put` commands (rejected) | Lines, A / B |
|---|---|---|---|---|
| orderbook | 8/8 | 8/8 | 2 (0) | 197 / 195 |
| wordstats | 8/8 | 8/8 | 2 (0) | 71 / 68 |
| route | 8/8 | 8/8 | 2 (0) | 165 / 182 |
| calc | 6/6 | 6/6 | 2 (0) | 265 / 247 |
| bignum | 6/6 | 6/6 | 2 (0) | 258 / 254 |
| amend | 8/8 | 8/8 | 2 (0) | 316 / 316 |

1. Correct: **met**, 12 of 12 in all three ways of running.
2. Fluent: **met**, 12 of 12 writes accepted.
3. No recurring gap: **not met**. Reported by two or more agents:

| Gap | Reported by |
|---|---|
| No sum types or result type | both calc agents, one bignum agent |
| No priority queue; no tuples | both route agents |
| No conditional expression | both bignum agents, one orderbook agent |
| No zero-padding of numbers | both bignum agents, both orderbook agents |
| Integers wrap silently; spec does not warn; no wide integer | both orderbook agents, both bignum agents |
| No sort with a custom comparison | four agents |
| No set type | both amend agents |
| Cannot split on "anything but letters" | both wordstats agents |
| Spec silent on non-UTF-8 bytes, on changing a struct parameter's fields, on `let r = xs[i]` being a reference, on how `[1]` gets its type, on speed | two agents each |

The extra Rust task (`redact`, one agent) passed 6/6. Its one rejected write
was a tool bug: with a relative `--db` path, Cargo built into the wrong
folder. Fixed.

Changes made after round 3:

| Gap | Change |
|---|---|
| No sum types or result type | `enum` with `match` (exhaustive, or with `else`) |
| No custom-comparison sort | `sort_by(xs, name_of_function)` |
| No priority queue | `heap_push`, `heap_pop` on `list[int]` |
| No conditional expression | `if c { a } else { b }` as a value |
| No zero-padding; no split on non-letters | `pad_left`, `words` |
| Silent overflow | Spec now warns; no wide integer was added |
| No set type; no tuples | Not added; spec gives the idiom (`map[K, bool]`, a struct) |
| Spec silences | Bytes and UTF-8, references through `let`, struct parameters, literal typing, costs |
| Rust: non-UTF-8 text could not be passed | A text parameter named `..._bytes` arrives as `&[u8]` |

## Round 4 (two agents per task, after those changes)

| Task | Run A | Run B | `put` commands (rejected) | Lines, A / B | Lines in round 1 |
|---|---|---|---|---|---|
| orderbook | 8/8 | 8/8 | 2 (0) | 182 / 169 | 266 |
| wordstats | 8/8 | 8/8 | 2 (0) | 51 / 50 | 153 |
| route | 8/8 | 8/8 | 2 (0) | 128 / 119 | 213 |
| calc | 6/6 | 6/6 | 2 (0) | 239 / 271 | 291 |
| bignum | 6/6 | 6/6 | 2 (0) | 209 / 240 | 308 |
| amend | 8/8 | 8/8 | 2 (0) | 315 / 310 | 344 |
| redact (Rust, 1 agent) | 6/6 | | 1 (0) | 36 | |

1. Correct: **met**, 12 of 12 in all three ways of running.
2. Fluent: **met**, 12 of 12 writes accepted.
3. No recurring gap: **not met**. Reported by two or more agents:

| Gap | Reported by | Status |
|---|---|---|
| A stray blank line split the Lists table in SPEC.md | 7 of 12 | A slip in the round 3 edit; fixed |
| No integer wider than 64 bits | both orderbook, both bignum | Open |
| No shorthand for passing an error up (a `?`, or `match` as a value) | both calc | Open |
| No standard "value or error" type; each program defines its own | both bignum | Open |
| No tuples | one route, one calc, the Rust task | Open |
| `ls` says a user `sort_ints` replaces a built-in the spec only lists as a stored name | both amend | Spec clarified |

## Where this stands

Across four rounds and 36 runs, every database passed every hidden test in
every way of running, and from round 2 on no write was rejected. Programs got
shorter each round as the library grew.

The third condition was not met in either two-agent round, and probably
cannot be as written. The instructions ask every agent to list missing
features, and each round's list was shorter and narrower than the last but
never empty: round 1 lacked maps and `split`; round 4's complaints are a
128-bit integer and a `?` operator. A fairer version of the condition would
count only gaps that forced a workaround above some size, or would compare
against the same question asked about an established language.

## After round 4

The gaps still open in the round 4 table were then closed:

| Gap | Change |
|---|---|
| No integer wider than 64 bits | `big`: integers of any size, with `+ - * / %` and comparisons |
| No standard "value or error" type | `result[T]`, built with `ok(v)` and `err(message)` |
| No shorthand for passing an error up | `let v = f()?` |
| No tuples | `(A, B)` types, `(a, b)` values, `let (a, b) = ...`, `.0` |
| No floating point | `float` |

Floats and tuples also cross to Rust and back.

One agent per affected task then checked the result (round 5):

| Task | Hidden tests | `put` (rejected) | Lines | Lines in round 4 (A / B) | Used |
|---|---|---|---|---|---|
| orderbook | 8/8 | 1 (0) | 174 | 182 / 169 | `big` for the notional total |
| route | 8/8 | 1 (0) | 147 | 128 / 119 | none of the new types |
| calc | 6/6 | 1 (0) | 227 | 239 / 271 | `result` and `?` throughout |
| bignum | 6/6 | 1 (0) | 115 | 209 / 240 | `big`, `result`, `?` |
| redact (Rust) | 6/6 | 1 (0) | 34 | 36 | a tuple returned from Rust |

What they reported was mostly places where the spec had not caught up: the
`print` and `str` tables still listed only int, bool and text; where `?` may
appear; that a `rust fn` body may return a Rust `Result`. Those are fixed.
Still wanted: a sorted container or a priority queue of structs (orderbook),
and top-level constants (route).

## Applications (six agents, looking for bugs)

Six Opus 5.5 agents each built a moderately complex application from SPEC.md,
in stages, comparing every way of running, and reported what broke. Five
applications were finished; the sixth agent attacked the tool directly.

| Agent | Built | Size | Bugs found |
|---|---|---|---|
| Spreadsheet | Formulas, ranges, dependency order, cycles, undo | 60 definitions, 1,075 lines | release stack |
| Lisp | Closures, big integers, tail calls, 65 built-ins | 48 definitions, 1,100 lines | release stack, lost output, `let _` |
| JSON query | A small `jq` on `serde_json` and `regex` | 82 definitions, 600 lines | `+=` evaluated twice, release stack |
| Web service | URL shortener with statistics on `tiny_http` | 49 definitions, 640 lines | rename of a type |
| Browser library | Markdown renderer as WebAssembly | 55 definitions, 960 lines | faults and recursion in WebAssembly |
| Breaker | (none; fuzzers and attack scripts) | about 260 generated programs | rename capture, unreadable stored forms, fault lines, stale code |

No agent found a case where interpreted, compiled, mixed and release runs
computed different results, other than how deep they could recurse. The
breaker's 260 generated programs, about 40 of which fault, agreed in all six
ways of running, fault messages included.

Confirmed and fixed, each with a regression test in `tests/run.sh` or
`tests/wasm.sh`:

| Bug | Severity |
|---|---|
| `mv` of a type missed inferred `let` types, leaving a database that failed `check` | data loss |
| `mv` to a name a local variable already had silently rebound calls to the local | wrong result |
| `1e400` was stored as `inf`, and `(7,)` as `(7)`; neither could be read back | database unusable |
| `xs[next(c)] += 5` called `next` twice | wrong result |
| Release executables had an 8 MB stack against 512 MB under `caudle run` | crash |
| Running out of stack aborted with no fault and lost printed output | crash |
| A fault in a `while` condition was reported on the wrong line | misleading |
| Compiled code stayed in use after a `defs/` file was changed outside the tool | wrong result |
| `m[k] = f()?` was refused; once accepted, its stored form could not be read back | wrongly refused |
| In WebAssembly, each fault kept its memory, and thousands made the module unusable | crash |
| Interpreted WebAssembly overflowed at about 1,500 calls with no explanation | crash |
| `mv` of a function left bundles naming the old one | stale page |
| A comment after the last field of a struct; a comment after `}` taken as the next definition's documentation; `let _` twice; no `\r` escape; unknown `run` flags ignored | small |

Not fixed then, and stated in SPEC.md: how deep recursion can go differs
between ways of running. Memory was never given back in a native program
(the Lisp agent measured a million-iteration loop at 1.8 GB); it is now, by a
collector added afterwards.

## Baseline: the same tasks in Python and Rust

All of the above measures Caudle against itself. For a comparison, the six
tasks were given to fresh Opus 5.5 agents again, once each in Python, Rust
and Caudle, with the same task text and the same hidden tests. The Python and
Rust agents got no reference material; the Caudle agent got SPEC.md.

All 18 programs passed every hidden test. No Caudle write was rejected.

| | Python | Rust | Caudle |
|---|---|---|---|
| Tokens, mean per task | 61,600 | 63,300 | 76,600 |
| Tool calls, mean | 3.3 | 4.3 | 5.3 |
| Seconds, mean | 19.8 | 29.8 | 30.4 |
| Lines written, mean | 90 | 143 | 164 |

Per task, with tokens, tool calls and seconds:

| Task | Python | Rust | Caudle |
|---|---|---|---|
| orderbook | 62,337 / 3 / 24.4 | 64,029 / 4 / 31.6 | 77,178 / 5 / 36.1 |
| wordstats | 59,814 / 3 / 10.8 | 60,440 / 3 / 15.1 | 73,708 / 4 / 16.0 |
| route | 60,755 / 3 / 17.9 | 61,856 / 3 / 26.3 | 74,602 / 4 / 21.6 |
| calc | 62,124 / 3 / 26.0 | 63,661 / 5 / 35.9 | 77,124 / 6 / 39.9 |
| bignum | 60,684 / 3 / 15.8 | 63,709 / 6 / 38.4 | 74,800 / 5 / 23.5 |
| amend | 64,087 / 5 / 23.8 | 66,105 / 5 / 31.6 | 82,448 / 8 / 45.4 |

What this shows: on a small program written from nothing, Caudle has no
advantage. It costs about 13,000 more tokens per task than Rust. SPEC.md,
29 KB then, is very roughly 8,000 of those (not measured in tokens): the
price of a language the model has never seen. The rest is extra steps. It is
as fast as Rust to finish and slower than Python. Caudle programs are the
longest of the three. The token counts include a fixed overhead of roughly
58,000 per agent, so the differences are larger in proportion than the table
suggests.

Data: `eval/baseline/usage.tsv` and `scores.tsv`.

## A wide change in a larger codebase

The comparison the design is meant to win. One generated pricing system (60
rules over shared helpers, 375 definitions, about 2,000 lines) exists as a
Caudle database and as a Rust crate with a module per rule. Fresh Opus 5.5
agents were asked for the same change in each: orders gain a rounding mode
that every percentage calculation must respect. Passing the mode down alters
about 160 definitions. See `eval/wide/`.

All six runs passed all 12 hidden tests.

| | Tokens | Tool calls | Seconds | What changed |
|---|---|---|---|---|
| Rust, as asked (2 runs) | 71,900 | 5 | 22 | 2 files |
| Rust, mode must be an explicit argument (2 runs) | 87,800 | 6.5 | 38 | 62 files |
| Caudle (2 runs) | 93,300 | 12.5 | 58 | 1 write of about 160 definitions |

What happened:

- **Both unconstrained Rust agents avoided the wide change.** They put the
  mode in a thread-local that `percent` reads and touched two files. Caudle has
  no global state, so that route does not exist there. Whether that is a
  strength (the dependency is visible in every signature) or a cost (three
  times the work) is a matter of taste; in this measurement it is a cost.
- **Asked for the same explicit change, Rust was still cheaper**: about
  5,500 fewer tokens, half the tool calls, two thirds of the time. The token
  gap is smaller than SPEC.md (29 KB, very roughly 8,000 tokens), so apart
  from learning the language the Caudle agents may have spent slightly less,
  but they have to learn it.
- **Every agent made the edit the same way**: dump the code as text, rewrite
  it with a Perl or Python script, and let the checker find what was missed.
  The Caudle agents ran `show --all`, edited the dump and `put` it back. The
  database was used as a file.
- **Caudle's check at write time did what rustc did.** Both Caudle agents named
  it as the thing that helped: a signature change is refused unless every
  caller changes in the same write. One agent had a write refused for that
  reason, with nothing changed, and fixed it. It is equivalent to the
  compiler's guarantee, not better than it.

So the claim that a definition database makes wide changes cheaper for a
model is **not supported** by this test. Two runs per arm is a small sample,
and the differences between arms are larger than those within them, but one
generated codebase and one change is a narrow base. What the result points at
is that the database has no operations a file tree lacks: the only structural
command is `mv`. A change like this one is where commands such as "add a
parameter to this function and to everything that must pass it" would let a
model state the change instead of scripting it, and that is untested.

## The same change at ten times the size, with scopes

After that result, Caudle gained scopes (`rules::retail::r017::discount`), an
outline of them (`caudle index`) and search over the database (`caudle find`).
The test was repeated on a system ten times larger: 600 rules in twelve
families, 3,687 definitions, about 20,000 lines; in Rust, 615 files. Two
things were made harder. Rules reach `percent` through helpers belonging to
their family, and six of those helpers do the percentage arithmetic
themselves, so the places to change have to be found. Agents were told not
to print the whole program. See `eval/wide/gen_large.py`.

All six runs passed all 12 hidden tests.

| | Tokens | Tool calls | Seconds | What changed |
|---|---|---|---|---|
| Rust, as asked (2 runs) | 72,700 | 7.5 | 36 | 8 files |
| Rust, mode must be an explicit argument (2 runs) | 78,500 | 10.5 | 52 | 614 files |
| Caudle (2 runs) | 96,700 | 11.5 | 66 | see below |

- **Size made almost no difference to anyone.** Ten times the code cost
  about what the small system did, in both languages, because nobody reads
  the code: they search it, read a handful of definitions, and script the
  rest.
- **The navigation commands were used and did their job.** One Caudle agent
  ran `find` nine times and `index` three; the other dumped the program to a
  file and searched that, using `find` three times. Both found all six inline
  percentages. `grep` did the same for the Rust agents at lower cost: it is
  already known, and its use needs no reference to read.
- **Caudle is still the most expensive arm**, by about 18,000 tokens over Rust
  made the same way. SPEC.md is now 32 KB, very roughly 9,000 tokens, so
  about half of the gap is the cost of learning the language and the rest
  is extra work.
- **One Caudle agent found a global after all.** Rather than thread the mode
  through 1,850 definitions, it wrote a three-line `rust fn` holding the mode
  in a Rust static, and had `percent` read it. It passed, in 56 seconds
  against 77 for the agent that threaded the value. It noted the cost itself:
  that program can no longer be built for the browser. "Caudle has no global
  state" is therefore true of the language and false of the toolkit.
- Both unconstrained Rust agents used a thread-local again.

Scopes, `index` and `find` make a large database workable, which it was not
before: `show --all` on this system is 20,000 lines. They do not make Caudle
cheaper than Rust for this change, and on this evidence navigation is not
where a file tree loses. What remains untested is the other half: letting a
model state a structural change ("add a parameter to `percent` and to
everything that must pass it") instead of scripting it over text.

Data: `eval/wide/results_large.tsv`.

## Stating the change: add-param, then contexts

Two further rounds on the same 3,687-definition system and the same task,
each after adding the thing the previous round pointed at. Rust numbers are
those of the section above; nothing about the Rust side changed.

**`caudle add-param` and `caudle replace`.** One command threads a new parameter
up every chain of callers; the other makes the same text edit in many
definitions. Both are a single checked write. Two runs were made with a
SPEC.md whose example for the command used this task's own names; an agent
said so, and those runs are in the data but not counted. The example was
rewritten on another subject and two more runs made.

**Contexts.** `context NAME: TYPE = DEFAULT` and `with NAME = VALUE { ... }`:
a value read without being passed, set for everything a block calls. Added
because every agent given a free hand had reached for exactly this, in Rust
with a thread-local and once in Caudle through a static hidden in a `rust fn`.

All runs passed all 12 hidden tests, also as release builds.

| | Tokens | Tool calls | Seconds | What changed |
|---|---|---|---|---|
| Rust, as asked | 72,700 | 7.5 | 36 | 8 files (thread-local) |
| Rust, explicit argument | 78,500 | 10.5 | 52 | 614 files |
| Caudle, before either | 96,700 | 11.5 | 66 | 1,850 definitions, or a Rust static |
| Caudle with add-param (2 fair runs) | 96,900 | 13.5 | 57 | 821 functions by one command |
| Caudle with contexts (2 runs) | 88,900 | 10 | 50 | 9 definitions |

- **add-param was found and used unprompted**, by all four agents, and did
  in 0.2 seconds what had taken a script. It saved time and no tokens: the
  agents spent the same effort finding where percentages were worked out,
  which was most of the job all along.
- **With contexts, both agents chose a context**, changed nine definitions,
  and finished in the time Rust takes when made to pass the argument, and
  14 seconds behind Rust using a thread-local. One wrapped a loop body in
  `with` and left it by `continue`, which the test suite covers.
- **What is left is the cost of an unfamiliar language.** Caudle with contexts
  is about 16,000 tokens and 14 seconds behind Rust doing the equivalent
  thing. SPEC.md is 29 KB, very roughly 8,000 tokens, read in the first tool
  call. The Rust agents read nothing before starting. I do not see a way to
  remove that for a model that has not been trained on the language, short
  of making the reference shorter, and it is already the minimum that got
  every write accepted in the earlier rounds.

So on this task Caudle went from clearly worse than Rust to level with it apart
from the reading. It did not go past it, and nothing measured here shows a
definition database beating files for a model. The checker catches what
rustc catches; `find` finds what `grep` finds; a context is a thread-local
with a scope. Where the design is actually different from Rust was not
measurable with these tests: a write that is refused instead of leaving a
broken tree for the next reader, a rename or a move that rewrites one file,
and a change that runs at once without a build. Those matter with several
writers and with slow builds, and this system had one writer and a build
that takes a third of a second.

Data: `eval/wide/results_large.tsv`.

### Check that small programs did not get harder

Scopes, contexts and the new commands made SPEC.md longer and changed the
parser. Three of the original tasks were run again, one agent each, with the
current binary and reference.

| Task | Hidden tests | Tokens | Tool calls | Seconds | Baseline (tokens / calls / seconds) |
|---|---|---|---|---|---|
| orderbook | 8/8 | 76,312 | 4 | 27.8 | 77,178 / 5 / 36.1 |
| calc | 6/6 | 76,635 | 4 | 33.5 | 77,124 / 6 / 39.9 |
| amend | 8/8 | 82,731 | 6 | 51.8 | 82,448 / 8 / 45.4 |

Every first write was accepted. No worse than before, and no better.

## Depot: a product built over 72 tickets

Everything above is one task at a time. This is a job: 72 ordered feature
tickets for one back-office product, each revealed when the one before is
closed, worked by a single Opus 5.5 agent per language until none remain.
See `eval/depot/`. The Python developer went first and its program became
the reference; the Rust and Caudle developers got each ticket with the
reference's exact output for the ticket's example, and were graded on hidden
variants of every example with the program as it stood at each ticket.

| | Python (reference) | Caudle | Rust |
|---|---|---|---|
| Tickets closed | 72 | 72 | 72 |
| Time | 61 min | 66 min | 94 min |
| Tokens | 665,921 | 772,280 | 857,889 |
| Tool calls | 280 | 338 | 383 |
| Lines at the end | 11,183 | 11,778 | 14,810 |
| New work passing its hidden variant | n/a | 69 of 72 | 71 of 72 |
| Earlier variants still passing, over all 72 stages | n/a | 2,500 of 2,556 | 2,503 of 2,556 |

Time by quarter of the queue, in seconds:

| Tickets | Python | Caudle | Rust |
|---|---|---|---|
| 1 to 18 | 599 | 609 | 748 |
| 19 to 36 | 927 | 1,194 | 1,457 |
| 37 to 54 | 926 | 1,038 | 1,381 |
| 55 to 72 | 1,207 | 1,136 | 2,031 |

- **This is the first comparison Caudle wins.** It finished in 70% of Rust's
  time with 10% fewer tokens and 12% fewer tool calls, at the same
  correctness: both ended with 70 of 71 earlier variants passing, and the
  one both fail is the same (the variant of ticket 19 reaches a case its
  example did not).
- **The gap grew as the program did.** Caudle was 19% quicker than Rust over
  the first quarter and 44% quicker over the last, where it was also quicker
  than Python. That is the shape the design predicts: a write that is
  checked and runnable at once, against a build that takes longer as the
  crate grows. It is one run per language, so the size of the gap is not
  established, only that it was there and widening.
- **Caudle's three failures on new work** were two tickets closed while still
  failing (the developer said so for one) and the shared ticket 19 case.
  Rust's one was ticket 19.
- **Both reached for ambient state.** Caudle used contexts for the rounding
  mode, date format, current user and replay mode; Rust used thread-locals
  for the rounding mode, date format and output mode. Both implemented undo
  by replaying the audit log.
- **Neither reached 25,000 lines**, which was the aim; the models write more
  compactly than estimated.

What the Caudle developer found wrong with the toolkit, all since fixed:
a definition named like a built-in silently replacing it within a scope (now
announced, and explained when a call hits it by mistake); `text` refused as
a variable name; `?` only at the end of a statement (now anywhere); adding a
struct field meant resubmitting every literal (`caudle add-field`); most of the
20,000-order script's time going to the collector (a third faster since);
and a corrupted compiled cache, which was not reproduced but led to finding
that reads were not consistent with concurrent writes and that
`caudle show x | caudle put` could deadlock.

Data: `eval/depot/results/`.

## Quiver: a graph database over 55 tickets

Depot is business rules. Quiver was chosen to be harder on a small language:
a graph database with a Cypher-like query language, so a lexer, a parser, an
executor, pattern matching, path search and graph algorithms. Same method;
see `eval/quiver/`. The Caudle developer had the current toolkit, including
tests as definitions, which Depot's did not.

| | Python (reference) | Caudle | Rust |
|---|---|---|---|
| Tickets closed | 55 | 55 | 55 |
| Time | 53 min | 53 min | 64 min |
| Tokens | 574,130 | 598,751 | 663,630 |
| Tool calls | 252 | 251 | 293 |
| Lines at the end | 9,372 | 12,466 | 12,074 |
| New work passing its hidden variant | n/a | 55 of 55 | 55 of 55 |
| Earlier variants still passing, over all 55 stages | n/a | 1,485 of 1,485 | 1,485 of 1,485 |
| The speed ticket's script | 3.0 s | 2.0 s | 0.7 s |

Time by part of the queue, in seconds:

| Tickets | Python | Caudle | Rust |
|---|---|---|---|
| 1 to 14 | 665 | 717 | 754 |
| 15 to 28 | 450 | 505 | 587 |
| 29 to 42 | 898 | 885 | 1,124 |
| 43 to 55 | 1,156 | 1,087 | 1,365 |

- **Caudle won again, by less.** It took 83% of Rust's time (70% on Depot),
  with 10% fewer tokens and 14% fewer tool calls, and tied Python. Both Rust
  and Caudle were perfect on the hidden variants at every stage.
- **The pattern of the gap repeated**: small at first (5% over the first
  quarter), wider later (20 to 21% over the second half).
- **Rust's program is three times faster** on the speed ticket. The Caudle
  developer reported that most of what remains is the collector. Where the
  product's own speed is the point, that matters.
- **This is two products now, one run each.** Two for two in the same
  direction is better evidence than one, and still not a distribution.
- The Caudle developer wrote 35 tests as definitions and reported that the
  automatic reruns helped. It also hit a bug introduced the same day:
  background compiling failed to link when two functions in different
  scopes had the same text. It worked around it by building an executable;
  the bug is fixed. Its time includes the detour.
- Its complaints about the language: reserved words colliding with natural
  names (`var`, a scope called `text`), the limit of 8 parameters, no
  generics (near-duplicate helpers), no `==` on enums, and every `match` arm
  needing an edit when a variant changes shape.

Data: `eval/quiver/results/`.

### What the collector costs Quiver, and what ownership would

The Caudle Quiver takes 2.10 s on the speed ticket against Rust's 0.65 s
(re-timed together, best of five). Patching the generated C to model other
memory management, with the Caudle program unchanged
([details](quiver/memory/README.md)):

| Variant | Time |
|---|---|
| Caudle as built | 2.10 s |
| Memory management at no cost (bump allocation, nothing freed) | 0.61 s |
| Structs inline; each list, map and text allocated and freed singly | 0.91-0.99 s |
| The same with container headers inline | 0.81 s |
| Rust | 0.65 s |

So about 70% of the Caudle program's time is memory management, and the code
the compiler generates is otherwise as fast as Rust's here. An ownership
model would not reach Rust on this program as written: it makes 11.2
million container allocations where the Rust program makes 6.1 million, a
third of them copying rows. This is a cost model on the real program, not
an implementation, and does not count copies that value semantics would add
or remove.

**After keeping results and small enum values out of the heap.** A release
build now holds a `result`, and a value of an enum whose variants have at
most one field, as a small C struct while it is in a local, a parameter or
a function's result, and makes a block for it only when it is stored in
something else. On the same script, with the program unchanged:

| | Before | After |
|---|---|---|
| Blocks allocated | 29.8 million | 22.0 million |
| Bytes allocated | 1,986 MB | 1,640 MB |
| Live blocks at the end | 2.34 million | 1.60 million |
| Time | 2.00 s | 1.69 s |
| Time with memory management at no cost | 0.61 s | 0.49 s |

Before it, 7.0 million of the blocks were `ok(...)` results and 2.8 million
were `Value`s. The finished Quiver and Depot give the same output as before
on every hidden example (55 of 55, and 71 of 72 with the one difference the
program's own), also with a collection forced at every 13th allocation.

**After replacing the collector with reference counting.** The same two
programs, unchanged (details in `quiver/memory/COUNTING.md`):

| | Collector | Counting | Rust |
|---|---|---|---|
| Quiver speed ticket | 2.00 s, 850 MB | 0.90-1.10 s, 228 MB | 0.60 s, 322 MB |
| Depot speed ticket | 1.06 s | 0.34 s, 183 MB | 0.37 s, 121 MB |

**After allocating less** (results and small enum values out of the heap
again, small lists and maps as one block, locals dropped where their block
ends):

| Best of five | Caudle | Rust |
|---|---|---|
| Quiver speed ticket | 0.44 s, 194 MB | 0.55 s, 322 MB |
| Depot speed ticket | 0.25 s, 168 MB | 0.34 s, 121 MB |

The Caudle builds of both programs are now faster than the Rust builds on
these scripts. They are two agent-written programs per product, neither
tuned by hand, so it is a statement about these programs.

## Value semantics: porting the two large programs

Caudle changed from sharing lists, maps and structs by reference to every
value being its own (see SPEC.md, "Values, and changing them"). Depot and
Quiver were written under the old rule, so they were ported: a script
(`port.py`) applied what the checker's messages spell out (`let` to `var`,
parameters to `mut`), then one agent per program did the rest, with the
hidden examples as the test. `built/depot.cdl` and `built/quiver.cdl` are the
ported programs.

| | Depot | Quiver |
|---|---|---|
| Checker errors left after the script | 103 | 12 |
| Silent changes of meaning found and fixed | 46 functions | 25 places |
| ... of which a checker note pointed at | 28 | 14 |
| Hidden examples matching, before and after | 71 of 72, 71 of 72 | 55 of 55, 55 of 55 |
| Speed script, before and after | 0.25 s, 0.30 s | 0.44 s, 0.44 s |
| Rust on the same script | 0.34 s | 0.55 s |
| Blocks never freed, before and after | 0, 0 | 1.1 million, 0 |
| The agent's time, tokens, tool calls | 16 min, 282,000, 68 | 13 min, 245,000, 60 |

What the ports showed:

- The checker's errors were the small part. Most of the work was code that
  took a second name for something (`var o = lookup(d, id)?`) and changed
  it, which now changes a copy and is not an error. Depot checked cleanly
  with 70 of 72 examples passing while about forty command handlers were
  still wrong: the examples that exercise them are few.
- Quiver was built on two structs that referred to each other (each graph
  to the database, the database to its graphs). That cannot exist now, and
  it had to be redesigned around one graph that holds the database. This
  was also the 1.1 million blocks it never freed.
- Depot is 20% slower than before the change on its speed script. The
  agent found no large copy left; what remains is spread across freeing
  and allocation. Quiver is unchanged, and uses 11% less memory.
- Neither port found a fault in the tool: no crash, no difference between
  interpreted and compiled code, no use of freed memory.
- Kinds of mistake the notes do not see: a value captured in a struct
  literal and changed through the wrapper; a value stored in a local map
  and changed through the map; a copy read after a call changed the
  original; and passing a whole value and a part of it to one call, which
  is accepted and copies everything on the path.
- Two wants with no answer in the language yet: state that deep code
  changes (a counter, a random seed) has to be passed as `mut` through
  every function above it; and moving a value into a struct and back out
  takes three careful lines.

These are ports of programs designed for sharing, which is the hard
direction. They say what the change costs existing code; they do not
measure how a program written for value semantics from the first ticket
would have gone.

## Quiver again, written for value semantics from the first ticket

After the language pass that followed the ports (equality on values,
`context mut`, `match` as a value, functions with type parameters, 16
parameters, `copy`), one fresh agent built Quiver again from ticket 1: the
same 55 tickets, the same brief, the same model, the new reference. Its
program is `quiver/built-values/quiver.cdl`; grades per ticket are in
`quiver/results-values/`.

| | First run (shared values, collector) | Second run (values their own) | Rust |
|---|---|---|---|
| Time for all 55 tickets | 53 min | 57 min | 64 min |
| Tokens | 598,751 | 618,620 | 663,630 |
| Tool calls | 251 | 353 | 293 |
| Lines at the end | 12,466 | 12,211 | 12,074 |
| New work passing its hidden test | 55 of 55 | 55 of 55 | 55 of 55 |
| Earlier hidden tests still passing | 1,485 of 1,485 | 1,485 of 1,485 | 1,485 of 1,485 |
| Speed ticket | 2.0 s as built (0.44 s ported) | 0.72 s, 185 MB | 0.55 s, 322 MB |

- The second run took 7% longer than the first and 40% more tool calls, and
  was still 11% quicker than Rust. Correctness is the same: perfect, with
  no regression at any of the 55 stages. It is one run each.
- By part of the queue (seconds): tickets 1-14, 15-28, 29-42, 43-55 took
  768, 605, 962, 1,090 in the second run against 717, 505, 885, 1,087 in
  the first. The extra time is in the first three quarters.
- The program it wrote is slower than the port of the first run's program
  (0.72 s against 0.44 s) and makes 47 million blocks against 13 million.
  Its developer chose to run each statement on a copy of the graph and
  throw the copy away on failure, and to keep transactions, checkpoints and
  undo as stored snapshots: simple and safe under value semantics, and it
  costs allocation. Every block is freed.
- It made little use of what the language pass added: one function with a
  type parameter, 4 contexts that code changes (of 8 contexts), `match` as
  a value once, and `copy` never. It used `mut` parameters throughout: 142
  functions have one.
- What its developer reported as awkward: a crash in the interpreter on
  reading a map-typed context outside any `with` (fixed since, with a
  test); definitions dropped when a source file kept beside the database
  fell out of step with it; `var` and `scope` not usable as field names;
  the changed-copy note firing when the copy is used inside a `with`; and
  editing every `match` arm when a variant gains a field.
- What it reported as helping: values never being shared ("a failed
  statement simply discards its copy of the graph"), checked writes, tests
  rerun on every write, `result` with `?`, and contexts for a seed, limits
  and grants.


## Programs written against the language, in two rounds

After value semantics and the standard library, the tool was given to
agents that had not seen it, each with the reference and a task, and asked
to report every bug and every place the language cost them time. What they
reported was fixed between rounds.

**Round 1** (before the standard library): a discrete-event simulation, a
`jq` clone, two library modules written in the language (dates, formatting
and random numbers; JSON and CSV, which became part of the standard
library with their 95 tests), and an agent asked only to break things.

- The bug hunter wrote about 280 programs and found 15 bugs. The serious
  ones were all one case: a `mut` parameter that pointed into a `context
  mut` while the callee also used the context by name (use after free, lost
  writes). That is now a fault that says so. An argument evaluated before a
  later argument changed its variable could also show the change; the
  checker now marks such an argument to be held.
- 150 random programs showed no difference between the interpreter and
  compiled code.

**Round 2** (with the library, after the rename): a log analysis tool, a
port of a 1,037-line Python text adventure, and a second bug hunt.

| | Result |
|---|---|
| Log analysis, 300,000 lines | 0.31 s built, against 1.07 s for Python with a hand-written timestamp reader and 2.09 s with `strptime`; 29 tests; every report equal to Python's cell for cell |
| Adventure port | transcript of 154 commands byte-identical to Python's in every way of running; 2,000 games in 1.2 s against 16.4 s (14x); 1,279 lines against 848 |
| Bug hunt | 15 bugs in about 260 programs and 12,000 generated cases; no memory error and no block left unfreed anywhere |

What round 2 found, and what was done:

- One wrong result in compiled code: a number read after a later operand
  of the same expression changed its variable through a `mut` parameter
  (`first(n, chg(n))` gave 101, interpreted 1). Fixed, with a test.
- Five places where a definition was accepted and its stored form did not
  read back (`xs == []`, `xs + []`, the smallest int in hex). Fixed.
- Library: the text search behind `find`, `split` and `replace` compared at
  every byte, which made a 64 MB log slow, and `fmt::index_of` copied the
  rest of the text on each call. Both fixed; `find` takes a start position.
  CSV with a byte-order mark, a JSON number too large for a float, ISO
  times with fractions and offsets, title-casing after a non-ASCII letter.
  All fixed.
- Asked for by more than one agent and since added: `match mut` (change a
  variant's fields where they are), `return` and `fault` as an arm of a
  `match` used as a value, `for (k, v) in ...`, `try_int` and `try_float`,
  arguments to `caudle run`.
- Asked for and not yet there: anonymous functions that can use the
  variables around them (both builders wrote a named function for every
  `sorted_by` and `map`, and the port could not use `filter` or `any` at
  all); an optional type (the port used `""` and `-1` to mean "none"); a
  result that carries no value (30 `return ok(true)` lines in the port);
  `match` on numbers and text; default arguments.
- Where Python was shorter: loading JSON into structs (about 200 lines
  against 45, field by field) and exceptions (a `?` at each level).
  Where it was not: undo was `push(history, state)`, and whole states
  compare with `==`.

### Round three: after anonymous functions

Before round three the language gained functions written in place
(`|x| x + n`, copying in the variables they name). Two Opus agents were
given that build: one to write a spreadsheet engine, one to break the new
features.

| | What it showed |
|---|---|
| Spreadsheet engine | 2,450 lines, 255 definitions, 41 formula functions, dependency-ordered recalculation, undo, CSV and JSON files; 46 tests with 256 `expect`s; a 140-command script printed the same in every way of running; nothing left unfreed |
| Its benchmark | 200 by 200 cells, 1,000 edits with recalculation (9.65 million evaluations): 4.1 to 4.5 s as a release build, 14.8 to 15.0 s in Python 3.9. Entering 40,000 formulas: 65 to 78 ms against 383 to 399 ms. |
| Bug hunt | 6 bugs in about 120 written programs, 170 checker probes and 51 generated programs (1,800 functions); no memory error, no block left unfreed, no difference between ways of running |

The benchmark's 3.4x over Python is the smallest margin measured so far.
The agent's own timers and `sample` put about 30% of the time in map
lookups and 18% in reference-count drops: the program keeps its cells and
both dependency directions in maps and looks each up several times per
evaluation. Nothing was done about that yet. The agent also could not tell
which of its functions were hot, since the profile showed only numbered
names; built programs now keep each function's name.

What round three found, and what was done:

- Nine bugs between the two agents, none a wrong result from a program as
  written. The one that could change a program: `caudle mv` did not see the
  parameters of functions written in place, so a rename could make a name
  mean the parameter. The one that cost the most time: a test reaching a
  nested function written in place passed but stayed "pending" and was
  rerun on every write. Also: compiling failed when a function written in
  place called the function holding it; 17 values in such a function
  crashed the interpreter instead of being refused; a name bound by an arm
  of a `match` used as a value did not hide a definition of that name;
  `xs[0] = 4` was refused on an arm's name in `match mut`; a wanted result
  type was not passed into the body (`|x| []`); two misleading messages.
  All fixed, each with a test.
- A failed `expect` showed its two sides only for numbers and text. It now
  shows any value, written as it would be in a program.
- Added since round two, and so not in the agents' build: a result with no
  value (`-> result`, `ok()`), `option[T]` with `some` and `none`, `match`
  on numbers and text, sorting floats, `split_once`, `mean`, `median`,
  `percentile`. Added because of round three: functions written in place
  inside functions with type parameters, a parameter that reuses a name
  from around it, `ok_or`, `round_to`, `int_entries`, `sum_by_float`.
- Calling a function value was made cheaper after measuring it: `map` and
  `filter` over 40 million items took 0.28 s and now take 0.13 s; the same
  work as a hand-written loop takes 0.03 s.
- Asked for and not there: an arm of a `match` used as a value that is
  more than one expression; taking a tuple apart in a parameter
  (`|(k, v)| ...`) or in a nested `for`; calling what a call or a field
  gives without naming it first (`table[name](x)`); built-in functions as
  values; a map whose key type is a type parameter; default arguments.

## Round four: a bytecode VM, and a hunt through the newest features

Two agents again, on the build that had options, results with no value,
`match` on numbers and text, and functions written in place.

The builder wrote a dynamically typed scripting language: lexer, parser,
compiler to 57 bytecode instructions, a VM with closures and `try`/`catch`,
46 native functions, 94 tests. It then profiled and optimised it against
CPython 3.9 (wall seconds, best of 7; the larger sizes are the fairer
comparison because CPython takes about 15 ms to start and this about 3):

| benchmark | first version | after optimising | CPython | at 10x size: VM / CPython |
|---|---|---|---|---|
| fib(27) | 0.104 | 0.074 | 0.052 | 0.61 / 0.26 |
| loop, 3M | 0.386 | 0.149 | 0.187 | 1.26 / 1.53 |
| sieve, 200k | 0.110 | 0.072 | 0.048 | 1.15 / 0.33 |
| sort, 100k | 0.050 | 0.041 | 0.049 | 0.28 / 0.25 |
| string building | 0.392 | 0.076 | 0.073 | 0.58 / 0.46 |
| word counting | 0.211 | 0.130 | 0.114 | 1.15 / 0.83 |

So an interpreter written in Caudle is about level with CPython on some
work and 2 to 3.5 times slower on calls and list indexing. This is the
least favourable result so far. Where the time goes in the sieve: about 40%
reference counting on values moved around the VM's stack, 25% the dispatch
loop, 14% bounds-checked list access, 6% allocation. Every enum value with
fields is a counted block, so a boxed `Value.Int(n)` costs an allocation;
the agent could not write an unboxed tagged value. That is the ceiling.

After the round, release builds were changed to put the hottest runtime
functions (reference counting, list indexing) into the code that calls
them. The same VM, rebuilt, at the 10x sizes: fib 0.36 s (CPython 0.26),
sieve 0.92 (0.33), loop 0.89 (1.59), word counting 0.80 (0.82). So level
or ahead on two and still 1.4 to 2.8 times behind on calls and list
indexing, where each boxed value costs an allocation.

The hunter ran about 640 programs every way a program can run, with
reference-count checking on. No two ways of running disagreed, nothing
leaked, nothing was used after being freed.

What round four found, and what was done:

- Nineteen bugs between the two agents. One could give a wrong result:
  `show --stored` wrote a name without its leading `::`, and putting that
  text back could bind the call to a nearer definition of the same name.
  One broke a database: a function called `none` made the library fail its
  own checks. Two refactorings could change behaviour: `add-param` passed
  the parameter of a function written in place when it had the same name
  as the outer one, and `rm-param` dropped an argument that would have
  stopped the program. All four are fixed.
- The scope `std` could be written to, and `show --all` leaves it out, so a
  program could not be rebuilt from its own listing. `std` is now the
  library's alone.
- A test that called `exit(0)` passed. It now fails.
- A failed `expect` now shows two texts compared for order, bigs, both
  sides of `!=`, bytes that are not UTF-8, `nan`, and cuts a long value
  once.
- `none`, `[]` and `err(...)` take their type from a later item of a list,
  the other branch of an `if`, or a later argument. Character literals work
  as arms of `match`.
- Adding to a text variable (`s += more`) copied the whole text each time.
  It now adds in place when nothing else holds the text: 200,000 additions
  took 0.6 s; 2,000,000 now take 0.09 s.
- Also fixed: a type parameter could be bound to nothing; `round_to` at the
  edges; a 20,000-arm `match` generated gigabytes of C; `mv --dry-run` for
  scopes; three messages.
- Done after the round: an arm of a value `match` may have `let` lines and
  calls before its value; a type parameter that only the result mentions
  (`fn fail[T](...) -> result[T]`); every unread result gets its note;
  compiled loops over `range(a, b)` count instead of building a list.
- Not fixed: `min`/`max` of floats with `nan` depend on order; a `match` on a subject
  that holds a call is refused.
- Asked for and not there: `?` and `mut` parameters in functions written
  in place; named constants; unboxed enum values.

## Round five: a text toolkit, and a hunt through the commands

The builder wrote a regular-expression engine (parser, backtracking VM,
search, find-all, replace with groups), a Markdown-to-HTML converter, a
Myers diff with unified output, and a command line over them, with 45
tests. About 1,000 random patterns were checked against Python's `re`.
Timings against Python 3.9 on a 40 MB text, a 12 MB Markdown file and two
40 MB files to diff (seconds, best of 2):

| case | first version | after optimising | Python |
|---|---|---|---|
| grep, a literal word | 0.92 | 0.09 | 0.14 |
| grep `\b\w+@\w+\.com\b` | 1.54 | 0.34 | 0.36 |
| grep `\d{4}-\d{2}-\d{2}` | 0.96 | 0.15 | 0.33 |
| grep `(foo\|bar)baz` | 2.28 | 0.19 | 0.25 |
| grep `^[a-z ]+$` | 1.10 | 0.17 | 0.27 |
| grep -o `[0-9]+` | 1.22 | 0.22 | 0.59 |
| replace `(\w+)@(\w+)\.com` | 4.58 | 0.52 | 1.00 |
| Markdown (against a Python port) | 0.16 | 0.17 | 1.32 |
| diff (against difflib) | 0.45 | 0.23 | 3.21 |

The first version of the regex engine lost every case to Python's C engine
by 2 to 7 times. It wins them after the agent added prefilters and a
single-instruction greedy loop: algorithmic work, not a faster language.
The agent's build did not yet inline the runtime's hot functions, which it
named as half of the remaining regex time. Markdown and diff were ahead
from the start, but those compare against Python code, not C.

The hunter ran about 850 programs, 220 of them through random sequences of
`mv`, `add-param`, `add-field` and `replace`, checking output and
read-back after each.

What round five found, and what was done:

- Twelve bugs between the two agents. The serious one gave wrong results:
  inside a scope, a variable anywhere in a function with the same name as
  a definition sent every other use of that name in the function to the
  top-level definition instead of the nearest. Names now follow where the
  variable is actually in scope.
- `add-param` accepted a parameter name that hid a built-in the function
  calls, changing what the program printed. `rm ::` deleted the library.
  Both are refused.
- `none` and `[]` were typed by a neighbour only at the top level and only
  on the right of `==`. They now are one level down (`[[none], [some(1)]]`),
  in map literals, and on either side.
- Adding to a text was still quadratic in the interpreter, and in compiled
  code for `s = s + a + b`. Both add in place now: a million additions in
  the interpreter went from about 9 s to 0.24 s.
- `exit` made the leak report count everything still live. A failed
  `expect` wrote escapes and floats that are not valid in a program. A test
  calling `exit(3)` "stopped without saying why". `rm-param` counted an
  in-place function's own parameter as a use. `mv` refused the names
  `map`, `list` and `text`. All fixed.
- Added because of round five: one arm for several variants
  (`Add(a, _), Sub(a, _) { ... }`).
- Held up with nothing found: adding to text with every kind of other
  holder; `mv` in all its forms; `add-field`; `replace`; `match` on values
  with 600 arms; contexts; which tests rerun; every way of running.
- Asked for and not there: named constants (asked for twice); `?` on an
  option; `break` in an arm of a value `match`; `rm-field`; `add-param`
  stopping partway up a chain of callers or crossing a function used as a
  value; where a fault happened, in a built executable.

## Round six: a SQL database engine, and a hunt through the newest features

The builder wrote a relational engine: typed tables with NULL, a B+ tree
index, a parser for a SQL subset (joins, GROUP BY and HAVING, ORDER BY,
LIMIT, UPDATE, DELETE, DISTINCT), a planner with predicate pushdown, index
use and hash joins, an executor, save and load, and 37 tests. Results match
sqlite3 on every benchmark query. Timings on 300,000 users and 300,000
orders, release build, against Python's `sqlite3` in memory and, for three
queries, plain Python with lists and dicts (ms, median of 3; the machine
was noisy, about 30% on runs under 20 ms):

| statement | first version | after optimising | sqlite3 | plain Python |
|---|---:|---:|---:|---:|
| load, 600 INSERTs of 1000 rows | 352,200 | 170 | 220 | |
| CREATE INDEX | 47 | 15 | 34 | |
| 1000 point lookups | 9.2 | 3.8 | 3.2 | |
| COUNT/AVG with a WHERE | 35 | 17 | 7.8 | 17.6 |
| GROUP BY city with HAVING | 39 | 36 | 65 | 56 |
| JOIN, filter, ORDER BY, LIMIT 10 | 30 | 12 | 4.9 | 74 |
| JOIN with COUNT/SUM | 85 | 42 | 129 | |
| LIKE '%77%' | 32 | 20 | 9.1 | |
| ORDER BY ... DESC LIMIT 5 | 177 | 13 | 7.7 | |
| LEFT JOIN ... IS NULL | 217 | 146 | 132 | |
| UPDATE | 52 | 5.7 | 4.4 | |
| DELETE | 39 | 19 to 34 | 8.5 | |

So against sqlite, a C engine, this is 1.5 to 3 times slower on scans and
filters and faster on hash aggregation and the large join; against plain
Python it is level on a filtered count and ahead on the other two. About
30% of the remaining time is allocation and freeing.

The first version took 352 seconds to load. The cause was the language's
own semantics working as designed: a copy of the table was held while rows
were pushed onto the original, so every push copied every row. Nothing
warned. The agent found it with a profiler. `CAUDLE_COPY_STATS=1` now
reports how much was copied this way, and the reference says what to look
for.

The hunter ran about 1,330 programs, 1,080 of them generated, every way a
program can run. Nothing differed between ways of running and nothing
leaked.

What round six found, and what was done:

- Fourteen bugs between the two agents, all fixed. Two gave wrong results.
  A function written in place did not copy in a variable read only by a
  `let` line of an arm, so the name fell through to a definition of the
  same name (new with arm `let` lines, added after round four). And `::name`
  for a top-level constant or context read a variable of that name
  instead; `show` and `show --stored` also dropped the `::`, so a listing
  could put back as a different program.
- The reference's own example of constants was refused: an arm could not
  name a constant in another scope. An arm naming a variable that hid a
  constant was compared with the variable.
- The interpreter still built the whole list for a loop over `range`.
- A call typed only by its result did not wait for a neighbour's type as
  `none` and `[]` do, and could not stand for a plain `result`.
- A false note about a stored value for a variable given a fresh value
  after being stored.
- Not changed: `exit` prints no reference-count report (it did, and
  counted everything live as leaked; neither is right, and freeing on
  `exit` is not done).
- Done after the round: `?` inside a function written in place (asked for
  in four rounds) returns the error from it; `::f()` beside a variable `f`
  holding a function reads back, and a rename reaches uses written
  `::name`.
- Asked for and not there: generic structs; constant lists and maps;
  moving a value out of a field;
  statements other than `let` and calls before an arm's value;
  multi-line text literals; a name with a reserved word as a part
  (`ty::int`).

## Round seven: a path tracer and n-body run, and a hunt through round six's changes

The builder wrote a path tracer (spheres, planes, triangles; diffuse,
mirror and glass; a bounding-volume hierarchy; its own random numbers; PPM
output) and a five-body leapfrog simulation, with 12 tests. Every way of
running gave byte-identical output, which also matched its Python and C
(`-O2 -ffp-contract=off`) versions bit for bit; nothing leaked. Times as
the agent measured them (ray tracer 200x150 at 32 samples; n-body 5,000,000
steps):

| version | ray tracer | n-body |
|---|---:|---:|
| Python 3.9 | 53.25 s | 41.84 s |
| Caudle, as first written | 1.19 s | 0.66 s |
| Caudle, optimised by hand | 0.56 s | 0.55 s |
| C -O2 | 0.22 s | 0.22 s |

So 75 to 95 times faster than Python and 2.5 times slower than C, and the
straightforward version was 5.4 times slower than C until the agent
rewrote vector code as scalars by reading disassembly. Its profile showed
why, and two of the causes were the compiler's, not the program's:

- Every call counted each argument up and down again, even when nothing
  in the call could change it. An argument read from one of the function's
  own variables is now lent as it is. Measured here on the agent's
  *first* version of the ray tracer: 1.15 s before, 0.59 s after, with no
  change to the program; its hand-optimised version went from 0.62 s to
  0.53 s.
- A record written in full was zeroed first (about 5%).
- `x.a = ...; x.b = ...` checked ownership of `x` for each line. Adjacent
  writes of numbers to fields of the same thing now share one check:
  n-body 0.55 s to 0.41 s.

- Making and freeing a small record now takes from and returns to its
  free list in line, without a call: the first version of the ray tracer
  0.59 s to 0.51 s, for an executable about 15 to 30% larger and a build
  about 20% slower (the round-six SQL engine: 3.0 s to 3.6 s).

After these, measured here: ray tracer 0.53 s, n-body 0.41 s, against C at
0.22 s for both (the agent's figure), so about 2.4 and 1.9 times C. What
remains is allocation of small structs (a three-float vector is a heap
block) and bounds and ownership checks inside loops.

The hunter ran about 1,650 programs, 1,500 generated with an oracle for
the expected output. `?` inside functions written in place, result-only
type parameters and range loops held up with no wrong result and no leak.

What round seven found, and what was done:

- Fifteen bugs between the two agents. The one wrong result (`::f()`
  calling a variable `f`) had been fixed between the build the agent was
  given and its report.
- Fixed: a constant naming itself crashed `put`; `add-param --dry-run` and
  `replace --dry-run` did not check the write they described; a context
  hidden by a variable could not be set or changed as `::name`;
  `add-field --default '::name'`; `[]` inside `ok(...)` or `some(...)` not
  typed by a neighbour; the copy report counted a map as 16 items; false
  stored-then-changed notes in loops, before `return`, and across
  branches; the message for an arm a variable keeps from being a constant.
- Not fixed: the interpreter keeps a `let` of a finished block alive until
  the function returns, so a later change to what it copied is a real
  copy there and not in compiled code (speed only); no note for a value
  captured by a function written in place and changed afterwards, or for
  a field path stored and then changed; the copy report is not printed
  by a built program that allocates nothing; `min` and `max` with nan
  depend on argument order.
- Asked for and not there: small structs held without a heap block; a
  body of several lines for a function written in place; `clear` for
  lists; `--from` reading a field of a struct held in a variable.

## Round eight: a spreadsheet engine, and a hunt through the new optimisations

The hunter attacked the two compiled-code optimisations from round seven
with about 3,500 generated programs and 30 written by hand, each run five
ways. It found one wrong result: with `xs[i].a = bump(i)` followed by
`xs[i].b = 7`, where `bump` changes `i` through a `mut` parameter, compiled
code wrote the second field to the item at the old `i`. The shared
ownership check is now used only when the first statement's value is plain
arithmetic too. Lending arguments without a count held up against every
case tried (callees changing a context that holds the argument, storing
it, recursion, `x = f(x)`, a later argument changing the variable), with
no leak or use after free.

The builder wrote a spreadsheet engine: a formula parser and printer, 18
functions, a dependency graph with incremental recalculation and cycle
errors, row insertion and deletion with references rewritten, CSV, a
script driver, and 17 tests. Output matched its Python version byte for
byte in every way of running. On 50,000 rows and 200,024 formula cells, as
the agent measured (seconds; Caudle best of 5 on a loaded machine, Python
once):

| phase | Python | Python, same optimisations | Caudle first | Caudle optimised |
|---|---:|---:|---:|---:|
| generate and parse | 4.98 | 4.60 | 0.171 | 0.167 |
| full recalculation | 0.99 | 0.80 | 0.169 | 0.142 |
| 1000 single-cell edits | 99.9 | 53.5 | 4.08 | 0.554 |
| load CSV and recalculate | 6.72 | 6.72 | 0.345 | 0.308 |
| insert 5 rows | 6.36 | 6.16 | 0.437 | 0.387 |

That is 5 to 100 times faster than the same algorithms in CPython (the CSV
rows use a hand-written Python parser, not the `csv` module, so they
compare the algorithm and not the library). The interpreter is about level
with CPython, and `caudle run` is 2 to 3 times slower than a built
program. The large gain on edits was algorithmic (counting along edges
leaving the changed cells; a grid in place of a map). The copy report
found one real copy, 4 MB per row insertion.

Bugs from the builder, all but one fixed: `reduce(ps, ok([]), ...)` was
accepted and then failed to read back; a `replace` leaving text that does
not parse was refused with a message about renaming; one arm naming
several constants was stored with its body repeated for each (it is now
one `x == a || x == b` test). Left: `ls` does not mark a function in a
scope that takes a built-in's place there.

Asked for and not there: `rm-field` (again), `replace` with captures,
reading an enum's field without a `match`, matching on tuples, generic
structs, a set type.

## Round nine: a search engine and log analytics, and a hunt through the commands

The builder wrote a full-text search engine (tokenizer with stemming, an
inverted index with positions, AND/OR/NOT, phrases and prefixes, BM25
top-k, a compact saved format) and log reports (group-by, histogram,
percentiles) over 200,000 generated log lines, with 20 tests. Output and
the saved index were byte-identical to its Python version in every way of
running; nothing leaked. As the agent measured, on a loaded machine
(seconds, medians):

| phase | Caudle first | Caudle optimised | Python 3.14 |
|---|---:|---:|---:|
| read and parse fields | 0.047 | 0.046 | 0.047 |
| tokenize | 0.085 | 0.086 | 0.381 |
| index build | 0.080 | 0.075 | 0.262 |
| 1,000 queries | 0.191 | 0.148 | 2.159 |
| save / load | 0.100 / 0.021 | 0.038 / 0.021 | 0.285 / 0.429 |
| reports | 0.185 | 0.075 | 0.207 |
| whole run | 0.75 | 0.55 | 3.90 |
| peak memory | 628 MB | 399 MB | 484 MB |

About 7 times faster than Python 3.14 overall. Where it does not win:
reading and splitting lines is a tie (Python's `split` is C); the
interpreter is about twice as slow as Python 3.14; the first version used
more memory than Python, because with no byte buffer the encoder pushed
millions of one-byte texts; float to text was about 8 times slower than
Python's `repr` (now about 4: the digits are found by halving); sorting
texts 85 ms against 39 ms for 200,000. `percentile` sorted on every call
and was 31% of the first run; `percentiles(xs, ps)` now sorts once.

The hunter ran 620 random sequences of editing commands (about 7,400
commands, each with its dry run, a consistency check, tests, output and
both read-backs) and about 1,500 record-heavy programs seven ways each.
Release builds against the interpreter: nothing found, no leak. The
commands: nine bugs.

- A write could leave the database inconsistent: giving a struct a field
  that holds a function stops any type holding that struct from being
  compared, and code comparing the outer type was not rechecked. Users of
  types that hold a changed type are now rechecked.
- `rm-field` dropped values that could fault (`xs[5]`, `10 / n`) and
  `rm-param` dropped arguments holding `return`, each changing what the
  program does. Both now refuse a value holding a call, an index, a
  division, `?` or `return`, and both accept a function written in place.
- `add-field --dry-run` and `rm-param --dry-run` did not check the write.
- From both agents: `replace` reached into the library; refusals gave
  line numbers of a text nobody sees; `add-param` was always refused on a
  function that calls itself.
- `rm-field` now says that values differing only in the removed field
  compare equal afterwards (it cannot tell whether the program relies on
  that).
- Not fixed: `mv --dry-run` does not run the checks of the real move; a
  struct's only field cannot be removed though `struct E {}` can be put;
  `replace` that leaves a variable unused prints no note.

Asked for and not there: a byte buffer; get-or-insert on a map; map keys
other than int and text; a set; a heap over more than ints; binary search
over texts; an in-place extend.

## Round ten: compression and hashing, and a hunt through round nine's changes

The builder wrote CRC-32, SHA-256, base64, and an LZ77 and Huffman
compressor with its own container format, with 17 tests. Hashes matched
`shasum` and `zlib.crc32`; compressed files were byte-identical to its
independent Python version of the format; every way of running agreed;
nothing leaked. On 20 MB inputs, as the agent measured (MB/s, best of 3):

| operation | Caudle first | Caudle optimised | pure Python | plain C -O2 | Python's C library |
|---|---:|---:|---:|---:|---:|
| CRC-32 | 589 | about 600 | 16.8 | 563 | about 44,000 (hardware) |
| SHA-256 | 273 | about 275 | 0.76 | about 425 | 3,250 (hardware) |
| base64 encode / decode | 183 / 263 | 520 / 620 | 10.2 / 7.4 | | about 1,000 |
| compress (text) | 48 | 64 | 1.4 | | zlib -6: 67 |
| decompress (text) | 167 | 185 | 4.7 | | 900 and up |

So 35 to 360 times the same code in Python, level with plain C on CRC-32,
about 65% of plain C on SHA-256 (the agent puts this on bounds checks), in
zlib's range for compressing and 5 to 20 times behind it for
decompressing. Memory was the weak point: the first version peaked at 300
to 660 MB on 20 MB inputs, because a list of ints is 8 bytes a byte and
`read_file` peaked at over three times the file. The agent got to 70 to
110 MB by keeping input as text and reading it with `ord`. `read_file` now
reads straight into the text (a 60 MB file: 62 MB peak, measured here).
`caudle run` was 2 to 10 times slower than a built program, and the
interpreter about as fast as CPython.

Its two bugs: `show` printed hex and binary literals in decimal (they now
keep their form), and `[]` passed where a text was wanted gave advice that
led to a second error.

The hunter ran about 1,100 generated programs every way and about 1,500
checked database writes against round nine's changes. 560,000 floats
printed as Python's `repr` does; the recheck of types that hold a changed
type matched its predictions in 340 sequences; dry runs always reported
what the real run did. Four minor bugs:

- `percentile` gave nan for `median([1.0, 2.0, inf])`, inf for two values
  far apart, and a misleading fault for a nan `p`. Fixed.
- `rm-field` and `rm-param` refused to drop `some(1)` or a function
  written in place that holds a call. Fixed.
- Changing a field's type from int to text was refused where an untouched
  function prints it through another struct: the stored call named the
  int form of `print`. Stored calls are now worked out again. Fixed.
- Not fixed: a refused `replace` that adds lines gives line numbers of the
  new text, not of what is stored.

Asked for and not there: a byte buffer; operators for bit operations;
list constants; reading a file in parts; a command to change a
parameter's type.

After the round: a list in a local that a loop only indexes (reads items,
writes items, takes the length) has its length and items read into C
locals before the loop, so each access is a comparison and a load. C
could not do this itself, since any write of a number might, for all it
knows, change the list's length. Measured here: a SHA-style message
schedule over a 64-item list, 0.30 s to 0.19 s (plain C: 0.16 s); the
round-ten toolkit's base64 encoding 546 to 934 MB/s, decoding 641 to 742,
compressing 67 to 75; its SHA-256 did not move (281 MB/s), so its distance
from C is the 32-bit arithmetic done in 64-bit ints, not the bounds
checks the agent suspected.

## Round eleven (builder): image processing and numerics

Filters, resize, rotation, labelling with union-find, matrix multiply, LU,
and an FFT with a frequency-domain blur, with 47 tests. Every output was
byte-identical between pure Python and Caudle, floats included, and every
way of running agreed; nothing leaked; no wrong result or crash. As the
agent measured on a 4000 by 3000 image (whole process, with file reading
and writing):

| task | pure Python | Caudle first | Caudle optimised | C -O2 |
|---|---:|---:|---:|---:|
| Gaussian, 13 taps | 130.6 s | 0.58 s | 0.42 s | 0.36 s |
| median 3x3 (sorting network) | | | 0.22 s | 0.14 s |
| matrix multiply, 1024 | 71.7 s | 1.56 s | 0.131 s | 0.124 s |
| LU and solve, 1024 | 38.4 s | 0.057 s | 0.056 s | 0.055 s |
| FFT, 2^20 points, both ways | 9.97 s | 0.074 s | about 0.1 s | 0.07 to 0.11 s |
| FFT blur on 4096 square | 944 s | 6.96 s | 3.14 s | |

So 150 to 600 times Python, and 1 to 1.6 times plain C. Where it loses:
memory (a list of ints is 8 bytes a pixel channel: 345 to 1480 MB against
C's 36 to 345), and, before this round's fix, writing to a list held in a
struct field in a loop, which read the field and tested it for sharing on
every store (5.4 times a local list, in the agent's measurement, and the
whole of the first matrix multiply's distance from C). Lists in struct
fields are now lifted out of loops as locals are: a loop of such writes
measured here went from 0.12 s to 0.05 s.

Its two bugs, both fixed: `--in` given twice used only the last; wrong
arguments to `eprint`, `write_file` and `exit` gave no signature.

Asked for and not there: a byte or 32-bit float buffer; a step in ranges;
swap or tuple assignment; a float's bits as an int; `add-param` that stops
at a function which should make the value; threads.

## Round eleven (hunter): the loop lifting

About 4,240 generated programs, each run five ways and compared on output,
exit status, fault, leaks and copy counts, plus about 60 written by hand
against the lifting of list lengths and items out of loops: every way the
list could change length or identity inside the loop, sharing through
every kind of holder, `mut` arguments of every kind, faults at every
stage with every way of leaving. Nothing broke in built programs. (The
hunt ran on the build before lists in struct fields were lifted; that
part has this repository's own test only.)

Three bugs elsewhere, all fixed:

- The interpreter kept a variable declared in a block alive until the
  function returned, so a later change to a list it had held made a copy
  that compiled code did not (same output, different copy count: all 32
  differences the generated programs found). A block's variables now end
  with the block. Compiled code still lets go earlier, at a variable's
  last use, so the interpreter can still count a copy that a built
  program does not make.
- `const m: int = -0x10` was refused.
- `caudle view` printed `--9223372036854775808` for `-0x8000000000000000`.

After round eleven: a counted loop whose body indexes lifted lists by the
counter itself is written twice. One test before the loop tells whether
the whole range is inside every such list; if it is, the loop runs with
no index tested, and a list the body is certain to write is made this
code's own before the loop rather than tested at every store. Measured
here, `out[i] = a[i] + b[i] * 3` over a million items, 500 times:
0.27 s to 0.12 s (the same loop in C at -O2: 0.19 s).

## Round twelve (hunter): the newest features

About 5,300 generated programs, each run five to seven ways with leak,
use-after-free and copy-count checks, against lists in struct fields
lifted out of loops, bit operators (7,500 expressions against Python's
precedence and values), constant lists, `range_step` and `swap`, block
scoping in the interpreter, and detached comments. The two riskiest
changes, the field lifting and the interpreter ending a block's
variables, held up completely: no use after free, no leak, no
disagreement, a built program never copying more than the interpreter.

Seven bugs, mostly small. Fixed: `range_step` never ended when a step
would pass the largest or smallest int (the value wrapped round);
`match x & 3 { ... }` was refused as holding a call; a comment above a
`scope` line was lost without a note; `x <<= 1` was not understood.
Not fixed: a comment at the end of a one-line definition, inside a call's
arguments over several lines, after an operator that continues a line,
or between `}` and `else` is dropped without a note; a bad constant is
reported a second time against the function that uses it; with several
files, the note about a detached comment gives a line in neither.

## Round twelve (builder): a scripting-language toolchain

A lexer, Pratt parser, resolver, constant folder, bytecode compiler,
peephole pass, stack VM with closures and its own mark-and-sweep heap,
and a disassembler: 330 definitions, 98 tests. The same toolchain written
in Python gave byte-identical output and listings on 34 scripts; every
way of running agreed; the round trip was exact. As the agent measured
(best of 3 to 5, running scripts in its language):

| benchmark | Caudle first | Caudle optimised | same toolchain in Python | Python 3 running the program itself | Lua 5.5 |
|---|---:|---:|---:|---:|---:|
| fib(30) | 0.230 s | 0.127 s | 7.98 s | 0.134 s | 0.028 s |
| loop to 20 million | 1.347 s | 0.382 s | 38.2 s | 0.413 s | 0.044 s |
| quicksort, 200,000 | 0.645 s | 0.374 s | 20.5 s | 0.289 s | 0.058 s |
| closures | 0.227 s | 0.207 s | 10.5 s | 0.169 s | 0.084 s |
| word count, 500,000 | 0.349 s | 0.260 s | 9.96 s | 0.192 s | 0.073 s |

So a VM written in Caudle is 30 to 100 times the same VM in Python and
about level with CPython itself, which is a VM in C: 3 to 9 times behind
Lua, and 3 to 5 times behind the agent's C core loop. The reason it gives,
from profiles: every `Value.Int(n)` is a heap block (30% of the first
version's time was making and freeing them), and after it kept ints in a
separate list, dispatch and list pushes and pops on the two stacks. A
`match` on constants is an `if` chain, so arm order mattered (10%).

Its bugs: a constant list of more than 16 items was reported as never
freed, and was made once for each function using it rather than once
(fixed); the SPEC said a function held in a field must be put in a `let`
to be called, which the tool does not require (fixed). Not fixed:
`replace` that inserts a line in two places lists unchanged lines as
removed; `ls` does not mark a scoped function that takes a built-in's
place.

Asked for and not there: nested and tuple patterns; struct update;
generic structs; enum values without a heap block; truncating a list;
`map_err`; a jump table for `match` on constants; statistics when a
program ends by `exit`.

## Round thirteen (hunter): unchecked counted loops and `?` on options

About 5,400 generated programs, each run seven ways and through both
read-backs, plus about 70 written by hand. The loop change gave the
interpreter's output, fault, fault index and earlier writes in every
case (ranges negative, reversed, empty, at the int limits; bounds with
effects; lists shrunk, reassigned or stored elsewhere in the body), and
no leak or use after free turned up. Five bugs, all fixed:

- `o?` returned the user's own variable when one was named `none`.
- A function written in place inside such a loop was written twice in
  C, so `build` failed (53 of the first 400 generated programs).
- `(match ... { none { none } })?` was refused: the stored form lost its
  brackets, and the `none` could not be typed where a type was given.
- A shared list was copied before the loop even when the loop stopped
  (a fault, `exit`) before its first write; the interpreter copies none.
- An empty loop over a list in a shared struct's field copied the struct.

After round thirteen: in a program that is all compiled code, a value of
an enum whose variants have at most one field is held in its word (a
list's item, a struct's field, a map's value) when the field is a number
that fits in 57 bits; otherwise it is a block as before. Measured here,
pushing and popping `Value.Int(n)` on a `list[Value]` 150 million times:
0.76 s to 0.40 s (the same loop on a `list[int]`: 0.27 s). It did not
move the round-twelve scripting VM, which had already taken its ints
out of its `Value` lists and whose `Value` has variants of two fields.
Not covered: floats, text and larger numbers in such an enum, enums with
a variant of two or more fields, and structs in lists, each still a block.

## Round fourteen (builder): a logistics simulator on lists of structs

A road network, Dijkstra, trucks with a state enum, an event queue for a
simulated week, statistics and CSV: 60 definitions, 26 tests, written
too in Python and C. Byte-identical to Python on the first attempt;
every way of running agreed; nothing leaked. As the agent measured
(best of 5; this ran on the build before small enum values were held
in their words):

| | small | large | event-heavy |
|---|---:|---:|---:|
| C -O2, same algorithm as the final Caudle | 0.06 s, 4.0 MB | 1.72 s, 15.0 MB | 0.18 s, 36 MB |
| Caudle, as first written | 0.30 s, 5.9 MB | 7.16 s, 25.0 MB | 0.63 s, 71 MB |
| Caudle, after ten steps of tuning | 0.10 s, 5.9 MB | 2.43 s, 24.5 MB | 0.29 s, 94 MB |
| Python 3.9 | 1.75 s, 15.5 MB | 39.5 s, 35.2 MB | 6.96 s, 142 MB |

The finding is the one earlier rounds pointed at, now measured: the
program as anyone would write it, with lists of structs and a heap of
structs, was 3.2 times C, and 5.4 of its 7.16 seconds was one block per
struct. Getting to 1.4 times C meant giving the natural data up for
packed ints and one list per field, and memory stayed 1.6 to 2.6 times
C. Of what remains against C, bounds checks are about a quarter. A
scattered read of a struct's field is 4 times C (210 ms against 52 ms
for 50 million): each struct is its own block.

Bugs, all small: a program ended by `exit` printed no block count (it
now says why); `clear` threw the list's room away (it and a new
`truncate` keep it). Not fixed: `rm-param` leaves a caller's variable
unused without saying so; a `var` only ever assigned is not noted; a
definition that takes a library function's place gets no note.

Asked for and not there: structs held in a list without a block each;
generic structs; a heap of anything but ints; `sort_by` with a function
written in place; `add-param` for a `mut` parameter.

After round fourteen: in a program that is all compiled code, a function
with type parameters is written once for each choice of types it is
called with, so every value in it is held and counted as its type is
(before, one version served every type, told at run time which values
were counted). Measured here, an insertion sort of 20,000 ints written
with a type parameter and a comparison function: 0.59 s to 0.23 s (the
same sort written for ints, comparing in line: 0.13 s; what is left is
the call through the function value). The round-twelve VM and the
round-fourteen simulator give the same output built this way.

Then: where a call gives a named function, or one written in place that
copied in at most two variables, the copy of the called function made
for that call calls it by name, so the C compiler can put it in line.
The same sort: 0.21 s to 0.14 s, level with the one written for ints
by hand (0.59 s before either change).

Structs of numbers without blocks (release builds). A struct whose
fields are all ints, floats and bools (up to sixteen) is held as those
numbers in variables, parameters and results, and a list of them holds
the fields themselves; a block is made only where one is stored in a
struct field, a map, an option or the like. A function handed to a
type-parameter function by name is now called in its own typed form.

- First try, lists only (items still blocks when taken out): the field
  loop went 0.06 s to 0.01 s, but the round-fourteen simulator as first
  written got slower, 9.4 s to 11.2 s, because its heap of structs moved
  whole items and each became a fresh block. Left off until the rest was
  done.
- With variables, parameters and results held as numbers too: the same
  first-written simulator, large run, 7 to 9 s (loaded machine) to 2.8 s,
  with 91,632 blocks made on the small run where there were 4.2 million.
  The agent's hand-packed final version takes 2.3 s, and the C it wrote
  about 2.2 s, so the plain way of writing it is now within a third of
  the hand-packed one.
- Output of the simulator (three argument sets), the scripting machine
  (34 scripts) and the toolkit unchanged; nothing left unfreed.
  `CAUDLE_NARROW=1` builds the old way, for comparing.

## Round fifteen: a hunt through small enum values, `truncate` and `clear`

One agent, about 3,700 generated programs and 40 written by hand, each
run seven ways (interpreter, both mixes, warm, built, and both
read-backs). Output, exit status and first fault agreed everywhere, and
nothing leaked. It found two faults of cost, not of result:

- A variable holding an enum value kept out of the heap, passed to a
  `mut` parameter and changed there by `match mut`, was copied on every
  call in a built program (2,000 pushes copied two million items; the
  interpreter copied none). The variable was shared with the block lent
  to the call; it is now moved into it and back. Fixed, with a test.
- `build` of a 362-line `main` took 83 s on the build it tested. On the
  current build the same program takes 1.9 s, and 40 and 120 repeats
  take 0.6 and 1.9 s; the typed copies of type-parameter functions,
  made after that build, are the likely reason. Not otherwise changed.

From its notes on the reference: `truncate`, `clear`, `swap` and
`extend` are now in the list of what changes a value, and
`-9223372036854775808` can be written (it was refused as not fitting).
Left as they are: a `context mut` of an enum type has no literal to
start from, and `match mut` on a context goes through a parameter.

Structs with type parameters. Asked for by the round-six and
round-fourteen builders (each wrote the same struct or helper several
times over for different types). `struct Entry[K, V] { key: K, value: V }`;
a type names it with its types (`Entry[text, int]`), and a value is
written as before, its types worked out from the fields or from the type
wanted there. The same in the interpreter, both kinds of build and the
read-backs; `add-field`, `rm-field` and `mv` work on them unchanged. One
whose fields are all numbers for the types given (`Span[int]`) is held
as the numbers, like any struct of numbers. Not yet: enums with type
parameters.

Comments in the middle of things are kept. A comment among a call's
arguments or a list's items over several lines, after an operator that
continues a line, before `else`, between a `match`'s arms, or among a
struct's fields, an enum's variants or a function's parameters was
dropped without a word (rounds twelve and thirteen each noted some of
these). It is now moved above the statement, or joins the comment above
the definition, and reads back the same from there.

Texts of several lines. Asked for by the round-six builder (test
fixtures and usage text were written as long lines of `\n`). `"""` ends
a line, the text's lines follow, and a line starting with `"""` closes
it; the closing line's indentation is taken off every line. `show`
prints a text of two lines or more (and 24 bytes or more) this way,
under the statement it is in; a signature, as `ls` shows a constant,
keeps it on one line.

## Round seventeen: an order book, with containers for any type

One agent, on the build with structs of numbers held as numbers and
structs with type parameters. It wrote a matching engine (limit and
market orders, cancel, amend, partial fills, depth), a container library
(`Heap[T]` with its ordering in a field, `Ring[T]`, `SortedMap[V]`,
`Lru[V]`), a seeded generator, 22 tests, and the same engine in C.

- Everything compiled and passed on the first write, the containers
  included. All five ways of running agreed, with the C, at every size;
  nothing was left unfreed. It found no tool bug.
- Five million orders, median of five:

  | | time | peak memory |
  |---|---|---|
  | Caudle as first written | 0.71 s | 525 MB |
  | C, the same design | 0.22 s | 404 MB |
  | Caudle after its own tuning | 0.35 s | 164 MB |
  | C, that design | 0.18 s | 198 MB |

  So 3.2 times C as first written and 2 times after tuning, in less
  memory than C at the end. (Round fourteen's simulator was 3.2 times C
  as first written on the build of its day and is 1.3 times now; this
  program leans on different things.)
- Where its time went, by its profile: writes through long paths
  (`b.sides[k].vs[top].queue`), each step of which checks that the list
  is this code's own and the index is in range (half the time); and the
  generator, which makes an enum value per command and calls a small
  function that is not put in line (a fifth).
- What it had to find by trial, since nothing shows it: a tuple in a
  list is a block each; an enum value with two fields is a block;
  an argument that builds a struct is built even when it goes unused.
  It asked for a way to see where blocks are made, per line.
- Asked for: a way to hold a place deep in a value without repeating the
  path; tuples and enums without blocks; room set aside in a list ahead
  of time; enums with type parameters; profile by line.
- The refactoring commands (`add-field` ten times, `rm-field`,
  `add-param`, `rm-param`, `mv`, `replace` a dozen times) all did what
  was asked. One trip: a fault trace prints `book::record(b, t)` where
  `show` prints `record(b, t)`, so text copied from a trace into
  `replace` matches nothing.

## Round sixteen: a hunt through structs held as numbers

One agent, about 2,300 generated programs and 30 written by hand plus 44
fault cases, each run six ways (interpreter, both mixes, warm, built,
built the old way). It could not make structs held as numbers, the typed
copies of type-parameter functions, or the moved enum variable fail: no
difference in output, exit status or fault line, nothing unfreed, never
more copies than the interpreter. Covered: structs of 1 to 64 fields,
every list operation, lists changed while looped over, self-referring
calls, sharing through every kind of holder, nan and -0.0, 16 struct
parameters, deep recursion, generics at compound types.

It found one fault, older than this work: a function held in a `mut`
parameter (`fn callit(mut f: fn(int) -> int)`) faulted when called in
compiled code ("called with more than 16 values"), where the
interpreter ran it. The call went to the parameter's address, not to
what it holds. Fixed, with a test.

From its notes on the reference: a struct's limit of 64 fields is now
stated. Its slowest build: a 1,000-line `main` with a hundred typed
copies took 4.7 s against 1.0 s for `warm`.

`run --lines`. The round-fourteen and round-seventeen builders both lost
time finding which line made the blocks or took the time (one read the
machine code). `caudle run --lines` now lists, as the program ends, the
lines it was found on most often and the lines that made the most
blocks, as `show` prints them. On the round-fourteen simulator as first
written it puts 96.7% of 3.9 million blocks on one line, the `Item { ... }`
pushed onto the heap, which is what that builder took a profiler and
several experiments to find. Fault traces print their line with the
same names `show` uses (they printed full names, so a line copied from
a trace into `replace` matched nothing).

`reserve(xs, n)` makes room for `n` more items at once (the round-seventeen
builder filled lists with `repeat` to the same end, for 7% of its time and
a third of its memory).

A struct of numbers given to a `mut` parameter. Holding such structs as
their numbers had made this one case worse: the variable was copied into a
block for every call and read back out of it after. The address passed is
now that of the numbers themselves (the caller's variable, or the block's
own words when the struct sits in a field), and the function works on a
copy it writes back as it returns. A loop of 50 million calls to two small
functions that change a struct went from 0.28 s to 0.04 s (0.13 s before
structs were held as numbers), with no blocks made. The order book and the
simulator do not pass number structs this way and are unchanged.
The standard `random::Rng` is such a struct: 30 million `random::below`
draws went from 0.27 s to 0.10 s.

Enums of numbers. An enum whose variants hold only numbers, some of them
two or more (`Cmd.Limit(id, side, price, qty)`), is now held as its
numbers like a struct of numbers: which variant, then the fields. (With
one field at most an enum was already held in a word or two.) The
order book's blocks fell from 3.26 million to 1.26 million for two million
commands; its time did not change (0.31 s for five million, C 0.17 s on the
same loaded machine), so allocation was not what it was waiting on. A loop
that makes and matches 100 million values went from about 0.25 s to 0.04 s.
One cost, measured: such an enum stored in a field or a list of blocks is a
block even for a variant with no fields, which used to be shared; the
simulator makes 72,177 blocks where it made 69,948, with no change in time.

Enums for any type. `enum Tree[T] { Leaf, Node(left: Tree[T], value: T,
right: Tree[T]) }`: the last place a type could not be a parameter, and
what three builders worked around with an `option` in a struct. A variant
is written with no types, as before; one that holds nothing of the type
(`Tree.Leaf`) takes it from where it goes, the other side of `==`, or the
other fields of the variant it is put in, and asks for a written type when
nothing says. All ways of running agree on the new tests, and both stored
forms read back.

Tuples of numbers. A tuple whose parts are all numbers (`(int, int)`, the
usual way to return two things) is held as its numbers in variables,
parameters and results: a function that returns one makes no block. A loop
of 200,000 calls to a function returning a pair made 200,156 blocks and
now makes 154. A list of such tuples still holds a block for each, because
the runtime's own functions (`entries`, `enumerate`, `zip`) make and read
those lists. The simulator, the order book and the virtual machine give
the same output as before and make the same number of blocks: none of them
returns pairs on a hot path.

Round eighteen (hunt on the new surface: generic structs, text blocks,
kept comments, `reserve`, `--lines`). About 2,300 generated programs:
no way of running disagreed with the interpreter, nothing leaked. Twelve
bugs elsewhere, all fixed except as noted:
- `mv Entry T`, where a user of `Entry` has a type parameter `T`, left a
  database nothing could open. Now refused, like a clash with a variable.
- A long text as the value of an arm of a `match` used as a value was
  stored as a block squeezed onto one line, and `put` refused its own
  output.
- A function calling itself with ever deeper types (`nest(W { v: x })`)
  took 50 s and 2 GB to build: 0.3 s now.
- `rm-field` on the only field using a type parameter failed with a
  message about a `T` that was not there; it now says what it will not do.
- `add-param --from Req.zone` ignored parameters of type `Req[int]`.
- `W { s: [], n: 1 }` was refused where `W { n: 1, s: [] }` was not; and
  `x == S { f: none }`, `contains(xs, S { f: none })` got no type from the
  other side.
- `run --lines` printed nothing when the program ended by `exit` or a fault.
- With `CAUDLE_RC_CHECK`, freeing reserved room touched all of it.
- A comment after a closing `"""` went to the next statement, or was lost
  after a constant's.
- `view` left out a struct's type parameters.
Not changed: a type parameter is still not worked out from the result
wanted (`let a: list[int] = id([])`); a comment on a `scope` line becomes
the next definition's.

Round nineteen (builder: a spreadsheet engine with a generic AVL tree,
145 definitions). Generic enums and structs "checked and passed their
tests on the first put"; all ways of running agreed; nothing leaked.
Bench against C: first-written 4.00 s, tuned 1.27 s, C 0.42 s (3.0x).
One bug, and a bad one for a new tool: the time half of `run --lines` was
wrong. It used a profiling timer, whose signal macOS delivers only when
the program next enters the kernel, so the samples piled up on whichever
line touched new memory (a cheap map insert got 97% of a program that
spends its time in a recursive search), and most samples of a program that
touches none were lost. The builder found it by checking against `sample`.
A thread now looks at the position every millisecond instead, and the
position is written so that the C compiler cannot move the writes out of a
loop. The same program now shows 97% in the search; the simulator's profile
changed too (the heap's sift-down, not its `push`). The blocks half was
right throughout and is what the builder tuned by. Wishes not acted on yet:
`ok(...)`/`some(...)` of a float makes a block; `else name` in a `match`;
`clear` for maps; names of generic instances in a profiler (`tn_f246i0`).

Floats in enum values. The spreadsheet's `Value.Num(x)` was a block every
time it was stored: a small int in a one-field variant was already kept in
the word, a float was not. A float whose last seven bits are zero (every
whole number up to 2^46, halves, quarters; not 0.1 or 1/3) is now kept in
the word too. The spreadsheet bench makes 5.35 million blocks where it made
9.93 million; its time went from 1.08 to 0.99 s of user time (C 0.39 s),
so, as with the order book, the blocks were not most of the gap.

Round twenty (hunter, aimed at the day's representation changes: enums and
tuples of numbers, `mut` parameters by address, generic enums; about 2,350
generated programs in five ways of running, the built one with reference
checks). No wrong value, aliasing, leak or use after free in any of it.
What it did find was elsewhere. Fixed: a build that never ended and took
13 GB for a function over `Nest[(T, T)]` inside `Nest[T]` (types that
double at each call passed the depth limit long after memory ran out; the
limit is now on size); a variant with no fields took its type from a
neighbour only when the neighbour came first or was wholly typed
(`Chain.End == Chain.Link(2, Chain.End)`, `[Chain.End, Chain.Link(..)]`,
`Pair.Two(some(Chain.End), some(Chain.Link(..)))` were refused); two
messages. Not fixed: a list of number structs read through a generic
function or handed to a function value makes a block per item, more than
before the change (308 against 108 in its example; `map`/`filter` about
twice as many), so "a built program makes fewer blocks" is not true there;
a release build of a recursion that never ends loops for ever where the
interpreter faults (the C compiler makes a loop of it; the spec now says
so); a type parameter is not worked out through a generic call from a
written type; `struct S { me: S }` is accepted.

After round twenty: `==` of two values kept as numbers compares the numbers
(the generic `cnt[T]` of the hunter's example made 207 blocks, now 7). The
other half of that finding, a block for each number struct handed to a
function value, was measured and left: 90 million such calls over a list of
a million structs take 0.22 s in both representations, and the new one
peaks at 35 MB against 59 MB. More blocks counted, none of it time.

A type parameter is worked out from where a call is used when its
arguments say nothing of their type (`let a: list[int] = id([])`,
`tw(Pr.Both(1, 2), Pr.Left(5))` into a written `Two[..]`): both hunts of
rounds eighteen and twenty reported it. Arguments that do say their type
still decide first, so `return first(["a"])` from an `int` function is
still reported at the `return`.

The order book against C, looked at again (0.25 s against 0.14 s): C
compiler flags change nothing; putting the generator's nested one-number
struct into its parent by hand gains 4%; the time is in `fill` and `rest`,
which reach a price level through two lists and three structs on each line.

Round twenty-one (builder: a regular expression engine, Pike-style, with a
grep/extract/log-statistics tool over it; 106 definitions, 99 regex cases).
All ways of running agreed, nothing leaked, no compiler bug; two modules
"went in with no errors" and the refactoring commands all worked. Speed, on
its bench: C 0.45 s, first-written 1.25 s (2.8x), tuned 0.36 s. But the
tuned figure includes two changes to the algorithm; C given the same two
runs in 0.18 s, so like for like the tuned program is 2x C, and getting
there "meant turning clear code with thread structs into manual index
arithmetic ... and a hand-inlined copy of a function". The builder's
judgement: in Rust or Go the first version would probably have been within
1.5x of C without that. Its first wish is the one every builder has had: to
work on a list held in a struct field without paying for the way there on
each write.

Acted on:
- `run --lines` measured development code, some thirty times slower than a
  built program on tight loops and not evenly: it gave two `swap` lines 3%
  each where taking them out of the built program saved 19%. It now builds
  the program as `build` does, keeping its position, and measures that.
  On the first-written regex tool it now puts 21% on `clist = nlist` (the
  freeing of the old list of threads), which the old report did not show.
- `exit` ends a function that returns a value, as `fault` does.
- A loop that indexes several lists held in one struct has them all read
  into C locals (it was one list for each struct): 5% on the tuned tool.

Tried and not kept: giving a list's length a C type of its own, so that the
C compiler need not read it again after each write of an item. No
measurable change on the regex tool, the order book, the simulator or the
spreadsheet. With allocation counts, compiler flags and nested structs
already ruled out, the remaining factor of two is the way to the data:
several loads and a check for each `a.b[i].c`, where C keeps a pointer.

The check of each use against a freed block was a test of a flag at every
list access, retain and drop of a built program, whether or not anyone
asked for it. It is now compiled in only when the program is built with
`CAUDLE_RC_CHECK=1` set; and a write of an item of a list of numbers no
longer asks the list whether its items are counted. Together (user time,
before -> after): regex tool as first written 1.18 -> 1.00 s, tuned
0.32 -> 0.27 s (C with the same algorithm changes: 0.18 s); spreadsheet
0.97 -> 0.86 s; order book 0.25 -> 0.24 s; simulator unchanged. The test
suite now compares a checked and an unchecked build of every program
against the interpreter.

A small case that shows what is left: a function with a `mut` struct
parameter that reads and writes two of its lists and a counter, called 205
million times, takes 0.44 s (0.57 s before the above) against 0.07 s for
the same in C. Keeping the struct's address after the first write, by
hand in the generated C, gives 14% more.

Ownership known from one statement to the next. Each write through
`s.buf[i] = ...` asked whether the struct in `s` and then the list in
`s.buf` were this code's alone. The generator now remembers that they are
after the first write, until something could come to hold either (the
variable or a part of it read as a value, handed to a function to change,
given a new value; the end of the block of code; any loop boundary), and
leaves the question out of the writes between. Gains are small: the
spreadsheet 0.86 -> 0.83 s, the first-written regex tool 1.00 -> 0.97 s,
the small case above 0.44 -> 0.40 s. `tests/ownfacts` holds the cases
written to break it (a copy taken, kept by a callee, captured, shared
between two fields, inside loops and branches) and agrees in every way of
running; `CAUDLE_NO_FACTS=1` at build time turns it off.

Round twenty-two (hunter, aimed at the ownership kept between statements):
about 470 hand-written cases and 1,270 generated programs (some 9,200
pairs of writes with nothing but number reads between, and 14,000
write/event/write cases on related paths, straight-line and in loops and
branches). No bug: the built program never printed anything the
interpreter did not, in any way of running, and the copy counts of builds
with and without the optimisation were identical on the 154 programs
compared, which would show a wrongly skipped check even where nothing
printed the value. Two sentences of the spec about copies were misleading
and are fixed.

## Depot and Quiver again, with the standard library

The timed comparisons with Rust above were run before most of the standard
library existed (json, csv, date, fmt, random, and many list and text
functions). To see whether the library made development quicker, both
queues were run again with the current tool: a fresh Claude Opus 5.5
agent each, the same tickets, reference outputs, hidden variants and
brief. Only the Caudle arm was run; the Rust figures are those above.

| | time | lines | tool calls | new work | earlier still passing |
|---|---|---|---|---|---|
| Depot, this run | about 70 min | 10,951 | 468 | 71/72 | 2503/2556 |
| Depot, first Caudle run | 66 min | 11,778 | 338 | 69/72 | 2500/2556 |
| Depot, Rust | 94 min | 14,810 | 383 | 71/72 | 2503/2556 |
| Quiver, this run | about 63 min | 9,715 | 336 | 55/55 | 1485/1485 |
| Quiver, earlier Caudle runs | 53 and 57 min | 12,466 and 12,211 | 251 and 353 | 55/55 | 1485/1485 |
| Quiver, Rust | 64 min | 12,074 | 293 | 55/55 | 1485/1485 |

The library did not make development measurably quicker. Both runs
finished within a few minutes of the earlier ones, and slightly behind
them. Against Rust, Depot is still about a quarter quicker; Quiver, this
time, is level. The programs are smaller (7% and about 20%), which is
where the library shows.

How far to trust the times: one run each; the two developers shared the
machine, which the earlier runs did not; and the machine slept for two
hours during each run's speed ticket (Quiver 55, Depot 70), so those two
tickets are counted as the time the machine was awake (about 4 and 6
minutes) and the totals are approximate. `results-library/` holds the raw
per-ticket figures, in which those two tickets include the sleep. Token
counts were not reported in a comparable form this time.

Where the time went is clearer than the totals. Up to ticket 69 the Depot
run was ahead of the earlier Caudle run throughout (41 minutes against 47
at ticket 54, with Rust at 60). Both runs then lost minutes at the speed
ticket, to copies the developer had written without seeing them:

- Quiver: `let ix = g.indexes[name]`, then a change to
  `g.indexes[name]`, copied the whole index on every node added: 23
  seconds for the ticket's script. Found with the system's profiler, not
  Caudle's.
- Depot: undo kept a copy of the whole state before each command, and
  the command's first change then copied it in full. `run --lines` and
  `CAUDLE_COPY_STATS` found it; the developer rewrote undo as a history
  of commands with a few saved states.

Two changes followed. Compiled code now lets a local go after the last
statement of its block that names it, so a holder that was only read from
(Quiver's case) no longer causes a copy at all: 175 million items copied
and 0.75 s become none and under 0.01 s on a small program of that
shape. And `run --lines` ends with the lines that copied the most, when a
worthwhile amount was copied, so the other kind (Depot's) is named
without a second tool.

The Quiver program is also slower than its predecessors on the hidden
variant of the speed ticket (5.2 s, against 1.4 s on the example it was
tuned on; the earlier run takes 0.8 s). That is the program, not the
language: its shortest-path procedure looks through every node to find
the nearest, and the variant asks for a longer path. `run --lines` puts
71% of the time on three lines of that loop.

What the developers found awkward, beyond the copies: names may not
shadow; `var` and `for` cannot be field names; `return` and `?` are not
allowed inside `with`; a constant or a context default must be a literal;
an arm of a `match` on numbers used as a value is one expression;
`replace` matches only text in the form `show` prints, and was said to
say nothing sometimes when it did not match; `mv` renames every caller,
which is not what is wanted when a name is being freed for a new function.
What helped: contexts for request-wide settings, the errors naming every
`match` a new variant must be added to, `add-field` and `add-param`,
`find --uses`, and tests re-run only where a change could reach.

## The library's data structures against Rust's

The question: would Caudle do better to use Rust's implementations of its
containers and algorithms? Measured first. One Caudle program and one Rust
program (`rustc -C opt-level=3 -C target-cpu=native`, standard library
only), the same generator, a checksum per case that agrees in both, best
of three, milliseconds. A million items unless said. Rust's map is
measured with its default hash and with a quick multiplicative one
("fx"; its text results are left out, my hasher being a poor one for
text).

| case | Caudle before | Caudle now | Rust | Rust fx |
|---|---|---|---|---|
| map of int: insert | 25 | 25 | 28 | 13 |
| map of int: 2M lookups | 30–54 | 54 | 41 | 22 |
| map of int: remove half, reinsert | 18 | 16 | 17 | 9 |
| map of int: visit all | 13 | 14 | 1 | 1 |
| map of text: insert 500k | 16 | 16 | 23 | |
| map of text: 1M lookups | 38 | 35 | 35 | |
| map of text: count 2M words | 53 | 53 | 38 | |
| sort 2M ints | 255 | 7 | 27 (18 unstable) | |
| sort 2M ints, nearly sorted | 67 | 7 | 1 | |
| sort 500k texts | 160 | 59 | 40 | |
| order of 2M ints (a sorted index) | 250 | 10 | 86 | |
| sort 500k structs with a comparison function | 113 | 91 | 10 | |
| sort 500k structs by a key | | 11 | 10 | |
| unique of 2M ints (50k distinct) | 11,600 | 12 | 15 | |
| unique of 1M texts | not run (quadratic) | 53 | 65 | |
| heap: push and pop 1M | 78 | 78 | 47 | |
| queue: 4M taken from the front of 1M | not run (quadratic) | 10 | 5 | |
| list: push 10M and sum | 32 | 23 | 9 | |
| list: 2M random reads | 6 | 6 | 7 | |
| binary search, 2M in 2M | | 115 | 52 | |
| number to text, 1M, and join | 43 | 55 | 22 | |
| split into 1M pieces | 16 | 16 | 19 | |
| find every occurrence in 7 MB | 6 | 6 | 2 | |
| replace in 7 MB | 21 | 21 | 9 | |
| parse 1M ints | 21 | 23 | 5 | |
| append 2M short texts | 1.5 | 1.5 | 1.1 | |

What it showed:

- The map needs nothing. It is level with Rust's with the default hash,
  quicker on text keys, and behind only a Rust map given a weaker hash.
  Linking hashbrown would gain nothing here. (Visiting a map by `keys(m)`
  and looking each up is what the 14 against 1 is; `entries` avoids the
  lookups.)
- Sorting was the real gap: a plain top-down merge sort, and for numbers
  a sort of positions that read each value through an index. Numbers are
  now sorted by radix, eight passes at most and none for a byte every key
  shares, which is stable and so serves `order` too: 35 times quicker,
  and quicker than Rust's comparison sorts. Texts are sorted as (first
  eight bytes, text) pairs, which settles most comparisons without
  touching the text: 2.7 times quicker, 1.5 times Rust's time.
- `sort_by` with a function is still nine times Rust's time: each
  comparison is a call through a pointer to two structs somewhere in
  memory, where Rust has the structs side by side and the comparison in
  line. `sort_by_key` (new, with `_float` and `_text`) works the keys out
  once and sorts them as numbers: level with Rust.
- Two library functions were quadratic without saying so. `unique` looked
  through what it had kept for every item; for ints and texts it now uses
  a table (a thousand times quicker here). `remove_at(xs, 0)` moved the
  whole list down; it now steps the list's start forward, so a list used
  as a queue costs nothing per item, as a `VecDeque` does.
- What is left at two to four times Rust (number to text, parse, find,
  replace, binary search, a heap, pushing ints) is small work per call
  where Rust's version is in line or vectorised; none is a different
  algorithm.

So: the reference implementations were worth measuring against, and worth
taking algorithms from, but not worth linking. The two places they were
far ahead were fixed in the C runtime, and the cases that
were pathological (unique, a queue) were not about Rust at all.

## A long map held elsewhere is no longer copied whole

Three separate evaluations (Depot, Quiver, and the version-control system
of round twenty-four) lost their time in the same place: the natural
design for undo keeps the whole state per command, and every later change
then copied each map it touched, whole. The tools named the lines, and
the developers rewrote the design around it each time.

A map of 128 entries or more that is held somewhere else is now changed
without copying it: the changed map is a short one of its own entries
over the old map, which whoever else holds it keeps as it was. Its own
entries are folded back into a plain map when they pass about three times
the square root of the base's length, or when nothing else holds the base
any more. It is all in the runtime; nothing in the language changes.
`CAUDLE_MAP_WHOLE=1` gives the old behaviour, to compare with.

| | whole copies | now |
|---|---|---|
| 20,000 edits of a map, a snapshot kept per edit (the last 100): 150 entries | 0.034 s | 0.006 s |
| the same, 1,000 entries | 0.19 s | 0.011 s |
| the same, 20,000 entries | 4.5 s | 0.045 s |
| the same, 200,000 entries | 87 s | 0.18 s |
| version control, the first design as written (`bench 50000`) | 2.1 s, 4.4 GB | 1.1 s, 0.43 GB |
| version control, as tuned by hand afterwards | 0.73 s, 0.23 GB | |
| the same in C | 0.37 s, 0.05 GB | |

Reading a map that is still over another costs about twice a plain
map's lookup (2 million reads: 0.067 s against 0.032 s at 200,000
entries). Plain maps measure the same as before on the library
benchmarks.

Checked by a program of random edits to five maps (int and text keys;
int, text, list and struct values) under six patterns of taking,
dropping and going back to snapshots: output identical to whole copies
in each, and nothing left unfreed. One of them is now a suite test.

Not done: a long list held elsewhere is still copied whole when changed.

Also in this stretch: a map asked again for the key it was last asked
for does not search again (`if has(m, k) { m[k] = m[k] + 1 }` is one
search, not three; counting 2 million words went from 88 ms to 49 in
a paired run on a loaded machine). Cutting small blocks
from large pieces instead of one `malloc` each was tried, measured no
better, and taken out.

## Rounds twenty-three and twenty-six: early release, and the new sorts

Round twenty-three (about 340 hand cases, about 2,520 generated programs,
every way of running): no wrong value, crash, double free or leak from
letting a local go after its last use. One real gap: it was not done in
the body of `for x in LIST` or in the arms of a `match` on an enum, option
or result, so a leftover holder there still made a change copy. Fixed
(150 further generated programs agree between the interpreter and the
checked build). Also from it: `m[k] = m[k] + v` is now shown as `m[k] +=
v`; `replace` that matches nothing names a nearest line more often, and
says so when `--name` matched no definition. Left as it is: `show` writes
the lowest int in hex.

Round twenty-six (about 130 programs, each run six ways, checked against
Python and against slow versions written in Caudle): no bugs in the radix
and prefix sorts, `sort_by_key`, `unique`, or lists taken from at the
front. The spec was silent in six places (zeros and not-a-number in float
sorts, how often a key function is called, the 16-item floor for the
queue step, and others); filled in.

The sharing threshold for maps was lowered from 512 entries to 128 after
the untuned version-control program showed a 500-entry map still copied
whole: its peak memory went from 0.62 GB to 0.43 GB.

## Round twenty-eight: maps over maps

About 170 hand scenarios and 947 generated programs (random operations on
several maps with lists of snapshots, int and text keys, values that are
ints, lists, structs or maps, sizes from 300 to 100,000 entries), each
run seven ways and against a Python model: every one printed the same
with sharing as with whole copies, and nothing was left unfreed. No bugs
in the sharing or in the last-key hint. Nothing was more than 1.6 times
slower shared (walking a map with many removed and re-added keys, in the
interpreter); snapshot-heavy programs were 20 to 90 times quicker.

One thing found that the change did not cause: a failed `expect a == b`
whose sides are the same for as far as a value is written out (about
2,000 characters) showed two identical windows and a position past the
end. It now says that they agree as far as shown and to expect on
smaller parts.

Two more things tried and taken out, having measured no better: a
comparison sort written without recursion so that the compiler could put
a known comparison into its loops (two to three times slower on 500,000
structs, in two forms), and hashing text keys eight bytes at a time (no
difference on short keys).

## Round twenty-nine: a transactional record store, and sorted maps

A record store with typed tables, indexes, a planner, nested
transactions, savepoints, undo and redo, named snapshots, and a C twin
(1,869 lines against about 2,640 of Caudle; 137 tests; about 30 minutes
and 85 tool calls). No wrong output, crash or leak; the six ways of
running agreed, and C matched byte for byte.

| `bench 24000` | time | peak memory |
|---|---|---|
| first design (whole states held for rollback, undo, snapshots) | 2.49 s | 2.14 GB |
| the same with every changed map copied whole | 4.35 s | 5.05 GB |
| tuned | 0.63 s | 42 MB |
| C | 0.43 to 0.45 s | 32 to 42 MB |

The honest reading: sharing maps halved the first design's time and
memory, and it was still not acceptable as written. Its indexes were
sorted lists, and a long list held by a snapshot is copied whole. The
developer rewrote undo as a log of changes, which is the design the
language pushes towards; tuned, it is 1.4 times C in time with the same
memory.

Acted on:

- `sorted::Map[V]` and `sorted_text::Map[V]`, in the library (written in
  Caudle): maps kept in key order, with `range`, `first`, `last`,
  `at_or_after`, `at_or_before`. They are held in pieces of about twice
  the square root of their length, so a copy held elsewhere costs a piece
  and the list of pieces, not the whole. Checked against a Python model
  over 60,000 random operations at three key ranges, with snapshots, and
  under the memory checker. A million keys: built in 0.28 s; 2 million
  lookups in 0.15 s; 20,000 edits with a snapshot kept per edit in 0.097
  s, where a sorted list takes 11.2 s (0.029 s against 1.08 s at 100,000
  keys). Not yet measured: whether a developer who has it writes the
  natural design and finds it fast enough.
- The interpreter now lets a local go after its last use, as compiled
  code does (the report's one bug: interpreted code copied 200 million
  items where compiled code copied none). The first version of this
  released a local before the value of a `match` arm had read it, which
  the suite caught; it is not done in the statements before an arm's
  value. 119 generated programs agree with built ones under the memory
  checker. The interpreter is about 5% slower for it on one program.
- Two different fields of one variable may be given to two `mut`
  parameters of one call (`apply(s.db, s.log, cmd)`); a field with its
  whole, the same field twice, and items of a list are refused as before.
- `CAUDLE_MAP_WHOLE=0` and an empty value no longer turn sharing off.

Not acted on: maps keyed by tuples or enums (the developer built text
keys, then dropped the map); an arena for a statement's temporaries;
converting between a float and its bits.

## Round thirty: a scenario planner, and a hunt on round twenty-nine's changes

Builder: a resource-and-schedule planner with undo, redo and named
scenarios, and a C twin of what the benchmark uses (505 lines against
about 1,290 of Caudle; 89 tests). No compiler, runtime or library bug;
the six ways of running agreed.

| `bench 200000` | time | peak memory |
|---|---|---|
| first design (sorted maps, a whole plan held per undo step) | 3.4 to 3.7 s | 86 to 97 MB |
| tuned | 1.69 to 1.78 s | 49 MB |
| C | 1.48 s | 222 MB (51 MB with the allocator's cache off) |

With the sorted maps, the natural design was correct first time and 2.3
times C, where round twenty-nine's was 5.5 times: the developer called
it acceptable. It still copied 826 MB, and the spec's "costs about what
changed" was wrong: each change under a held copy copies the map's own
changes so far. The spec now says so. Tuned (an undo log, flat sorted
lists as in C) it is 1.2 times C.

Hunt: about 70 hand-written programs, 320 operation tapes on sorted maps
against Python, 1,700 generated programs on the interpreter letting
locals go, 297 on two fields as two `mut` arguments, 40 `replace` runs.
No crash, leak, or wrong result at run time. Two faults:

- `==` on two sorted maps holding the same things could be false (they
  can be cut into pieces differently). `==` on a sorted map is now
  refused when checked, and `sorted::same(a, b)` compares them.
- `replace` with pairs where a later one undid an earlier one failed
  with a message that contradicted itself. It now says what happened.

Also acted on: a place to walk a sorted map from a key without making a
list (`seek`, `more`, `key`, `value`, `step`); a stored definition that
a type change breaks only in its stored form (`m[k]` on what was a map
and is now a list) is read again as written, instead of being refused
with a message about `map_get`; the message for an `if` without `else`
ending a value arm; spec gaps both reports listed.

Not acted on: a warning at `put` for a snapshot held while changed;
scratch buffers without passing `mut` parameters down; a sorted map's
fields are open to user code (the language has no private fields).

## Map keys of any plain value

Asked for by the developers of rounds 24, 29 and others, who built text
keys by hand: a map key may now be a tuple, struct, enum, option or list
(and a bool), compared as `==` compares. Not a float on its own, a big,
a map, a function or a type parameter. One program over each kind of key
agrees in all seven ways of running with nothing left unfreed. A million
`(int, int)` keys set and three million read: 0.23 s; the same with keys
built as text 0.34 s, with int keys 0.14 s, Rust's `HashMap<(i64, i64),
i64>` 0.17 s. Not yet attacked by a hunt.

## `str` of any value

`str(x)` now writes a list, map, tuple, struct, enum, option or result
as a program writes it (`[P { x: 1, y: 2 }]`, `{"a": 1}`, `some(3)`),
for looking at state while finding a fault; before, only numbers and
bools were accepted and a developer wrote a printer per type. The
checker gives the runtime a description of the type, worked out again
whenever the definition is checked, so a field added later shows up. One
program over every kind of value agrees in all seven ways of running.
`print` of such a value is refused with `print(str(x))` named.

## Round thirty-one: a hunt on map keys of any plain value

About 100 hand-written programs, 70 accept-or-refuse snippets and 1,439
generated programs against a Python dict, in eight ways of running.
Three faults, all fixed with tests:

- In built programs `keys(m)` gave garbage where the key was a struct of
  numbers alone (or an enum variant with two or more number fields):
  such items lie flat in a list, and the keys came as blocks. Lookups by
  those keys then failed. The interpreter was right. This was a wrong
  answer shipped for one commit.
- A map's key type was not recorded as something the definition uses, so
  changing a type inside a key into one that cannot be a key was
  accepted and left a database that `check` then called inconsistent.
  It is now refused, naming the users of the map.
- `Box { v: E1.N }` was refused ("nothing here says what `T` is") though
  `E1` takes no types.

Held: equality of keys however they were made, between the interpreter
and built programs (which keep some small values in one word); order of
keys; held copies; 200,000 keys added and removed; nothing left unfreed.

Not acted on: `m[some(1)] += 1` refused as containing a call; the fault
for a missing composite key does not show the key; `rm-field`'s note
does not mention that map keys may merge.

## Round thirty-two: a colony simulation on a sparse tile world

Builder: sparse layers keyed by `(x, y)`, units, A* with a path cache,
an economy, saves as whole-world values, and a C twin (1,191 lines
against 2,023 of Caudle; 82 tests; about 22 minutes and 65 tool calls).
No compiler, runtime or library bug; the six ways of running agreed and
C matched byte for byte.

| `bench 1500` | time | peak memory |
|---|---|---|
| first design | 4.23 to 4.42 s | 13.7 MB |
| tuned | 3.53 to 3.65 s | 14.5 MB |
| C | 3.38 to 3.44 s | 9.2 MB |

The first design was 1.3 times C as written and the developer called it
acceptable. The one tuning step that paid (4.3 to 3.6 s) replaced
`(x, y)` keys in the A* index with ints: a tuple used only to look up a
map made a block each time, 127 million of them.

Acted on: in built programs a key of numbers alone (a tuple or struct)
given to `m[k]` or `has(m, k)` is no longer made into a block; hashing
and comparing such keys take a short path. On a million `(int, int)`
keys set and three million read, blocks made fell from 4 million to 1
million and time from 0.21 to 0.20 s: the blocks were not the cost. The
same run with int keys takes 0.08 s and Rust's `HashMap<(i64, i64),
i64>` 0.12 s, so tuple keys are about 1.6 times Rust here; each key is
still a block of its own in the map, reached through a pointer. Not
fixed.

Not acted on: a warning when `put` of a file would undo a later
`replace`; stopping `add-param` at a chosen function; tests run compiled.

## Round thirty-two, the hunt: `str` of any value

About 120 hand-written cases, 560 generated programs of random types
and values against Python in eight ways of running, 212 map programs,
650 values read back as literals, 60 programs under wasm. Eight faults.
The first four were in code pushed two commits earlier:

- A function calling `str` on a value whose type it never names was not
  looked at again when that type changed, and compiled code then read
  values by the old layout: a crash, or an address printed as a number.
  The interpreter and built programs were right. The types `str` writes
  are now things the function depends on.
- For the same reason a type changed into one holding a function was
  accepted and left a database `check` called inconsistent. Now refused,
  naming the user.
- After `mv` of a type, compiled code wrote the old name. Users that
  write the type are now worked out again.
- `put` never finished, taking memory without limit, for `str` of a type
  that holds itself with an ever larger type inside. Now refused.
- Under wasm every `\x` escape came out as `\x?`.
- A byte F5 to FF followed by continuation bytes was written raw.
- A type in a scope was written without the scope. It is written in full.
- Bigs, `nan`, the infinities and texts with bytes that are not UTF-8 do
  not read back as literals. Not changed; the spec says so.

Held: every kind of value and nesting, lists of 200,000 structs, values
a million deep, more than 64 types in one value, maps sharing with held
copies, the refusals, and the memory checker. The earlier fixes to map
keys held, and every change of a type inside a key was refused naming
the users.

## Round thirty-three: a hunt on the fixes

About 110 hand-written cases, 806 generated programs on lookups by keys
of numbers alone, 206 sequences of type changes (1,038 changes) under
functions that call `str`, 180 sorted-map programs. No crash, no stale
compiled code, no leak, no difference between ways of running. Five
faults:

- Reading a stored definition again after a type change (added in round
  thirty) read the form `show` prints, which holds number conversions
  the checker worked out. After `a: int` became `float` and then `int`
  again, `s.a / 2` was left as `float(s.a) / float(2)` and gave 3.5 for
  3, with no edit to that function. Reading again is now done only for
  the fault it was made for (`m[k]` on what was a map and is now a
  list), and never where the text holds a number conversion; anything
  else is refused as before, naming the definition.
- `contains`, `index_of` and `unique` on lists of sorted maps compared
  how they are arranged. Now refused, like `==`. A user's own generic
  function with `==` given a sorted map is not caught; the spec warns.
- The stored form of `str` of a whole value dropped a second argument
  silently, a call there never running. Now refused.
- `rm-field` refused a dropped value of `-0.0` as holding a call.
- A definition holding the changed value in a `let` is refused where the
  text as written would check (`show` gives each `let` its type). Left:
  the refusal changes nothing.

Held: keys of numbers alone in every position tried; `str` after every
kind of type change, in compiled code after `warm` too; the cursor.

## Functions and structs written for any map key type

`fn tally[K](xs: list[K]) -> map[K, int]` and `struct Bag[K] { m:
map[K, int] }` are accepted, and the library's `group_by`, `count_by`,
`entries` and `lookup` take any key (before: text, or int for
`int_entries`). A map made where the key's type is a type parameter
decides how to hash on the first key it sees. One program over ints,
texts, bools, tuples, enums, structs, options and lists as the key
agrees in all seven ways of running with nothing left unfreed. The rule
for what may be a key is not checked for the type such a function is
used with (a float, a map or a big as `K` works, compared as `==`
compares, maps and bigs slowly); the spec says to keep to it. Not yet
attacked by a hunt.

## Round thirty-four: a log analytics engine, and a hunt on generic keys

Builder: three log formats, a query language with a hand-written parser,
type rules, an optimiser, joins, aggregates, a small regular-expression
matcher, and a C twin of what the benchmark uses (1,702 lines against
4,424 of Caudle with tests; 113 tests; about 65 minutes and 100 tool
calls). No compiler, runtime or library bug; the six ways of running
agreed and C matched byte for byte.

| `bench 600000` | time | peak memory |
|---|---|---|
| first design (a record is a map from field name to value) | 2.65 s | 1,606 MB |
| tuned | 1.12 to 1.15 s | 489 MB |
| C | 0.69 to 0.74 s | 618 MB |

The first design was 3.8 times C and not acceptable; tuned, 1.6 times C
with less memory. Most of the tuning was the algorithm's (rows as lists,
names bound to positions, patterns compiled once). Three steps were
forced by Caudle: `v == Val.Null` went through the general comparison of
whole values; a list as a map key hashes slowly; `contains` on a list of
texts uses the general comparison. The developer's judgement: quicker to
write than Rust, speed like Go's, "not yet strictly better than Rust on
speed".

Acted on: in compiled code `v == E.Name`, where the variant holds
nothing, compares the variant alone. A call of a library function hidden
by a parameter of its name now says that is what happened (it said
"unknown function `lines`; did you mean `lines`?"). `fmt::fixed` is
named beside `str` of a float (the developer did not find it).

Not acted on: hashing of lists and enums as keys; names kept as numbers
(interned symbols); passing a built-in as a function value.

Hunt on functions written for any key type: 47 hand-written files and
1,050 generated programs against Python in nine ways of running. One
fault: a float on its own as the key type crashed built programs (the
interpreter and compiled-after-`warm` code were right). Fixed. All else
held, including maps made in such code and first filled elsewhere,
200,000 keys, and type changes after `warm`.

## Many small maps

600,000 maps of text to int, each read twice three times over (built
program against Rust's `HashMap<&str, i64>`):

| entries per map | before | after | Rust |
|---|---|---|---|
| 4 | 0.05 to 0.14 s, 250 MB | the same | 0.09 s, 168 MB |
| 8 | 0.08 s, 250 MB | 0.07 s, 250 MB | 0.17 s, 307 MB |
| 10 | 0.33 to 0.35 s, 1,467 MB | 0.20 s, 645 MB | 0.18 s, 307 MB |

A ninth entry used to take room for 18 and a 64-slot table. Now a map
doubles its room only when more than three quarters of it is live, and
has no table up to 16 entries. Still twice Rust's memory at 10 entries
(each entry keeps its hash and a state word: 32 bytes against 24).
Large maps and add-and-remove churn are unchanged in time.

## A function's name where a function is wanted

Asked for by two builders: `map(words, len)` was refused ("a built-in
can be called but is not a value"). Now a built-in or a function with
type parameters, named where the type of function wanted is known,
becomes the function written in place (`|a| len(a)`), and `show` writes
the name again. Checked in all seven ways of running; the shown and
stored forms go back unchanged; a definition later given the name of the
built-in does not change what stored code means (`show` then writes the
long form with `@len`). Not yet attacked by a hunt.

## Round thirty-five: a package manager's core, and a hunt

Builder: versions and constraints, a registry format, a backtracking
solver that learns which choices cannot go together, lockfiles, build
plans, workspaces; 134 definitions and 134 tests in 27 minutes and about
70 tool calls. No compiler, runtime or library bug; six ways of running
agreed and matched C.

| `bench 5000` | time | peak memory |
|---|---|---|
| first design | 1.86 to 2.68 s | 46 to 49 MB |
| tuned | 0.68 s | 45 MB |
| C, the first design's algorithms | 1.10 to 1.28 s | 30 to 32 MB |
| C, with the same tuning | 0.57 to 0.62 s | 30 to 31 MB |

The first design was correct first time and about twice C; tuned, 1.1
to 1.2 times C in time and 1.5 times in memory. Four of eight tuning
steps were forced by Caudle: a list of structs with a text in them is a
list of separate blocks; a field read through a parameter is read again
on each turn of a loop; every `[]` and every tuple holding a list is a
block; a struct still held by a map is copied when changed. The
developer's judgement: quicker to get right than Rust, "roughly Go
territory", "Rust would win on memory layout with less effort".
None of those four is acted on yet.

Hunt (620 generated enum programs, 220 text-list programs, about 60
command sequences): no wrong answer at run time anywhere; comparison
against a variant that holds nothing, list search on texts, floats as a
generic key type and `str` all held. Four faults in the tools, fixed:
the note for an old file put again was missed after two edits of one
definition, and after an edit whose output was cut off (`caudle replace
... | head -1` ended the command with its record half written: a write
command now prints once all of it is done); `show` wrote an empty struct
as `U {  }`, which `replace 'U {}'` then could not find; a function
written in place over `[One.A, One.B]` was refused.

## Hunt on function names as values, sort_by in place, small maps, held output

About 160 hand-written cases, 241 generated sorts and 423 generated map
programs against Python, eight ways of running each. Maps held at every
size and key type; no disagreement between ways of running and no
counting error anywhere. Seven faults, the first two serious and both
mine from the day before:

- `sort_by(PLACE, |a, b| ...)`, kept as `PLACE = sorted_by(PLACE, ...)`,
  worked the place out twice: `sort_by(ll[pop(st)], ...)` popped twice
  and wrote into the wrong item, silently, in every way of running. Now
  only a place that can be read twice with nothing else happening is
  accepted (names, fields, items at positions that are names or written
  out); anything else is refused with the reason.
- `show` wrote `@min(a, b)` as `min(a, b)` where a parameter named `min`
  was in reach, so the text put back called the parameter (this one was
  older than the new feature, which made it easier to meet). `show` now
  keeps the `@` wherever the definition has a variable of that name.
- `show` wrote a seven-parameter function-in-place as a bare name that
  `put` refuses; a refused `rm-field` printed its success lines first;
  two messages named the hidden parameter `__a0` or spoke of a `|...|`
  nobody wrote. Fixed.
- Left: `contains(fs, len)`, a generic struct's field given a bare
  built-in, and `some` as a value are still refused with the older
  message; two namings of one built-in are not `==` (now in the spec).

## Round thirty-seven: a text editor's core with collaborative editing

Chunked line buffer, undo tree, marks, multi-cursor edits, a regular
expression engine, incremental tokenizer, a sequence CRDT over a
shuffling network; 216 definitions, 155 tests, 32 minutes and about 75
tool calls. No compiler, runtime or library bug; six ways of running
agreed and C matched byte for byte at three sizes.

| `bench 150000` | time | peak memory |
|---|---|---|
| first design | 4.10 s | 70 MB |
| tuned | 2.42 s | 71 MB |
| C | 1.91 s | 48 MB |

The first design was 2.1 times C; tuned, about 1.3 times with 1.5 times
the memory. One step gave nearly all of it and Caudle forced it: per
chunk counts kept as plain lists of ints beside the chunks, because a
list of structs holding lists is a list of separate blocks (4.14 to
2.52 s). This is the third builder in a row whose largest cost was
that; the spec now says it where it describes blocks. Not fixed.
Wanted: byte access without a bounds check in a checked loop, structs
laid side by side in lists, comparing part of a text without making
one, a time limit for `run`.

## Structs that hold texts and lists, kept as their fields

A struct of up to sixteen fields is now held as its fields in a built
program whatever the fields are: in a variable or parameter it is a C
struct, and a list of them holds the fields of every item side by side.
Before, that was so only for structs of numbers; one with a text or a
list was a block of its own, which three builders in a row named as
their largest forced cost. The list's header says which fields are
references; taking a copy takes one for each, so three things that
cannot change lend instead: the item of `for r in rows`, a `let` read
out of a parameter, another `let` or such an item, and a block read as
its fields. `CAUDLE_REFS=0` builds the old way, for measuring.

The three builders' programs, first design and tuned, unchanged source,
user time (least of three):

| program | blocks | fields | |
|---|---|---|---|
| editor, first design | 4.10 s | 2.70 s | 34% less |
| editor, tuned | 2.42 s | 2.09 s | 14% less |
| package manager, first design | 1.84 s | 1.73 s | 6% less |
| package manager, tuned | 0.66 s | 0.70 s | 6% more |
| log analytics, first design | 1.80 s | 1.82 s | the same |
| log analytics, tuned | 0.96 s | 1.01 s | 5% more |

Output identical in all six. The editor's first design is now faster
than its tuned version was (2.42 s), without the builder's workaround.
The two that lose a little pass structs of five to sixteen fields to
small functions in their inner loops, which now copies the fields where
it passed one word; passing those by address is not done. Peak memory
was within a few percent either way.

Found on the way: the own test suite caught one wrong answer (a list
changed in place after a function had replaced it through a `mut`
struct held as its fields: the note that the list was this code's own
outlived the call), fixed before anything was committed. A first
version took its own references when lending an item to a `mut`
parameter and was twice as slow on the editor (every change then
copied the list); lists reached through such a struct were not lifted
out of loops until that was added.

Then the two small losses were looked into with a loop that passes a
nine-field struct item and a five-field one to small functions: an
argument read by index out of a list in a variable (`f(rows[i])`) was
being taken hold of and let go around every call, three times over for
a struct with three references. It is now left alone when the call
changes nothing, or only other variables (what two variables share is
copied before a change). That holds for blocks too, so both layouts
gained. Instructions executed, which do not depend on what else the
machine is doing:

| program | before all this | blocks now | fields now |
|---|---|---|---|
| editor, first design | 58.5 G | 58.3 G | 55.5 G |
| editor, tuned | 49.3 G | 49.1 G | 47.8 G |
| package manager, first design | 41.8 G | 41.1 G | 38.8 G |
| package manager, tuned | 15.1 G | 14.1 G | 13.5 G |
| log analytics, first design | 42.0 G | 41.1 G | 41.2 G |
| log analytics, tuned | 23.1 G | 22.2 G | 22.6 G |

By the clock (other work running on the machine, so rough): editor 36%
and 14% less than blocks, package manager 9% less and the same, log
analytics 2% more and the same.

## Round thirty-nine, by hand: one use after free in the new layout

About sixty programs written to break lending, `mut` struct parameters,
the "this code's own" notes, lifted lists, sizes round the sixteen-field
limit, equality and faults. One fault, in what had been pushed an hour
before, and a bad one: a `let` read out of another `let` was lent what
it held, but a `let` that owns its value lets go after its own last
use, so `let a = R {...}; let b = a; let junk = [7, 7, 7]; print(b.xs)`
printed the junk list. Silent wrong answers, pointer values printed, a
crash on return. Fixed the same hour: only what is itself lent lends (a
parameter, a loop's item, a `let` lent by one of those). All
ninety-seven of the hunter's programs then agreed four ways, and the
six measured programs executed the same instructions as before the fix.
The reference-count check did not see this use after free; it reported
nothing never freed. Everything else aimed at held.

## Development speed against Rust and Python

Two tasks written for this (a stock ledger with lots, reservations and
history; a job scheduler with error checks, a simulation and a critical
chain), each with a reference, hidden tests (8 and 16, plus one large)
and three visible examples. Eighteen fresh Opus agents, three per
language per task, same prompt but for the language; the Caudle agents
also got the compiler and SPEC.md, having never seen the language.

| | hidden tests | seconds (mean of 3) | tokens | tool calls | lines | large input |
|---|---|---|---|---|---|---|
| ledger, Caudle | 9/9 ×3 | 89 | 104k | 6.7 | 280 | 0.09 s |
| ledger, Rust | 9/9 ×3 | 55 | 72k | 3.3 | 186 | 0.07 s |
| ledger, Python | 9/9 ×3 | 52 | 71k | 4.3 | 192 | 0.34 s |
| scheduler, Caudle | 17/17 ×3 | 134 | 105k | 9.0 | 297 | 0.06 s |
| scheduler, Rust | 17/17 ×3 | 58 | 62k | 4.3 | 170 | 0.04 s |
| scheduler, Python | 17/17 ×3 | 54 | 62k | 4.7 | 158 | 0.30 s |

Caudle was the slowest to a finished program, by 1.6 times on one task
and 2.4 on the other, and cost about 40k more tokens. Every run in
every language passed every hidden test, so these tasks say nothing
about correctness: they are too easy for that, and a harder comparison
is still owed. Where the Caudle time went, from the transcripts: reading
an 80 KB spec (one more turn and most of the extra tokens); programs
half as long again as the Rust ones; and on the scheduler all three
Caudle agents wrote a second implementation in Python to check against,
which no Rust or Python agent did. Not the compiler: five of the six
Caudle programs were accepted at the first `put` (the sixth needed a
type on one empty list).

Read again, the "half as long again" is lines, not text: in characters
the Caudle programs were the size of the Rust ones or smaller (ledger
5.9-6.1k against 6.4-6.6k; scheduler 4.8-5.6k against 5.2-5.4k), with
lines half the length. What was real: two of three scheduler programs
held a hand-written heap (the library's took ints only) and the ledger
ones a hand-made queue.

Then tuples were given an order (`<` part by part), the library
`heap_push_by`/`heap_pop_by` and `pop_front`, and the prompt, for every
language, a line against writing a second implementation to check with.
Run again, fresh agents, three each:

| | hidden tests | seconds | tokens | tool calls | lines |
|---|---|---|---|---|---|
| scheduler, Caudle | 17/17 ×3 | 95 (was 134) | 100k | 6.3 | 248 |
| scheduler, Rust | 17/17 ×3 | 57 | 61k | 3.3 | 158 |
| scheduler, Python | 17/17 ×3 | 55 | 61k | 4.7 | 179 |
| ledger, Caudle | 9/9 ×3 | 95 (was 89) | 102k | 7.0 | 260 |

All three scheduler programs used the new queue and all three ledger
ones `pop_front`. The scheduler gap to Rust fell from 2.3 times to 1.7;
which of the two changes did it is not separated. The ledger did not
move. What is left, about 40 seconds and 40k tokens, is the spec being
read and more lines being written.

## Round forty-one: hunt on the repacked maps and line-at-a-time input

1,850 generated map programs (twelve key types, four value types, 1.67
million operations, checked against a Python dict every way of running,
with layered copies, the leak check, maps past 2^24 entries) and 240
input programs: no difference anywhere in what was aimed at. Three
faults beside it, all fixed with tests:

- `put --rm std::...` removed library definitions, past repair (plain
  `rm` and `mv` refused; the new flag did not ask).
- The same name after `--rm` twice was a panic.
- Old, not new: int keys that differ only in their high bits (`i << 48`)
  all hashed to one place, 65,536 inserts taking 1.46 s for 0.001 s.
  The hash now multiplies twice; ordinary int keys cost about 3% more.

Also: a failing test's printed lines were lost if one byte was not
UTF-8; the spec now says what `input()` gives after a loop over it that
stopped early. Left: `printed()` inside a function written in place in
a test is refused; `repeat({}, n)` does not take its type from where it
is used.

## Round forty: an order-matching engine, against Rust

A builder with only the spec wrote a limit-order book (price-time
priority, amend, cancel, market orders, own-trade refusal, reports),
then the same in Rust, a generator, and tuned the Caudle one. No wrong
output, crash, C error or leak in any way of running. On three million
commands (least of three, user seconds; peak memory):

| program | time | memory |
|---|---|---|
| Caudle, first design | 4.60 s | 309 MB |
| Caudle, tuned | 1.44 s | 305 MB |
| Rust | 1.43 s | 49 MB |

So level on time once tuned (first design 3.2 times Rust: the sorted
map's `entries` in an inner loop, and get-change-set on its values),
and six times the memory. What was done about the report:

- Memory: `for line in input()` now reads a line at a time in every way
  of running, with no change to the program, and `has_line()`,
  `read_line()` and `write(t)` are new. The same two programs, not
  edited, now peak at 129 MB and 131 MB (times 4.60 s and 1.47 s; Rust
  1.44 s on the same run). The rest is maps: about 78 bytes an entry
  for `map[int, bool]` at its peak against Rust's 20 or so. Entries of
  24 bytes in place of 32 were tried and taken out again: the peak went
  up 30% and instructions 8%, because with 32 the block of entries
  let go at each doubling is just the size of the next index and is
  used again, and with 24 nothing fits anything. Done a second time
  together with an index of 4 bytes a slot in place of 8 (the position,
  and bits of the hash in what room is left), and the index let go of
  before the entries grow: a `map[int, bool]` of 1.5 million keys peaks
  at 89 MB in place of 117, twelve million at 694 MB in place of 923,
  4% more instructions and 8% to 25% less time (fewer cache misses).
  The order book, still not edited: 99 MB (Rust 49).
- `return f()` in a function that returns nothing, where `f` returns
  nothing too (twenty-seven of the builder's first errors), said to add
  `-> type`. It now says to write the call and then `return`.
- A helper that new code stops using could be neither removed (`rm`:
  still used by the stored callers) nor left (`put`: it no longer
  checks). `caudle put --rm NAME FILE` removes it in the same write.
- `run --lines` shares differed from a sampling profiler's by ten
  points on the top line; the spec claimed more exactness than that and
  now says what to expect. (The report of program output on standard
  error was the shell's doing, not the tool's.)

Then two of the three things left over: `sorted::put(m, k, v)` exchanges
a value (take it out with a stand-in, change it, put it back: no copy
of a list inside it), and a test can compare `printed()`, what it has
printed so far. Not done: a set type.

Last, from the same profile: two thirds of the first design's blocks
were `(key, value)` tuples pushed on a list, one block each. A tuple of
up to sixteen parts, numbers or references, is now held as its parts in
a variable and in a list, as a struct is. The first design, not edited:
117.3 G instructions to 95.9 G (18% less), same output; the six other
measured programs within half a percent. 97 hand-written, 58 reduced
and 240 generated programs agree every way with it on.

## Round thirty-nine, generated: the same fault, and one more

Six hundred and nine generated programs of two to five structs (one to
nine fields, and fifteen, sixteen, seventeen), compared five ways, then
hand probes. Three disagreed, all the `let`-out-of-a-`let` fault above,
already fixed by the time the report came. The probes found a second:
a part read out of a temporary that holds a struct in a block
(`let a = (R {...}, 1).0.l`, `[R {...}][0].a.l`) let go of the block
before taking hold of the part: a crash, or a stale list. Fixed (the
part is taken hold of first), with tests for both. The hunter's 58
reduced variants and 300 fresh generated programs then agreed on the
fixed build.

After that, lending was widened from structs kept as fields to every
kind of value: the item of `for x in xs`, and a `let` read out of a
parameter or such an item, take hold of nothing whether they hold a
text, a list or a struct. Worth half a percent to two percent of the
instructions on the six measured programs (log analytics first design
41.2 G to 40.3 G, package manager 38.8 G to 38.2 G); outputs the same;
the 97 hand-written and 300 generated programs agree with it on.

## Round thirty-eight: hunt on `starts_with` at a position and round thirty-seven's fixes

About 7,500 `starts_with(t, p, at)` cases against `substr` and Python,
960 sorts, 185 generic-key map programs, 60 function-value cases, 25
refused writes. Two faults:

- `sort_by(xs, cmp)` where `cmp` is a variable or parameter that hides
  a function of the same name sorted by the function (a silent wrong
  order). Fixed: it sorts by the variable.
- A refused `add-field`, `add-param` or `replace` printed what it would
  have done before the refusal. Fixed: a refused write prints nothing
  on standard output.

Also: `show` printed the three-argument `starts_with` as `starts_at`
(fixed), and the refusal of `sort_by` on a place found by a sum now
says what the rule is. Left: `let f = trim` without a type is refused
with a message that says a built-in is not a value; an unused `let` of
a function says "changed but never read"; `mv f while` says the name
is taken.

### Third run: the short spec (25 KB, was 81 KB) and `print` of several values

Six Caudle agents (Opus, three per task), same prompts as the second run. All
passed every hidden test.

| Task | Run | Time (mean of 3) | Tokens | Tool calls | Lines | Big input |
|---|---|---|---|---|---|---|
| Ledger | Caudle, long spec | 95 s | 102k | 7.0 | ~260 | 0.09 s |
| Ledger | Caudle, short spec | 73 s (70, 71, 78) | 80k | 5.7 | ~245 | 0.10 s |
| Ledger | Rust (first run) | 55 s | 72k | 3.3 | ~186 | 0.07 s |
| Ledger | Python (first run) | 52 s | 71k | 4.3 | ~192 | 0.34 s |
| Scheduler | Caudle, long spec | 95 s | 100k | 6.3 | ~248 | 0.06 s |
| Scheduler | Caudle, short spec | 75 s (66, 75, 83) | 74k | 5.7 | ~205 | 0.08 s |
| Scheduler | Rust | 57 s | 61k | 3.3 | ~158 | 0.04 s |
| Scheduler | Python | 55 s | 61k | 4.7 | ~179 | 0.30 s |

The gap to Rust is now about 18 s and 8k to 13k tokens a task (1.3 times the
time, 1.1 to 1.2 times the tokens). No agent reported missing anything from
the short spec. Few used `print(a, b)`: most still joined text with `+`.
The ledger's Rust and Python figures are from the first run, whose prompt
did not yet forbid a reference implementation.

## Depot a third time, with the short spec

The same queue again (72 tickets, same reference outputs, hidden variants
and brief), one fresh Claude Opus 5.5 agent, given the 25 KB `SPEC.md` in
place of the 81 KB one. Only the Caudle arm was run.

| | time | lines | tool calls | new work | earlier still passing |
|---|---|---|---|---|---|
| Depot, short spec | 84 min | 11,224 | 467 | 70/72 | 2470/2556 |
| Depot, long spec, with the library | about 70 min | 10,951 | 468 | 71/72 | 2503/2556 |
| Depot, first Caudle run | 66 min | 11,778 | 338 | 69/72 | 2500/2556 |
| Depot, Rust | 94 min | 14,810 | 383 | 71/72 | 2503/2556 |

The short spec did not make the long job quicker: this is the slowest of
the three Caudle runs, by 14 to 18 minutes, and it broke more earlier
examples (86 failures against 53). It is still ten minutes ahead of Rust.

How far to trust the comparison: one run; and the machine was busier than
in the earlier runs, with the compiler being rebuilt and the five test
suites run repeatedly alongside it for the whole 84 minutes. How much of
the difference that accounts for was not measured. So the result does not
show the short spec is worse for long jobs, only that it is not a visible
gain there; the gain measured on the small tasks (95 s to about 74 s) is
in the time spent learning the language, which a long job spends once.

What the developer reported `SPEC.md` did not tell it: that `caudle warm`
exists and that a timed run depends on it (found through `caudle help
perf`; now in the commands table). It also noted that `ticket check all`
exits 0 when examples differ, which let it close one ticket with an
example still failing. `results-short-spec/` holds the per-ticket figures.

## Three programs on the new I/O, tasks, library and `where`

After files, sockets, subprocesses, tasks, channels, `where` requirements
and the library modules written on them went in, three fresh Claude Opus
5.5 agents each built one program with only `SPEC.md` and the tool, and
kept a log of everything that cost them time.

| program | lines | time | result |
|---|---|---|---|
| Bookmarking service: JSON over HTTP, a `kv::` store owned by one task, a self-test of 112 requests from concurrent client tasks | about 1,050 | about 30 min | self-test passes, same output on 5 runs; 12 tests pass |
| Job runner: job files, generic graph code on `where`, a binary journal, a worker pool on channels, a TCP status server | about 1,210 | about 45 min | self-test passes, same output on 30 runs; 19 tests pass |
| Log analyzer: 1.5 million lines in 40 files, text and a binary format, time zones, `par_map` over files | about 1,170 | about 30 min | output the same for 1, 2, 3, 7 and 18 threads and interpreted; 12 tests pass |

None reported a wrong result at run time, a race or a leak. What they
did report, and what was done:

- `caudle warm` failed with a C compiler error for any function that read
  a constant list, so such functions stayed interpreted. A declaration
  was missing from compiled-on-demand code; fixed, with a test.
- `caudle run` built a task program from nothing each time, 3 to 5 s for
  programs of this size. It now reuses the program when nothing it is
  made of changed. A changed program still takes the full build: all of
  it is the C compiler at `-O2` on one core (3.6 s for the log analyzer;
  0.85 s at `-O0`). Splitting the build across cores is not done.
- `break` and `continue` were refused in an arm of a `match` used as a
  value (reported by all three and by the HTTP module's author). Allowed.
- No way to end a subprocess: `proc::run_within`. What the program started is
  ended with it.
- Printed output was held back while a server waited: output is written
  before `sleep` and `accept`, and `flush()` exists.
- `task::start(|| chan::send(c, v))` was refused because `send` gives a
  bool: a number or bool is now dropped where `fn()` is wanted.
- Eighteen threads sharing one captured struct ran slower than one (5.2 s
  against 0.86 s). A function that passed on a struct it was lent, in a
  call that changed one of its own `mut` parameters held as a block, took
  and gave up a reference to every block in the struct on each call, and
  on shared data those counts are atomic. The reference was not needed;
  without it the same program takes 0.08 s.
- Reading a line took a lock shared by all files; finding a file no
  longer takes one.
- `entries(m)` looked every key up again; one pass now.
- Every channel operation took one lock shared by all channels, and woke
  a waiter whether or not there was one. Finding a channel takes no lock
  now, a waiter is woken only if one waits, and a full or empty channel
  is waited on briefly before sleeping: 600,000 messages between three
  senders and three receivers went from 0.15 s to 0.09 s unbounded and
  from 1.3 s to 0.7 s with room for four.
- `regex::find` with groups took 4.4 µs for a log line a hand-written
  parser reads in 16 ns (the log analyzer kept its own parser, 16 times
  faster end to end).
- Smaller: `json::object([...])`, a message that said `Ok` for `ok`, file
  `seek`, `sync` and `truncate_file`.

Still open from these reports: build time when the program changed; no
`select` over channels (one channel per waiting task is the pattern); a
float is now refused as a map key where a call gives it to a function
that keys a map by its type parameter, but not through a second generic
function; functions can still be compared through a type parameter.

Speeds the log analyzer reached, built: 3.4 million lines per second on
one thread and 13 million on eighteen (parsing, zone conversion, counting
in maps), after its author split the hot maps into shards.

## Three more programs, with every command timed

Three fresh Claude Opus 5.5 agents, each with `SPEC.md`, the tool, and a
wrapper that logged every `caudle` command with its time and exit code.

| program | lines | time | commands, tool time | result |
|---|---|---|---|---|
| Static site generator: Markdown, a template language, incremental rebuilds over a `kv::` cache, parallel rendering | about 2,700 | about 25 min | 70, 72 s | self-test 47 checks pass; 23 tests; output the same on 1 thread and all |
| Publish/subscribe broker over TCP: binary framing, wildcards, redelivery, retained messages, a 50-client load test | about 2,000 | about 50 min | 90, 142 s | self-test passes 12 of 12 runs, same output; 11 tests; 101,500 deliveries/s |
| Generic collections library and an SQL-like engine over 200,000 rows | about 4,500 | about 30 min | 121, 54 s | self-test 112 pass; 45 tests; same answers interpreted, mixed and built |

Where the time went. The tool itself is a small part: 54 to 142 s of 25
to 50 minutes. Most of that is `caudle build` (4.5 to 6 s each, 6 to 18
times) and running the programs. `put` took 0.1 s on average. What cost
the agents minutes was not the tool's speed:

- A fault in the C generator, hit by two of the three: a struct or tuple
  that names a type parameter, pushed onto a list inside a generic
  function, was refused by the C compiler with no Caudle location
  (15 minutes for the broker's author, who rebuilt a trie on a map to
  get round it). Fixed; a C compiler failure now names the definition.
- Reading a connection another task had closed ended the whole program,
  and nothing could wake a task waiting in a read, so the broker was
  designed around polling with timeouts. A closed connection now gives
  errors, a close wakes a waiting read or accept, and a handle is not
  freed under a task still using it (before this, it could be).
- Nothing waited on several channels: `chan::select`.
- `where`: a requirement was not looked for in the scope of its result
  type (`zero: fn() -> T`), nor in the scope of the function that asks
  for it, so a library could not ship a `compare` for lists to callers
  elsewhere. Both are now looked in.
- `std::date::parse` took microseconds and made 12 of a program's 35
  million blocks: the plain form is now read directly, 13 ns.
- `ok(_)` was refused for a result that holds nothing (three agents);
  accepted. Notes about comments set apart from definitions came one per
  comment on every `put`; one line now.
- `regex::find` with groups, from the round before: a DFA built at
  compile time brought a log line from 4.8 µs to 0.35 µs and the
  benchmark total from 5.6 s to 0.52 s; compiling a pattern is 3.6 times
  slower.

What the measurement of `where` showed (merge sort of a million ints):
52.5 ms through a requirement the compiler found, 52.2 ms through a
named function argument, 51.0 ms written for int alone; 63 ms when the
function is only known at run time. A `compare` derived for a pair from
those of its parts cost 1.9 times a hand-written one.

Still open from these reports: `caudle build` time (all of it the C
compiler on one core); one requirement of a name per `where` list and
one function of a name per scope, so a `compare` for a pair cannot ask
for a `compare` of each part by that name; no way to name a group of
requirements or to override one of several; a structure built with one
order and searched with another gives wrong answers silently;
`run --lines` does not run programs that start tasks and charges
`par_map` work to the calling line; a fault in a built program names no
function; `\xff` cannot be written in a text; channels themselves are
never freed.

## Build time, and a breaker on generics and `where`

Build time was the largest tool cost in the timed sessions above, all of
it the C compiler on one core. `caudle build -o FILE --quick` now
compiles the generated C in parts, all at once, and keeps each part's
object until its code changes. Small functions are every part's own
copy, so calls of them are still put in line.

| program (definitions) | whole | `--quick` | `--quick`, nothing changed |
|---|---|---|---|
| log analyzer (311) | 4.6 s | 1.7 s | 0.05 s |
| site generator (305) | 6.3 s | 2.0 s | |
| chat server (351) | 5.2 s | 2.0 s | |
| query engine (237) | 4.6 s | 1.7 s | |

The cost is speed where larger functions in different parts call each
other: of the query engine's twelve queries, ten ran within run-to-run
noise and two about 10% slower, and its worst case, a `compare` derived
for a pair from those of its parts, 47% slower (363 against 246 ms).
The log analyzer ran the same. Whole builds stay the default; the main suite also passes with
every program forced into parts of 1.5 KB.

A breaker agent then spent 25 minutes on generics and `where` with about
130 programs, most run interpreted, compiled, mixed and built. No C
compiler failures, reference-count faults or leaks. What it found:

- Fixed: calling a function through a name a `match mut` arm gave
  faulted when run and printed a wrong number when built.
- Fixed: a caller's own `where` parameter of the same name hid a
  function that fitted, instead of being passed over. (The fix also
  mended `::name` inside `|...|`, which lost its mark when stored.)
- Fixed: a generic struct or variant written as an argument stopped a
  lambda beside it from taking its parameter's type.
- Fixed: a requirement candidate that was passed over still counted as
  used, so it could not be removed.
- Fixed: messages for a generic function with a `mut` parameter or more
  than six parameters used as a value, and for `sorted`, `sum`, `max`.
- Documented: `==` on a float inside another value, or through a type
  parameter, compares bits, so `nan` equals itself there and `0.0`
  differs from `-0.0`.
- Open: function values can be compared through a type parameter and
  through `contains`; `add-param` does not translate a type parameter's
  name for generic callers (refused safely); a mistyped `add-field`
  reports a second, unrelated error; a struct field or enum variant
  cannot be renamed by a command.

A second breaker spent 40 minutes on connections, `select`, channels and
subprocesses in built programs. Channels and `select` held (exactly-once
delivery under racing selectors and receivers, no lost wakeups, close
while blocked, 540,000 connections with no stale handle reading
another's data). What it found:

- Fixed: two tasks reading one connection or one file shared the
  read-ahead buffer with no lock: 17 of 100 runs crashed and 6 delivered
  bytes twice on a connection; a file was wrong every time. Each read
  now holds the handle's own lock (20 of 20 runs correct for each).
- Fixed: with several tasks in `accept`, a connection woke them all, one
  took it and the rest blocked where closing the listener could not
  reach them (12 of 20 runs hung). The listener no longer blocks.
- Fixed: `recv_within` and `select_within` with a timeout above 1e18
  returned at once; `set_timeout` below a microsecond meant for ever.
- Documented: a read that times out loses the bytes it had taken.
- Open: the 65,537th open handle is a fault, not an error;
  `run_within` reports 124 for a child that exited while a grandchild
  holds its output, and keeps all output in memory; `read` with a
  negative count faults; `bounded(0)` holds one value.

### A job scheduler, built with `--quick`

One more timed program on the fixed tool: a build-system-like scheduler
(job file parser, validation with cycles named, levels, up to N jobs at
once as tasks running subprocesses with timeouts and retries, skipping
what depends on a failure, incremental runs by content hash, `why`).
About 120 definitions, 10 tests; its self-test (a random 300-job graph,
a failing chain, a timeout, parallelism measured, five invalid files)
passes, the same from the quick and the whole build.

The session took 8 minutes and 35 tool commands, 15.4 s of tool time in
all: 7 builds (13.8 s: 1.7 to 1.9 s after a change, 0.04 s unchanged,
3.2 s whole) and 15 `put`s (1.3 s). The programs of the round before
spent 54 to 142 s in the tool. No crashes, C compiler errors or wrong
output. What cost it time, all since changed:

- 3 minutes: a placeholder of the same name left in one file replaced
  the real 80-line function on a later `put`, silently. A definition
  replaced by one a quarter its length is now noted.
- 1.5 minutes: a missing `}` reported as "expected a variant name,
  found `if`, a reserved word; choose another name". It now says a
  `match` above is still open.
- 1 minute: SPEC wrote `Chan[T]` where the type is `chan::Chan[T]`.

A fault in a built program now also names the functions it was in, read
from the call stack when it happens (macOS), at no cost while running.

## Tasks without a build, and parity between the ways of running

Agents built mid-session mostly because a program with tasks could only run
built. Now `caudle run` and `caudle test` run tasks themselves: each task is
a thread, but they take turns, one running until it waits (channel, join,
I/O, sleep). `run --built` builds first, for tasks in parallel. Tasks that
all wait on each other are a fault instead of a hang. The four task
programs in the suite print the same interpreted, compiled a function at a
time, and built.

Two checks keep the ways of running from drifting apart, both in
`tests/parity.sh` and in GitHub Actions:

- A lint. `caudle features --all` lists what a program can be made of (kinds
  of statement, expression and definition, operators, every callable
  built-in: 292 in all); the lint requires each to be used by a program the
  suite runs every way, and no message in the source to refuse something in
  one way. It began with 72 of 286 unused; a new program
  (`tests/parity_more.cdl`) covers 65 of them. The 7 left are Rust
  definitions (native by nature, `tests/rust.sh`) and tests (`caudle test`),
  plus one built-in.
- Random programs (`tests/fuzz`): typed programs over the core language, a
  third with tasks and channels, each run five ways and compared on output,
  exit code, fault and leaks. 900 programs: no difference in the language.
  (The one early failure was the generator's: tasks that print.)

How much the random programs can see, measured by planting bugs in the
interpreter: `<` made `<=` was caught by 10 of 30 programs; two bugs that
need a particular value (`7 * b`, `a - 1` for a > 40) were caught by none of
30. So it finds an operation that is wrong, not one wrong for rare inputs.

## A ticketing server, developed without building

One agent, the guide's new advice ("develop with `put`, `test` and `run`;
`build` once, when done"), every command timed. 1,334 lines in five stages
(store with a replayed log, a query language, an HTTP API with a task per
connection and the store behind channels, an escalation task and long
polling, an end-to-end script): 9 minutes, 40 tool calls, 30 caudle
commands taking 5.5 s in all apart from the server's own running time
(12 puts 1.5 s, 1 build 3.3 s). One build, the last step; its check passed
70 of 70 against both `run` and the binary. No compiler or runtime bug.

Friction it reported, and what was done:
- A comment note counted lines across the files of one `put`: now the file
  and its line.
- `task::spawn` of a function that returns nothing: the message now names
  `task::start`. `|| { a; b }`: the message now says a lambda's body is one
  expression.
- Not changed: errors are text only (it prefixed them with a status code);
  a `mut` parameter does not take a call's result; `recv_within(c, 0.0)`
  not waiting caught it once.

The first GitHub Actions run failed three ways, none seen on the machine
this was developed on: on Linux the runtime library did not name the
maths library; a newer Rust compiler types a body that never returns as
`!`, which had no conversion; the web suite's server did not start there.

## A game for a window and a page, and a constant lost between a page's calls

`examples/typer.cdl` (Glyphfall, about 1,100 lines) runs natively and, as
WebAssembly, in a page. Its drawing makes a list of shapes, so the same
Caudle decides every pixel in both; a page keeps the game between frames as
a list of numbers (`encode`/`decode`, tested by a round trip).

The page found a compiler bug: in a WebAssembly build a constant list was
made by the call that first used it, freed with the rest of that call's
memory, and still believed made by the next call (a constant list of words
came back empty, then faulted). Both page builds, compiled and interpreted,
now forget their constants when a call ends. `tests/wasm.sh` calls a
function that reads a constant twice, and builds and plays the game's page.

A note claimed a copy "is not used after" its changes where the last change
was a call that also gave back a value (`draw(a) == draw(b)`): such a change
now counts as used.

## A page holds values; the page as a way of running; errors of a type; Rust on the same task

**Held values.** A function built for a page may take and return a struct,
enum, map or option: Rust holds it as a `caudle_host::Kept` and hands it
back. When a call's memory is emptied, the runtime names every block a held
value needs and the rest is freed. The game's page holds its `Game`; the
70-line codec that turned it into numbers and back is gone. 20,000 frames
under Node leave memory where it was.

**The page as a sixth way.** `tests/fuzz/parity.py --wasm` builds each random
program for a page and calls it three times in one instance, with freed
memory overwritten (the test pages turn that on). With last month's
constant bug planted again, 8 of 30 programs fail; without the overwriting,
and with two calls, none did. 300 programs: no difference.

**The tester was weaker than it said.** Its "compiled" and both "half and
half" ways had been running interpreted: nothing had compiled the
functions before those runs. It now runs `warm` first and fails a run that
is not what it claims. So the earlier counts of programs "the same every
way" compared the interpreter with the built program only. (The suite's own
programs in `tests/run.sh` were always warmed.)

**What random programs see.** A bug planted in the interpreter's
subtraction (wrong when the right side is odd and the left over 40) was
caught by 3 of 60 programs. Printing every function's variables did not
change that: 3 of 60. The limit was how few values reach each operator.
Each program now also runs every operator over every pair from twelve
numbers of all sizes, and the same for floats and texts: 120 of 120 caught
it. The earlier needle (`a - 1` wrong for `a > 40`) is still missed by 90 of
90 of the older programs and was not measured again.

**Errors of a type.** `result[T, E]`, where `E` is a struct or enum;
`result[T]` is still an error text, so nothing written before changes. `?`
returns only the function's own kind of error and the message says how to
turn one into another (`map_err`). The runtime is unchanged: an error is one
counted word either way. Not done: an arm cannot take an error apart in
place (`err(NotFound(id))`); it is `err(e)` and a `match` inside.

**Rust on the ticketing task** (one run each, same brief, same model, same
timing wrapper; the Rust side had serde, serde_json and tokio compiled
beforehand and no HTTP crate, since the machine is offline, so it wrote its
own HTTP parser where the Caudle side used `std::http`):

| | Caudle (round 43) | Rust (round 44) |
|---|---|---|
| Wall time, whole session | about 9 min | 10.5 min |
| Tool commands | 30 | 17 |
| Tool time apart from running the server | 5.5 s | 12.6 s |
| Commands refused or failed | 4 (`put`) | 0 |
| Lines | 1,358 | 1,929 (about 650 of them tests) |
| Tests | 18 | 30 |
| End-to-end checks passing | 70 of 70 | 68 of 68 |
| Bugs shipped and found later | 1 (`recv_within(c, 0.0)`) | 1 (no answer to `Expect: 100-continue`), plus 2 found by rereading |

No difference in development time shows here. The Rust session compiled
first time every time; the Caudle session had four refused writes. Seven
seconds of compiler time is nothing against ten minutes of writing. What
differs is the size of the program, and part of that is the missing HTTP
crate. One run of each says little.

Not changed, on purpose: a `mut` parameter still does not take a fresh
value (the change would be lost, and the message says so); a `|...|` is
still one expression. Changed: `task::run(f)` starts a function that gives
nothing as a task that can be joined, and the `spawn` message names it;
`proc::run_within` now ends a process that never stops writing (it checked
the time only when the process was quiet).

## Rust types by value; a long session, and where its time went

**Structs and enums cross to Rust.** A `rust fn` whose signature names a
struct, enum, option, map or result now gets a Rust value of a generated
type in its body and may return one (before, all of these crossed as an
opaque `caudle::Any`). A Rust `Result` returned where the signature says
`result[...]` is that result, where before every `Err` was a fault. With
`serde` and `serde_json` declared the generated types derive `Serialize`
and `Deserialize`, and `shape(x)` turns a crate's type into a Caudle struct
of the same shape. `==` and `print` work on a `rust type` once the program
defines `name_eq` and `name_str`. Checked on a program of 17 Rust functions
run five ways with every block freed. Found on the way: a failing `expect`
that had to print a map crashed the test.

**A long session (round 45).** One Opus agent built the ticketing server
through eight stages (store with replay, a query language, HTTP API,
escalation and long-polling, accounts, history and undo, notifications with
retry, compaction and metrics) in one sitting. Its own counts, which I
checked against the wrapper's log and the transcript:

| | |
|---|---|
| Wall time | 22 min 8 s |
| Caudle written | 3,410 lines in 14 files, 33 tests |
| End-to-end checks | 196, passing under `run` and against the built program |
| `put` | 30, of which 4 refused (26 s lost in all) |
| `build` | 1, at the end (6.4 s) |
| Compiler or runtime bugs found | 0 confirmed; 1 wrong note |

Where the 22 minutes went, from `eval/session_time.py`:

| | time | share |
|---|---|---|
| Model thinking | 8:05 | 36.5% |
| Model writing (182 tokens a second) | 12:10 | 54.9% |
| Tools running | 1:52 | 8.4% |
| of which the compiler's `put`, `test`, `build` | 0:17 | 1.3% |

The compiler is 1.3% of the session; refusals cost 2%. Writing is over
half. The largest single thing written that the language could have
removed is about 290 lines of hand-written JSON encoding and decoding for
structs and enums.

Fixed from its friction list: the note "`x` is changed but never read" was
wrong for `x = f(x)` where `f` is a function of the program; `return
fault(...)` is accepted; `map_err` works on a plain `result`; a failed
`expect a && b` names the part that failed and shows its sides.

Added after: `derive json Name` writes `name_to_json` and `name_from_json`
for a struct or enum and the types it holds, as ordinary definitions that
are written again whenever the type changes. Not yet measured in a session.

Not fixed yet: no documented way to stop `http::serve`; an `if` before the value in a `match`
arm used as a value; the directory a test runs in is not documented.

## A feature added to a large existing codebase, in Caudle and in Rust

The most realistic test so far: the same sizable feature added by an agent
to the same program in both languages, each agent new to its codebase.

**The codebase.** jaq, a jq clone in Rust (MIT; `jaq-core`, `jaq-std`,
`jaq-json` and the command line: about 8,300 lines, 358 tests). An Opus
agent ported those crates to Caudle in 56 minutes: 6,500 lines, 229 unit
tests, no jaq crate used, `libm`, `regex-bites` and `jiff` wrapped. The bar
was 609 cases recorded from jaq's own test suites, run through each
binary: the Rust original and the Caudle port both pass 609 of 609 (checked
by me, not taken from the report). Each case is also a Caudle test, so the
port has 838 tests; a full run takes 11 s, against 6.5 s for a warm
`cargo test`.

**The feature.** A `case SUBJECT of PATTERN [if GUARD] then BODY; ... end`
expression (literal, variable, type, array, object, rest, `as` and `|`
patterns; guards; laziness; paths and updates; compile-time errors), which
neither jq nor jaq has. It touches the parser, compiler, interpreter and
path handling. Both agents got the same specification and were scored on
64 cases they did not see, written from it by hand, plus the 609.

**Results**, two runs each, Opus, warm builds on both sides:

| | Caudle 1 | Caudle 2 | Rust 1 | Rust 2 |
|---|---|---|---|---|
| Unseen cases passed | 64/64 | 64/64 | 64/64 | 64/64 |
| Earlier cases still passing | 609 | 609 | 609 | 609 |
| Wall time | 7:19 | 9:32 | 9:29 | 9:04 |
| Model thinking | 2:30 | 2:43 | 4:22 | 3:55 |
| Model writing | 3:03 | 3:20 | 4:07 | 4:15 |
| Tokens written | 31k | 35k | 50k | 49k |
| Tools running | 1:50 | 3:28 | 0:59 | 0:54 |
| of which release builds | 1:19 (1) | 2:40 (2) | 0:32 (2) | 0:34 (6) |
| Test definitions added | 53 | 66 | 13 | 16 |
| Checks in them (Rust: counted roughly) | 53 | 66 | 67 | 103 |
| Feature code written, characters | 13.5k | 12.6k | 16.6k | 16.6k |
| All code typed in the session, characters | 30k | 37k | 48k | 46k |
| Compiler refusals | 0 | 0 | 2 | 1 |

What this shows, and does not:

- No difference in correctness: all four are complete.
- No difference in wall time that two runs can show (mean 8:26 against
  9:17).
- The model's own time is lower in Caudle in both runs (5:33 and 6:03
  against 8:29 and 8:10), with about a third fewer tokens written. This
  includes reading the language guide, which the Rust agents did not have
  to do.
- Caudle gives that back in tool time, and nearly all of it is the release
  build: about 80 s each, against about 6 s for an incremental
  `cargo build --release`. The second Caudle run built twice and lost its
  lead there. The build is the thing to fix.
- The finished Caudle change is about a fifth smaller than the Rust one,
  which explains only a small part of the gap in what was typed: the Rust
  agents typed about 1.9 times their final code and ran about twice the
  volume of reading commands, the Caudle agents about 1.4 to 1.7 times.
  The Caudle codebase was itself written by the same model an hour before;
  jaq is a person's, with a trait-heavy design. That may account for some
  of the thinking time, and two runs cannot separate it from the language.
- The Rust agents wrote as many checks as the Caudle ones, in fewer and
  longer test functions, as jaq's own tests are written.
- The release build in these runs took about 80 s. Two causes, both fixed
  after: the build was one unit (now parts by default), and, the larger,
  a function that hands itself a function written in place (as the
  port's `path::update` does) was written again for each such function
  until a limit of 4,000 copies: 549,000 lines of C for 6,500 of Caudle.
  Bounded at three deep, the same program is 53,000 lines of C and builds
  in 1.5 s (5 s as one unit), a quarter the size, at the same speed on six
  filters timed. A rebuild after changing one function takes 0.6 s.
- The control for the codebase. An agent translated the Caudle port into
  Rust, design for design (22:44; 7,830 lines for 6,500; 609 of 609 and
  the 229 tests, checked here; 11 of 64 on the unseen cases, as jaq).
  Two fresh agents then added the same feature to it, the brief the same
  as the jaq one but for the codebase described:

  | | Rust twin 1 | Rust twin 2 | Caudle 1 | Caudle 2 | jaq 1 | jaq 2 |
  |---|---|---|---|---|---|---|
  | Unseen cases, of 64 | 64 | 64 | 64 | 64 | 64 | 64 |
  | Recorded cases, of 609 | 609 | 609 | 609 | 609 | 609 | 609 |
  | Wall time | 5:48 | 5:19 | 7:19 | 9:32 | 9:29 | 9:04 |
  | Without release builds | 5:42 | 5:13 | 6:00 | 6:52 | 8:57 | 8:30 |
  | Thinking | 2:15 | 1:51 | 2:30 | 2:43 | 4:22 | 3:55 |
  | Tokens written | 35k | 31k | 31k | 35k | 50k | 49k |
  | Feature code, characters | 24.3k | 24.5k | 13.5k | 12.6k | 16.6k | 16.6k |
  | Failed compiles or tests | 2 | 1 | 0 | 0 | 2 | 1 |

  (Twin feature code here includes its tests, which sit in the same
  files; the others' figures do not.) So the time Caudle saved against
  jaq was the codebase, not the language: on a Rust codebase of the same
  design the Rust agents were as quick or a little quicker, at the same
  tokens. Nothing here shows Caudle ahead of Rust for this task; it shows
  it level, with a guide to read first and no failed compiles.
- The release builds were in the brief, not needed by the agents: nothing
  was fixed after one in either Caudle run. Without them on both sides the
  wall times are 6:00 and 6:52 against 8:57 and 8:30.
- The specification contradicted itself (whether `else` needs a `;`); all
  four agents noticed and accepted both forms.

From the port's and the feature runs' friction lists: no move out of a
value that has a second holder (in-place accumulation needed special
paths); a built program printed an unasked note about copying on stderr
(now only `caudle run` does); `match mut` cannot replace the whole value;
a `put` of new tests reran hundreds of unrelated tests and left some
pending; the note about a comment not kept is repeated on every write.
