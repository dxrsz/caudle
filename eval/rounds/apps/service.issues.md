# Caudle issues found while building a URL shortener service

## Bugs

### 1. `mv` of a type misses inferred `let` types; the database becomes inconsistent
- Severity: data loss (the database is left inconsistent, and `run`/`check` refuse until you fix it by hand)
- Repro: `repro/mv_inferred_types.sh` and `repro/mv_rust_type.sh`
- What happens: `show --stored` writes the inferred type into each `let`
  (`let t: (P, E) = pair()`). If a function names a type only through such an
  inferred `let`, `mv` does not rewrite it. Two cases:
  - a struct or enum that appears only nested inside the inferred type
    (`fn(P) -> int`, `(P, E)`, `list[map[text, P]]`). A bare `let p: P = mk()` *is* rewritten.
  - any `rust type`, even as the whole type (`let c = counter()` where `counter() -> Counter`).
  `mv` reports success ("rewrote 3 stored definition(s)"). Then `check` and every `run` print
  `database is inconsistent: fn main: line 2: unknown type P`.
- Expected: `mv` rewrites every occurrence, or refuses.
- Probable cause: such functions are not recorded as users of the type. After I `put` `main`
  back with an explicit `let c: Ctr`, a second `mv` rewrote it ("rewrote 7" instead of "6").
- Workaround: `show --stored NAME`, fix the type with sed, and `put` it back. A field change to
  the struct *is* rechecked correctly in the same situation. Only `mv` is affected.

### 2. Deep recursion: the interpreter aborts with a Rust stack overflow, and the modes disagree
- Severity: crash (and a difference between modes)
- Repro: `repro/deep_recursion.caudle` (non-tail `1 + deep(n - 1)`)
- What happens:
  - n = 1,000,000: `run --interp` dies with `thread 'main' has overflowed its stack` /
    `fatal runtime error: stack overflow, aborting` and exit 134. Compiled and release print 1000000.
    The interpreter's limit is between 200k and 400k frames.
  - n = 200,000,000: compiled (`warm` then `run --no-warm`) aborts the same way. The release build prints the answer.
  - The same happens inside a Rust callback (`call1(n, deep)`).
- Expected: the same result in every mode. At least, running out of stack should be a Caudle
  `fault:` with exit 2, not a Rust abort with exit 134. The spec only promises "thousands of
  calls deep is fine", so the limit is within spec. The abort and the mode difference are not.

No other differences between interpreted, compiled, `--mix 0/1` and release builds turned up
in anything I ran (see "What you built").

## Spec problems

- **Program arguments.** Nothing says how a program gets its command-line arguments or the
  environment. I needed a port and a log path and wrote `rust fn env_or(name, fallback)` to
  read them. It is unclear whether this was left out on purpose.
- **Caudle names inside Rust bodies.** "`rust type Name = rust::path::Type` makes a Rust type
  usable in Caudle." I guessed that the Caudle name would also be visible in Rust bodies.
  `let c: Counter = ...` inside a `rust fn` fails with `E0425 cannot find type Counter`. The
  spec should say that bodies must use the Rust path.
- **Escapes.** `\r` is not accepted in text or character literals, and there is no `\xNN`.
  The spec's list (`\n \t \" \\`) is accurate, but HTTP and CRLF work keeps needing `chr(13)`.
  A wish more than an error.
- **Float printing.** "the shortest text that reads back the same, always with a `.` or an
  exponent: `100.0`, `0.1`, `1e+21`". The point where exponent form starts is not given:
  `1e20` prints as `1e+20` and `123456789012345680000.0` as `1.2345678901234568e+20`.
- **"Recursion thousands of calls deep is fine."** This is vague. The limits are about 300k
  frames interpreted and tens of millions compiled (see bug 2).
- **Rust `?` in bodies.** The spec says bodies may return `Result`, but a body that uses `?`
  and ends in `Ok(())` needs `Ok::<(), E>(())` because it is a closure. A one-line example
  would help.

## Friction

- **Error messages quote a third form of the code.** An error about a stored definition says
  "line numbers are those of `caudle show`" but quotes e.g. `map_set(st.links, slug, ...)` or
  `print_int(l[0].x)`. That is neither the `show` form (`st.links[slug] = ...`) nor the
  `--stored` form (`@map_set`). Mildly confusing, about 2 minutes.
- **Faults have no location in release builds.** A fault in a release build has no
  `at fn, line` line. The spec says this only for `caudle run`, so it is correct, but it makes
  release-vs-run diffs noisy.
- **First tiny_http `put`.** It took about 3 s and needed no special steps. Very smooth.
- Overall the friction was low. The Rust-calls-Caudle server loop (`serve(port, state, handler,
  should_stop)`, with `caudle::Any` state and a 4-tuple result) worked on the first try in all modes.

## What you built

- **Size:** a URL shortener in `app.db`, with 49 definitions (about 640 lines in
  `show --all`). Six are `rust fn`s using the `tiny_http` crate: `serve`, `now_secs`,
  `read_lines`, `append_line`, `ends_cleanly`, `env_or`. It was built in 12 `put` stages
  (sources in `src/`). Along the way I changed `Store` fields and `new_store`'s signature,
  added `Link.last_visit` (which forced the users to be resubmitted), renamed `match_form` to
  `form_pair`, `main` to `offline_main`, and `Store` to `LinkStore` (a type used in a `rust fn`
  signature, which was rewritten correctly).
- **Features:**
  - `POST /links`: form body; the URL and slug are validated; a slug is generated if none is given; 409 if the slug is taken.
  - `GET /<slug>`: 302 redirect, counts the visit in a per-minute bucket.
  - `GET /links`: `contains`, `min_visits`, `sort=visits|-visits|slug|created`, `limit`.
  - `GET /links/<slug>` and `GET /links/<slug>/stats?period=minute|hour|day`.
  - `PUT` and `DELETE /links/<slug>`.
  - An append-only, fsynced log that is replayed at start. Broken lines are skipped and a
    torn last line is closed off.
  - `POST /shutdown` stops the server cleanly (exit 0).
  - Routing, validation, form decoding, JSON and the log format are all in Caudle.
- **How it was verified:**
  - `test/ref.py` is a Python reference of the request handler. A random generator makes
    400–800 requests, including invalid ones. The Caudle handler runs offline
    (`SHORT_MODE=offline`) and is restarted twice mid-stream (`test/restart.sh`). Output is
    identical to the reference for 9 seeds in interpreted, compiled, `--mix 0`, `--mix 1` and
    release modes.
  - `test/e2e.sh` runs 25 curl requests over HTTP, including a restart, in every mode. The
    outputs are identical after masking timestamps and ports.
  - `test/load.sh` sends 2000 parallel curl visits (8 at a time) in each mode. Counts are
    exact, and they survive a restart.
  - A replay of a 200k-line log matches a Python count.
- **Release executable:** `./shortener`
  (`SHORT_PORT=19142 SHORT_LOG=links.log ./shortener`; stop with `curl -X POST localhost:19142/shutdown`).
- **Language probes:** `probe/p1`–`p6` cover numerics, text, maps, sorting and Rust interop
  (callbacks, `Any`, lending, UTF-8 faults, tuples). All matched across modes, apart from bug 2.
- **Not done:** no SIGINT handling (shutdown is only over HTTP), and no log compaction.
