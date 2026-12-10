# Brief: a JSON query tool that leans on Rust

A command-line tool: it reads JSON documents (one per line of standard input)
and applies a query given in the environment variable `QUERY`, printing
results. Think of a small `jq`.

- Use Rust crates through Caudle's Rust interop: `serde_json` for parsing and
  printing, `regex` for a `test("...")` filter, and at least one more crate of
  your choice. The network may be used by `cargo` to fetch crates, and for
  nothing else.
- Keep the query language (parsing it, evaluating it) in Caudle: field access
  `.a.b`, indexing `.[0]`, iteration `.[]`, pipes `|`, `select(...)` with
  comparisons, `length`, `keys`, `map(...)`, `sort_by(...)`, and arithmetic.
- JSON values must travel between Rust and Caudle. SPEC.md gives you several
  ways: converted data, opaque handles to Rust values (`rust type`), opaque
  Caudle values passed through Rust, and **Rust calling back into Caudle**. Use
  more than one of them, including at least one callback where Rust walks a
  structure and calls a Caudle function for each element.
- Try the awkward cases on purpose: non-UTF-8 input, very large numbers, deep
  nesting, a Rust panic, a Rust `Err`, the same handle passed twice, a
  callback that calls back into Rust.

Aim for a couple of hundred lines of Caudle plus the Rust shims.
