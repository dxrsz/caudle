# FEEDBACK

The program is in `work.db` (`crate regex`, `rust type Regex = regex::bytes::Regex`,
three `rust fn`s: `compile`, `count_matches`, `replace_literal`; and Caudle `bytes_of`, `main`).
It passes the TASK.md example, empty input, a missing final newline, CRLF, `$` in the
input, adjacent/overlapping-looking emails (`a@b.cc@d.ee`, `foo@bar.com1234`),
non-UTF-8 bytes, and 100,000 lines in 0.3 s.

## Spec problems

- **Non-UTF-8 text and Rust.** SPEC says a `text` reaching Rust is `&str` and is "a fault if it
  is not UTF-8", but `text` is defined as bytes and `input()` happily returns non-UTF-8 lines.
  So the natural program (pass the line to Rust) faults on a Latin-1 byte. The spec gives no
  way to pass a `text` as bytes (`&[u8]`) to Rust even though Rust may *return* `Vec<u8>`/`&[u8]`
  as text. This asymmetry is easy to miss; I only found it by testing `printf 'caf\xe9'`.
  A `bytes` parameter mode (or receiving `&[u8]` when the Rust side asks for it) would fix it.
- **Using Rust: what `&mut Type` means for method calls.** The table says a `rust type`
  parameter arrives as `&mut Type`. It was not obvious whether `re.find_iter(s)` and the
  path form `= regex::Regex::replace_all` (which wants `&self`) would work with that; they do
  (auto-reborrow), but a sentence saying "call `&self` and `&mut self` methods directly" would help.
- **Using Rust: the path form and generics.** `rust fn replace_all(re, s, with) -> text =
  regex::Regex::replace_all` works, but `replace_all` returns `Cow<str>` and takes a generic
  `R: Replacer`; the spec doesn't say how generic parameters are resolved (they are inferred
  from the Caudle types, it seems). Also the example silently treats the replacement as a
  `$`-expanding template (`$1`, `$name`), which is a trap for a "replace with literal text"
  use. I used a closure body with `regex::NoExpand(...)` instead.
- **Using Rust: which crate types/paths are in scope.** Not stated whether `use` is allowed in a
  body or whether full paths are required. I used full paths everywhere.
- **Rust line numbers** are "from the `rust fn` line" while Caudle errors use lines of the
  submitted text. Documented, but mixing the two numbering schemes in one file is awkward;
  printing both would be nicer.
- **Relative `--db` + Rust is broken** (see Tool problems); nothing in the spec warns about it.

## Missing features

- No regex in Caudle (expected; this task is about interop).
- No way to pass bytes to Rust: wrote `bytes_of(t) -> list[int]` (7 lines in Caudle) plus a
  `Vec<i64> -> Vec<u8>` conversion line in each Rust fn (2 lines) and switched to
  `regex::bytes::Regex`. This copies each line twice more than necessary.
- No tuple/struct return across the boundary, so "replace and also count" needed two Rust
  calls per pattern (count, then replace), scanning each line twice. A Rust fn returning a
  Caudle struct (or `list[text]` with the count as text, which I didn't want) would avoid it.
  Workaround cost: ~4 extra lines, double scanning.

## Tool problems

- **Biggest issue: `--db` with a relative path breaks the first Rust `put`.** With
  `./caudle --db work.db put prog.caudle` the output was only:

  ```
  work.db/cache/rust/target/release/libcaudle_glue.a: No such file or directory (os error 2)
  nothing was changed
  ```

  The cargo target directory is apparently passed as the relative path `work.db/cache/rust/target`
  while cargo runs inside `work.db/cache/rust`, so it builds into
  `work.db/cache/rust/work.db/cache/rust/target/...` (75 MB of stray output inside the DB) and
  then caudle looks in the other place. Using an absolute path (`--db $PWD/work.db`) fixes it.
  The message gave no hint that the build itself had succeeded or that the path was the
  problem; I had to `ls -R` the database to see it. `run` with a relative path works fine.
  I deleted the stray nested directory afterwards.
- `put` of Rust takes ~2.5 s even for a body-only change (cargo relink); fine but noticeable.
- Nice: the first put that adds a crate was fast (crate download+build in a few seconds).

## Mistakes

1. First `put` rejected with the `libcaudle_glue.a` error above - cause: **the tool** (relative
   `--db` path). My Rust was actually correct.
2. First working version faulted on non-UTF-8 input (`fault: a text passed to Rust is not
   valid UTF-8`) - cause: **the language/interop** (text is bytes in Caudle but must be UTF-8 in
   Rust). Fixed by passing `list[int]` and using `regex::bytes`.
3. Intentional experiments in `scratch.db` to see Rust error reporting:
   - `let n: u32 = re.find_iter(s).count();` gave a clean rustc `E0308` with the rustc
     help text, located as `--> rust fn \`count_matches\`, line 2`. That pointed exactly to
     the right place (line 2 of that rust fn's body counting the `rust fn` line as 1).
   - With two broken fns in one put, both errors were reported (`E0599 no method named
     nonexistent` and `E0308`), each pointing at the right fn and line. But in the earlier run
     with the `u32` error, only that one was shown - fine since the others were valid.
   - A Caudle syntax error from a badly truncated file: `syntax error, line 20: expected an
     expression, found \`fn\`` - accurate.
   - A bad regex pattern at runtime: `Result::Err` became a fault whose message is the
     multi-line regex error, plus the `at main, line 2 ...` line. Good.
   None of these were logic mistakes in the final program.

## What worked well

- The Rust interop itself is very pleasant: a `rust type` plus three tiny `rust fn` bodies
  and returning `Result` for a free fault. `Cow<str>`/`Vec<u8>` return conversions just work.
- Rust compile errors are real rustc diagnostics (with help suggestions) remapped to
  "rust fn `name`, line N" - they pointed to the right place every time.
- All-or-nothing `put` with per-definition `ok ... (added / replaced, interface changed)`
  lines is clear; re-putting the whole file is safe.
- `input()`'s precise handling of the final newline and `\r\n` meant no edge-case code.
- Fast at runtime (100k lines in 0.3 s).
