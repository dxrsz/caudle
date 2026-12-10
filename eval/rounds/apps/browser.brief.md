# Brief: Caudle logic for the browser

Build a library of Caudle functions meant to run inside a web page as
WebAssembly: a **Markdown-to-HTML renderer** (headings, paragraphs, emphasis,
code spans and fenced code blocks, links, ordered and unordered lists with
nesting, block quotes, HTML escaping) plus a few helpers a page would call
(`word_count`, `outline` returning the headings as a list of
`(level, text)`, `slugify`).

Then run it as WebAssembly both ways SPEC.md describes ("Running in a
browser"): compiled, and interpreted from a bundle that is replaced while the
module is running.

- You have no browser. Test under Node instead. `./wasm-example/` is a small
  working Rust crate, Node script and shell script that do exactly this for a
  different set of functions: copy and adapt it. You may read everything in
  that folder.
- The interpreted flavour needs the `caudle` Rust library as a path dependency.
  It is at `<the caudle repository>` (the example's Cargo.toml points at it
  with a relative path; use the absolute one). You may depend on it. Do not
  read its source.
- The machine already has `clang` with a wasm32 target, the
  `wasm32-unknown-unknown` Rust target, and `node`. `cargo` may use the
  network to fetch crates if it needs any; use it for nothing else.
- Check that the compiled WebAssembly, the interpreted WebAssembly, and the
  native program (`run`, and a release `build`) all produce identical HTML for
  a good set of documents, including nasty ones.
- Exercise replacing definitions in a running module: a changed body, a
  changed helper that the exported functions use, a changed signature, a
  definition that no longer type-checks (can that even reach a bundle?), a
  bundle that is cut off halfway.
- Look at memory: many calls, large documents.
