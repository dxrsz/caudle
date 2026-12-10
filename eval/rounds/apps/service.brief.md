# Brief: a small web service

A URL shortener with statistics, served over HTTP, using the Rust crate
`tiny_http` (or another small synchronous HTTP crate) through Caudle's Rust
interop. The network may be used by `cargo` to fetch crates and by you to
talk to your own server on 127.0.0.1, and for nothing else.

- `POST /links` with a form body `url=...&slug=...` (slug optional: generate
  one) creates a link; validate the URL and the slug.
- `GET /<slug>` redirects (302) and counts the visit, with a timestamp bucket.
- `GET /links` lists links as JSON, with filters and sorting by visits.
- `GET /links/<slug>/stats` returns visit counts per bucket.
- `DELETE /links/<slug>`, and `PUT` to change the target.
- State survives a restart: append changes to a log file and replay it.
- A way to stop the server cleanly.

Let Rust own the accept loop and call a Caudle function per request (see "Rust
calling Caudle" in SPEC.md). Keep routing, validation, state, JSON output and
the log format in Caudle. Test it end to end with `curl`, in every way of
running, including a restart, and build a release executable. Pick a port
between 19100 and 19199.
