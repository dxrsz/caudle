# Caudle: running in a browser

This continues SPEC.md. Print it with `caudle help browser`.

## Running in a browser

`caudle build --wasm DIR NAME...` makes the named functions callable from a Rust
program compiled to WebAssembly (for example a Leptos or Yew front-end). It
writes `DIR/caudle_app.o` to link and `DIR/caudle_app.rs` to include; each
function appears in Rust under its own name.

- Data crosses as data: parameters and results of `int`, `bool`, `float`,
  `text`, or lists and tuples of those. A `result[T]` of data becomes Rust's
  `Result<T, String>`.
- Anything else (a struct, an enum, a map, an option) the page holds as it
  is: a function that returns one gives Rust a `caudle_host::Kept`, which
  Rust keeps for as long as it likes and passes to other functions as
  `&kept`. Rust cannot look inside; export a function that returns the data
  it needs. A result may be a tuple of both: `fn frame(g: Game, keys: text)
  -> (Game, list[int])`.
- No `mut` parameters: take the value plain and return the new one.
- The functions, and everything they call, must be Caudle. One that reaches a
  `rust fn` is refused.
- Each call's memory is freed when it ends, apart from what a `Kept` needs;
  a `Kept` is freed after it is dropped. `print` goes to a hook the Rust
  side sets; `input()` is empty.
- Text comes back to Rust as a `String`; bytes that are not UTF-8 are
  replaced, so keep such text as numbers if the page needs it exactly.
- A fault ends the call. By default it is a Rust panic; a page should give
  `caudle_host::set_fault` a function that throws a JavaScript exception
  instead. Either way treat a fault in a page as a bug to fix, not something
  to recover from repeatedly: each one leaves a little stack unreclaimed.
- Link the page with a larger stack than WebAssembly's default 1 MB, for
  example `cargo:rustc-link-arg=-zstack-size=16777216` in its `build.rs`.
- The same command also writes `caudle_rt.o` and `caudle_hot.rs`: the same
  functions, interpreted by a page that links the `caudle` library and loads
  their definitions as text. `caudle bundle -o FILE NAME...` keeps that text in
  FILE, rewritten after every `put`, `rm` and `mv`, so an open page can load
  each change. A change to the signature of a function the page calls is
  refused by the page until it is rebuilt; changes to bodies, and to anything
  those functions use, are picked up.
