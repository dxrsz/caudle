# ISSUES: JSON query tool (small jq) in Caudle

All repros are in `./repro/`. `repro/run_all.sh FILE...` puts each file into a
fresh database and runs it interpreted (`run --interp --no-warm`), compiled
(`warm` then `run --no-warm`) and released (`build -o`, then the executable).

## Bugs

### 1. `a[f()] += x` runs `f()` twice and updates the wrong item (wrong result)

`put` rewrites a compound assignment into a plain one, copying the target
expression, so side effects in the index (or in a call on the left of `.field`)
happen twice. Same in all three modes; `show` and `show --stored` both print the
rewritten form `xs[next(c)] = xs[next(c)] + 5`.

Repro: `repro/q_compound_assign.caudle`

```
xs[next(c)] += 5      // xs = [10,20,30,40], next() returns 1 and then 2
pick(d).n += 1
```

Got: `next` is called twice, then `xs[1] = xs[2] + 5`, giving `10 35 30 40`.
`pick` is also called twice.
Expected: one call, with `xs[1]` going from 20 to 25. SPEC.md lists `+=` only as
shorthand ("`total += x // also -= *= /= %=`") and says nothing about evaluating
the target twice.

### 2. Release executables crash on deep Rust stacks that work under `caudle run` (crash, output lost)

A built executable has a much smaller stack for Rust code, or for Rust and Caudle
calling each other, than `caudle run` does. When it overflows, the process dies
with SIGSEGV (exit 139) and no message, and everything printed before that is
lost.

- `repro/j_deep_bounce.caudle`: a Rust fn and a Caudle callback recursing into each
  other 50,000 deep. Interpreted and compiled both print `start` and `50000`.
  The release build prints nothing and exits 139. The limit is about 43,000
  (`repro/k_deep_recursion.caudle`, `MODE=bounce N=44000`). Pure Caudle recursion
  in the release build is fine to at least 3,000,000.
- `repro/l_rust_stack.caudle`: plain Rust recursion with no callbacks.
  Interpreted and compiled reach 1,000,000. The release build segfaults
  somewhere between 60,000 and 100,000, and the `start` and `10000` lines it
  printed first are lost.
- How the app hits it: with serde's recursion limit turned off, a JSON line
  nested 20,000 deep works under `caudle run` but crashes the release binary
  (exit 139, empty output, even for the lines before it).

Expected: the same limits in every mode, or at least a fault message, with
earlier output still written as SPEC "Faults"/"Costs" promises ("output printed
before a fault is still written").

### 3. The interpreter aborts on deep pure-Caudle recursion that compiled code handles (crash, mode difference)

`repro/k_deep_recursion.caudle` with `MODE=plain N=400000`. Interpreted, it
aborts with Rust's `thread 'main' has overflowed its stack / fatal runtime
error: stack overflow` (exit 134), which is not a Caudle fault. Compiled and
release both return 400000 (and still work at 3,000,000). 200,000 works in the
interpreter. This is far past SPEC's "thousands of calls deep is fine", so it is
low impact, but the modes do differ.

No other differences between the modes turned up. The checks that agreed: 64
hand-written queries, 240 random query × 200-document runs, 6,300 bigint
arithmetic checks against Python, 3,000 random floats through `str`, and the
`--mix 0` and `--mix 1` runs.

## Spec problems

- "`show` prints what you would write, with one difference: every `let` and
  `var` carries its type." It also rewrites `x += 1` as `x = x + 1`, which is
  not equivalent (bug 1), and reformats the code.
- "`(A, B)` (up to four parts) | a Rust tuple of the above". I read this as
  allowing a `rust type` inside a tuple, for example `-> (bool, Json)` to
  return "parsed ok + handle". The tool refuses it
  (`repro/p_tuple_with_rust_type.caudle`). Strictly, "the above" excludes rows
  below it, so the spec may be right, but it left me guessing. The error is
  also hard to read: it quotes generated code
  (`caudle::IntoCaudle::<(caudle::Bool, caudle::Opaque,)>::into_caudle(out)`), points at
  line 4 of a 3-line body, and its help points at `impl IntoCaudle<Opaque> for
  Any` "line 1".
- "Any `text` parameter whose name ends in `_bytes` arrives as `&[u8]`". There
  is no equivalent for `list[text]`: `lines_bytes: list[text]` still does the
  UTF-8 check and faults (`repro/o_misc_interop.caudle`, last line). So there is
  no way to hand Rust a batch of raw lines.
- The spec does not say that a crate used only for its traits (here `serde`,
  for `Deserialize` with `serde_json::Deserializer`) must have its own `crate`
  line. That is reasonable once you know it. Rust compile errors also show
  line numbers from the generated file (e.g. `319 - ...`).
- The spec says nothing about stack size for Rust code, or that it differs
  between `caudle run` and `build` (bug 2).
- `is_int`: the spec says "Whether `parse_int(t)` would succeed". I relied on
  that covering the 64-bit range (it does), but the sentence is easy to read as
  a syntax-only check.

## Friction

- The fault "a text passed to Rust is not valid UTF-8" does not name the
  parameter or the function. The `at` line helps under `caudle run`, but a
  release build has no `at` line. (~5 min)
- Workflow: `show` output is the real source of truth after `mv` and
  type-annotated round trips, so my `src/*.caudle` files went stale quickly.
  Re-putting an old file would silently revert later changes, such as an older
  `main` or `Ctx`. I switched to "`show` the definitions, edit, `put`". (~10 min)
- An enum's fields can be read only through `match`, so every two-value
  operation on `J` (`compare`, `add_vals`) becomes nested matches with empty
  `else { }` arms. The code is verbose but works.
- `fault` from `main` always adds an `at main, line N` line under `caudle run`
  but not in release, so comparing stderr between modes needs filtering. This
  is as documented.
- All the awkward interop cases behaved exactly as the spec says, in all three
  modes: a Rust panic (`a_panic`), a Rust `Err` (`b_err`), the same handle
  passed twice (`c_twice`), a callback reusing the lent handle (`d_lent`), a
  different handle in a callback (`n_other_handle_in_cb`), a Caudle fault inside a
  callback (`f_fault_in_cb`, and `i_catch_fault`: Rust's `catch_unwind` cannot
  swallow it), a callback from another thread (`g_thread`), and `caudle::Any`
  stored in a Rust `Vec` across calls (`h_keep_any`). Non-UTF-8 input through a
  `_bytes` parameter works, and a plain `text` parameter faults as documented.

## What I built

A small `jq`: `QUERY='...' ./jqt < lines.jsonl`, or `caudle --db app.db run`.
Options: `RAW=1` prints strings raw, `STATS=1` prints value and string-length
stats, and the exit code is 2 if any line errored.

- Size: 82 definitions. About 1,330 lines of Caudle as `show` prints it
  (roughly 600 as written) and about 85 lines of Rust in 10 `rust fn`s. Crates:
  `serde_json` (with `arbitrary_precision`, `preserve_order` and
  `unbounded_depth`), `serde`, `regex`, `unicode-segmentation`. A snapshot is
  in `app_snapshot.caudle`.
- Query language, all in Caudle: lexer, recursive-descent parser to an enum AST,
  and a generator-style evaluator. It supports `.a.b`, `.[i]`, `.[expr]`,
  negative indices, `.[]`, `..`, `|`, `,`, postfix `?` (only the last step, as
  in jq), `select`, `map`, `sort`, `sort_by`, `length`, `keys`, `has`, `add`,
  `not`, `type`, `tostring`, `ascii_downcase`, `reverse`, `empty`,
  `test("re")` (cached compiled `Regex` handles in a Caudle map), `graphemes`
  (unicode-segmentation), `and`/`or`, comparisons using jq's total order,
  `+ - * / %` on numbers, strings, arrays and objects, unary minus, and
  `[...]`/`{...}` construction (including the `{name}` shorthand and cartesian
  products).
- Numbers: exact. Integers beyond 64 bits become `big`, and int overflow is
  promoted to `big`. That is deliberately better than jq, which rounds to
  doubles, and was checked against Python. Floats use Caudle's shortest form;
  inf is clamped like jq and nan becomes null.
- The ways values cross into and out of Rust:
  - Opaque handle: `rust type JsonValue = serde_json::Value`, plus `Regex`
    handles kept in a `map[text, Regex]`.
  - A Rust walk with a callback: `walk_json` walks the serde tree and calls the
    Caudle `on_event` once per element. It passes a Caudle `Builder` struct through
    Rust as `caudle::Any`.
  - A callback that calls back into Rust: `on_event` calls `char_count` for
    every string.
  - Converted data: Caudle turns its value into `list[(int, text)]` events, and
    `json_emit` rebuilds a serde value from them and prints it.
- Grown in stages, with refactors that broke dependents, all done through the
  tool:
  - A variant added to the `Q` enum, and a field added to its `IndexOf`
    variant.
  - Fields added to `Ctx` and `Builder`, and a field renamed in `Stats`.
  - `to_caudle`'s signature changed, and a parameter dropped from `need_array`.
  - Renames with `mv`: `to_text→json_text`, `Json→JsonValue`,
    `Keyed→SortKey` and `json_walk→walk_json`.
  - `rm sign_of_float`: refused while it was still used, then done.
- Verification:
  - `tests/run.sh`: 64 queries compared with jq 1.7 in all three modes. The 11
    differences are all intended (exact bigints, `-0`, and a few builtins I
    didn't make jq-identical: `reverse`/`has` on null, the `..d` syntax).
  - `tests/fuzz.sh`: 40 queries × 6 seeds × 200 random documents, identical to
    jq in all three modes.
  - `tests/bigcheck.sh`: 6,300 bigint `+ - * % / < ==` results identical to
    Python, plus 1,000-digit operands.
  - Deep nesting to 50,000 under `caudle run`.
  - Non-UTF-8 lines are reported per line, and the process carries on.
  - A 6.7 MB, 200k-element line runs in 0.3 s (release) and 0.7 s (interpreted).
- Not done: `//`, `reduce`, slices `.[a:b]`, function arguments with `;`,
  string interpolation, and pretty-printed output.
