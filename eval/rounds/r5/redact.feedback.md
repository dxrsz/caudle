# Feedback: redact task (Caudle + Rust interop)

Result: the program (`work.db`, 5 definitions, ~30 lines) was accepted on the first
`put` and produced the expected output for the TASK.md example and my edge cases
(non-UTF-8 bytes, `$` in input, empty lines, CRLF, adjacent emails, digits glued to
an email, 30-digit runs, empty input). Total time was small; the Rust interop went
smoothly.

## Spec problems

- **Using Rust, byte regexes**: the `_bytes` suffix rule is documented, but the
  example only shows `regex::Regex` on `&str`. Since `input()` explicitly allows
  non-UTF-8 text and a `text` param otherwise *faults* on non-UTF-8, it would help
  to say outright "for arbitrary input use `regex::bytes::Regex` with `_bytes`
  params". I had to infer that `Cow<[u8]>` (from `bytes::Regex::replace_all`) is
  not in the return table, so I called `.into_owned()` to get `Vec<u8>`. Is
  `Cow<[u8]>` accepted? The table lists `Cow<str>` but not `Cow<[u8]>`; unclear.
- **`_bytes` on a param that is not the "main" input**: I used `with_bytes` for the
  replacement text too, and it worked as `&[u8]`; the spec's single example made
  me unsure whether the suffix applies to any `text` param. It does, apparently.
- **Return of `Result` from a body**: stated, and `Regex::new(pattern)` returning
  `Result<Regex, Error>` worked as `-> BytesRegex`. Fine, but the example in the
  section relies on this silently (`compile` returns `Result`, signature says
  `Regex`); a one-line comment in the example would make that obvious.
- **Line numbers for Rust errors**: "lines numbered from the `rust fn` line" is
  correct but ambiguous: is the `rust fn` line line 0 or 1? Experiment: it is line
  1 (the first body line is "line 2"). This differs from the general rule that
  `put` line numbers refer to the submitted text, which could confuse when
  putting a long file.
- `= path` form: the doc says `replace_all` treats `$` specially; I confirmed
  `rep(r, "banana", "$0$0")` gives `baanaanaa`. The warning is accurate and was
  useful.
- Not stated: whether a `rust type` value can be used in a `let` and passed around
  repeatedly (it can, since "shared"), and whether a crate is rebuilt per `put`
  (second puts were fast).

## Missing features

- None really needed for this task. Counting matches I did in Rust inside the same
  call as the replace (`find_iter(..).count()`), returning a `(text, int)` tuple
  (1 line). In pure Caudle there would be no way to do regexes at all (would be a
  ~60-line hand-written matcher for these two patterns).

## Tool problems

- None blocking. The first `put` with the crate took ~2.6 s wall time (crate
  presumably cached already, or fast build), output was clear:
  `ok  rust fn replace_count(...) (added)`.
- Rust compile error (deliberate, in a scratch db) was reported well:
  `Error in rust fn `cnt`: [E0308]: mismatched types --> rust fn `cnt`, line 2`
  with rustc's caret diagram, pointing at the exact line of my body, and
  `nothing was changed`. It names the definition, which is what matters; but the
  line is relative to the `rust fn`, not the submitted file (file line 9).
- `caudle show replace_count` in a db that lacks it says `no definition named
  ...`: clear.

## Mistakes

- None in work.db: no rejected writes, no wrong results. In a scratch db I made
  one deliberate Rust type error to test the reporting (see above); the error
  pointed to the right place.
- I double-checked that the Caudle string `"\\."` becomes the regex `\.` (it does:
  `x@y.z` is correctly not an email).

## What worked well

- Rust interop is very low-friction: `crate`, `rust type`, `rust fn` with a body,
  tuples returned to Caudle destructure with `let (a, n) = ...`, and `Result` errors
  become faults automatically.
- The `_bytes` convention neatly solves non-UTF-8 input; bytes `\xff\xfe`
  passed through unchanged.
- `put` checks the whole file and reports per-definition `ok` lines; Rust compile
  errors are rustc's own diagnostics, renumbered to the definition.
- The spec's explicit warning about `$` in `replace_all` replacements, with the
  `NoExpand` hint, prevented a real bug (input lines are not the replacement here,
  but the hint made me use `NoExpand` defensively).
