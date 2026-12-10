# Feedback: redact task (Caudle + Rust `regex`)

Result: work.db passed the TASK.md example on the first run, and also handled empty input,
a last line with no line break, CRLF input, non-UTF-8 bytes, `$` in the input,
and back-to-back emails (`foo@bar.com123@x.io` -> `<email><email>`).
Program: 3 `rust fn`s (compile, count_matches, replace_literal), 1 `rust type`, a 20-line `main`.

## Spec problems
- "Using Rust" did not say whether a body's result is converted with `?`/`Into`. I returned
  `regex::bytes::Regex::new(pattern)` (a `Result<Regex, Error>`) where the signature says
  `-> Re`. The spec's own example does this, and the bullet about `Result` comes later, so it
  worked, but it took me two readings to see that `Result<T,E>` is accepted for any declared
  return type `T`. One sentence would fix it: "a body declared `-> T` may return `T` or `Result<T, E>`".
- The table does not say which integer type is allowed for `int` results. `usize` from
  `.count()` worked ("any integer type"), but it does not say what happens if a `u64`/`usize`
  value is too big for `i64` (wrap? fault?).
- `_bytes` parameters: the spec says they arrive as `&[u8]`, but not whether a returned
  `Vec<u8>` / `Cow<[u8]>` is accepted. `Vec<u8>` is in the table, but `Cow<[u8]>` (what
  `regex::bytes::Regex::replace_all` returns) is not, so I added `.into_owned()` to be safe.
  I did not test whether `Cow<[u8]>` works on its own.
- It was not clear whether the body is a closure that can *borrow* parameters in its return value.
  `re.replace_all(s, with)` returning a `Cow<str>` that borrows `s` compiled fine, so it can.
  Saying so would help.
- `rust type`: it does not say whether `&self` methods that need `&Regex` work when they receive
  `&mut Regex`. They do (auto-reborrow), but a Rust reader might wonder.
- The example uses the `regex` crate but does not warn that `input()` text which is not UTF-8
  faults when passed as `text` ("a text passed to Rust is not valid UTF-8"). The `_bytes`
  note is there, but it would help to tell people to use `regex::bytes` together with `_bytes`
  whenever input can be arbitrary bytes. That is what I did.

## Missing features
- None really for this task. A single Rust call that returns the replaced text *and* the count
  would have been nice. Without tuples or structs crossing, I made two calls per pattern
  (count, then replace), so each line is scanned twice. That cost about 4 extra lines. The other
  option was returning a `list[text]` with the count as text and `parse_int` on it, which is uglier.

## Tool problems
- None blocking. `put` with a new crate took ~2.6 s wall (12 s CPU). That was fine, and
  the time was not reported, so I could not tell what was cached.
- Rust compile errors were very good. With a deliberate error (`count() + "x"`) I got:
  `Error in rust fn `cnt`: [E0277]: cannot add `&str` to `usize`  --> rust fn `cnt`, line 2`
  with the source line and caret, numbered from the `rust fn` line as promised. It pointed at
  exactly the right place, with no generated-wrapper noise.
- Runtime Rust errors (`Err` from `Regex::new("(")`) printed the full multi-line regex error
  plus the Caudle call site. Good.

## Mistakes
- None in work.db: there were no rejected writes, and the first run was correct. The only rejected
  write was my deliberate Rust type error in a throwaway database, to see what the error looked like.
- I nearly used `regex::Regex` with `&str`. That would have faulted on non-UTF-8 input lines.
  The cause was the unfamiliar language/interop rules, and I caught it by reading the `_bytes` note.
- I also nearly used plain `replace_all` with `"<email>"`. That is harmless here (no `$`), but
  the spec's warning about `NoExpand` was helpful, so I used `NoExpand` anyway.

## What worked well
- The Rust interop is very low-friction. `crate`, `rust type`, and a closure-style body behaved
  exactly as I expected, the borrow and `Result` handling just worked, and compile errors map
  cleanly to definition-relative lines.
- `put` output (one `ok` line per definition plus "checked N of N") is clear.
- `input()` semantics (CR stripping, no trailing empty line) are precisely specified, so the
  edge cases were easy to reason about.
