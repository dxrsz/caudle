# Caudle: using Rust

This continues SPEC.md. Print it with `caudle help rust`.

## Using Rust

A definition can be written in Rust, and can use crates from crates.io.

```
crate regex = "1"

rust type Regex = regex::Regex

rust fn compile(pattern: text) -> Regex {
    regex::Regex::new(pattern)
}

rust fn find_all(re: Regex, s: text) -> list[text] {
    re.find_iter(s).map(|m| m.as_str()).collect::<Vec<_>>()
}

rust fn replace_all(re: Regex, s: text, with: text) -> text = regex::Regex::replace_all

fn main() {
  let re = compile("[0-9]+")
  print(join(find_all(re, "a1 b22"), ","))
}
```

- `crate NAME = SPEC` adds a dependency. SPEC is what follows `NAME =` in a
  Cargo.toml: `"1"`, or `{ version = "1", features = ["derive"] }`, or
  `{ package = "name-with-dashes", version = "1" }`.
- In the example, `compile` is declared to return `Regex` but its body
  returns Rust's `Result<Regex, _>`. That is allowed for any `rust fn`: `Ok`
  gives the value and `Err` stops the program with that error.
- `rust fn` has a Caudle signature and a Rust body. It is called from Caudle like
  any function. The body is the body of a Rust closure: its last expression
  (or `return`) is the result.
- `rust fn name(...) -> T = some::rust::path` calls that Rust function with
  the parameters, in order.
- `rust type Name = rust::path::Type` makes a Rust type usable in Caudle as an
  opaque value. It has no fields and cannot be built in Caudle; it comes from a
  `rust fn` and is passed back to others.

### Rust calling Caudle

A `rust fn` may take a function as a parameter and call it, any number of
times, before it returns. This is how Rust code that owns a loop (a server,
an event loop, a parser) drives a Caudle program.

```
// Rust reads the file; Caudle decides what to do with each line.
rust fn each_line(path: text, mut state: Totals, visit: fn(mut Totals, text)) {
    if let Ok(contents) = std::fs::read_to_string(path) {
        for line in contents.lines() {
            visit(state, line);
        }
    }
}

struct Totals { lines: int, bytes: int }

fn count(mut t: Totals, line: text) {
  t.lines += 1
  t.bytes += len(line)
}

fn main() {
  var t = Totals { lines: 0, bytes: 0 }
  each_line("notes.txt", t, count)
  print(t.lines)
}
```

- In the Rust body a function parameter is a closure. Its arguments and
  result convert by the table below, in the other direction: a `text`
  argument is passed as `&str` and a `text` result comes back as `&str`.
- A value of any other Caudle type (a struct, enum, map, `big`, `result`, a
  list of structs) crosses as `caudle::Any`: Rust cannot look inside it, but can
  keep it, copy it, pass it to a callback, and return it. Like any value, it
  is its own: a callback that changes one changes its own copy.
- State that callbacks change is a `mut` parameter, as above. In Rust it is a
  `caudle::Mut`: the caller's value, where it is. Rust can pass it to a
  callback whose parameter is `mut`, as many times as it likes, and nothing
  else; it is good until the `rust fn` returns. `t` in `main` has the counts
  afterwards.
- While a `rust fn` is running with a `rust type` value, that value is lent
  to it. Using the same value again before it returns (passing it twice, or
  a callback calling a `rust fn` with it) is a fault. Give the callback what
  it needs some other way, or keep the value out of the outer call.
- Callbacks must happen on the thread the program runs on. Calling one from
  another thread is a fault.

How values cross:

| Caudle type | The Rust body receives | The Rust body may return |
|---|---|---|
| `int` | `i64` | any integer type |
| `bool` | `bool` | `bool` |
| `text` | `&str` (a fault if it is not UTF-8) | `String`, `&str`, `Cow<str>`, `char`, `Vec<u8>`, `&[u8]`, `Cow<[u8]>` |
| `list[T]` | `Vec<...>` of the above (`Vec<&str>` for `list[text]`) | `Vec<...>` of the above |
| `float` | `f64` | `f64`, `f32` |
| `(A, B)` (up to four parts) | a Rust tuple of the above | a Rust tuple of the above |
| a `rust type` | `&mut Type` | `Type` |
| `fn(A) -> R` | a closure `Fn(A) -> R` | (cannot be returned) |
| any other type | `caudle::Any` | `caudle::Any` |
| nothing | | `()` |

- Any `text` parameter whose name ends in `_bytes` arrives as `&[u8]` with no
  UTF-8 check: `rust fn count(re: Regex, line_bytes: text) -> int`. Use this,
  with a byte-oriented API such as `regex::bytes::Regex`, for text that came
  from `input()` and may not be UTF-8; a plain `text` parameter would fault.
  With the `regex` crate, start such a pattern with `(?-u)`: otherwise
  classes like `\S` and `.` match only valid UTF-8 and the line will not
  match.
- Inside a Rust body, refer to a `rust type` by its Rust path
  (`regex::Regex`), not its Caudle name. A `rust type` cannot be put inside a
  tuple or list that crosses. A crate needed only for its traits still needs
  its own `crate` line.
- Structs, enums, maps, `big` and `result` cross only as `caudle::Any`; to let
  Rust read their contents, pass the parts. To return several things, return
  a tuple. A Rust `Result` returned from a body
  is not a Caudle `result`: its `Err` is a fault.
- Inside a body you may write `use` lines and call `&self` or `&mut self`
  methods on a `rust type` parameter.
- The `= path` form passes the parameters exactly as received. It suits
  simple functions; write a body when you need a conversion or an option
  (for example `regex`'s `replace_all` treats `$` in the replacement
  specially, and a body can wrap it in `regex::NoExpand`).
- A body may return `Result<T, E>` for any `E` that implements `Display`. `Ok`
  gives the value; `Err` is a fault with the error as its message. A panic is
  also a fault.
- Rust is compiled when you `put` it. A Rust compile error refuses the write
  like any other error. Its line numbers count within that one definition, with
  the `rust fn` line as line 1 (unlike Caudle errors, which count within the
  submitted text). The
  first `put` that adds a crate downloads and builds it, which takes longer.
- Lists and text are copied across; a `rust type` value is shared.
