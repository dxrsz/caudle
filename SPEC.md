# Tern: language and tool reference

This is everything a model needs to write Tern. There are no source files. A
program is a set of definitions held in a database, and you change it by
submitting definitions to `tern put`.

## Working with the database

Every command takes `--db DIR` first: `tern --db work.db ls`. The database is a
**directory** (created if missing; delete it with `rm -r`). Without `--db` the
directory is `$TERN_DB`, or `./tern.db`.

| Command | Effect |
|---|---|
| `tern ls [TEXT]` | One-line signatures of all definitions (or those whose name contains TEXT). |
| `tern show NAME...` | The text of definitions, ready to edit and `put` back. `--all` for everything. |
| `tern put [FILE...]` | Add or replace the definitions in the given text (stdin without FILE). |
| `tern rm NAME...` | Remove definitions. Refused while anything else uses them. |
| `tern mv OLD NEW` | Rename a definition and every reference to it. |
| `tern deps NAME` / `tern users NAME` | What NAME relies on / what relies on NAME. |
| `tern run` | Run `fn main()`. Standard input and output are the program's. Code runs compiled where it can; anything just edited is interpreted for that run. |

Other commands exist (`view`, `check`, `status`, `warm`, `build -o FILE`,
`reindex`; see `tern help`) but are not needed to write programs.

Rules for `put`:

- A definition whose name already exists replaces the old one. Any other name is added.
- The write is checked before anything is stored. If any definition fails to
  check, **nothing is changed** and every error found is printed. Line numbers
  refer to the text you submitted.
- Changing a function's parameter or result types, or a struct's fields,
  changes its *interface*. Every stored definition that uses it is rechecked.
  If one no longer checks, the write is refused: submit the fixed users in the
  same `put`. In particular, adding a field to a struct breaks every
  `Name { ... }` literal of it, so resubmit those functions too.
- Editing only a function's body never affects any other definition.
- Resubmitting a definition that is identical to the stored one does nothing,
  so it is safe to `put` a whole file again after changing part of it.

`show` prints what you would write, with one difference: every `let` and `var`
carries its type. The database itself keeps a more explicit form
(`show --stored`), in which built-in operations are named exactly, for example
`@text_concat(a, b)` for `a + b`. Both forms are valid input to `put`.

## Definitions

```
// Comment lines directly above a definition are kept as its documentation.
struct Point { x: int, y: int }

fn manhattan(a: Point, b: Point) -> int {
  let dx = a.x - b.x
  let dy = a.y - b.y
  return abs(dx) + abs(dy)
}

fn main() {
  print(manhattan(Point { x: 1, y: 2 }, Point { x: 4, y: 6 }))
}
```

- Function names and variable names start with a lowercase letter or `_`.
  Struct names start with a capital letter.
- Parameter types are required. Omit `-> type` when a function returns nothing.
- A function takes at most 8 parameters.
- A function that returns a value must end in `return` on every path (or in a
  call to `fault`).
- Definitions may refer to each other in any order and may be recursive.
- There are no global variables. Pass state as arguments; a struct or list
  passed to a function is shared, not copied, so the function can change it.
- A definition may have the same name as a built-in function and then takes
  its place in calls. Write `@name(...)` to call the built-in regardless. This
  includes the stored names listed at the end, such as `sort_ints`; `tern ls`
  marks every definition that does this.
- Comments inside a function body are accepted but not stored.

## Types

| Type | Notes |
|---|---|
| `int` | 64-bit signed; `+ - *` wrap around on overflow. |
| `bool` | `true`, `false`. |
| `text` | A sequence of bytes. Cannot be changed in place. |
| `list[T]` | Growable, zero-based. |
| `map[K, V]` | K is `int` or `text`. Remembers the order keys were first added. |
| `Name` | A struct, or an enum: one of several variants (see "Enums"). |

There is no null, no floating point, no tuples, no function values and no user
generics. To return several things, return a struct. To report failure,
return an enum such as `enum Parsed { Ok(value: int), Err(message: text) }`.
For a set, use `map[K, bool]` with `has`.

**Ints wrap around silently** when a result does not fit in 64 bits (about
9.2e18). Nothing faults. If a sum or product can exceed that, split it into
parts yourself, or use a Rust big-integer crate (see "Using Rust").

Lists, maps, structs and enum values are **references**: assigning or passing
one does not copy it, and a change made through one name is visible through
the others. This is true however you got the name: after `let o = orders[i]`,
`o.qty = 0` changes the order in the list (`let` only stops `o` itself being
pointed elsewhere), and a function may assign to the fields of a struct
parameter (`p.pos += 1`) though not to the parameter itself.

Text is bytes. Nothing requires it to be UTF-8: `input()`, `len`, `ord`,
`substr` and the rest work on any bytes, and `is_alpha` and friends are false
for bytes 128 and above.

## Enums

```
enum Shape {
  Circle(radius: int),
  Rect(w: int, h: int),
  Empty,
}

fn area(s: Shape) -> int {
  match s {
    Circle(r) { return 3 * r * r }
    Rect(w, h) { return w * h }
    Empty { return 0 }
  }
}

let s = Shape.Rect(2, 3)      // a value: EnumName.Variant(fields in order)
let e = Shape.Empty
```

- A `match` arm is `Variant(names) { statements }`, with one name per field,
  in order. Write `_` for a field you do not need. A variant with no fields
  has no parentheses.
- A `match` must have an arm for every variant, or end with `else { ... }`.
  A function whose last statement is a `match` in which every arm returns
  needs no `return` after it.
- An enum may refer to itself (`Neg(inner: Expr)`), which makes trees.
- The names bound by an arm cannot be reassigned. Fields are read only through
  `match`. Enum values cannot be compared with `==`.

## Statements

One statement per line (or separate with `;`). A line may continue after a
binary operator, or anywhere inside `( )` or `[ ]`.

```
let x = 5                 // cannot be reassigned; the type is inferred
var total = 0             // can be reassigned
let xs: list[int] = []    // an empty list or map needs its type from the context
let m: map[text, int] = {}
total = total + x
total += x                // also -= *= /= %=
xs[0] = 7                 // faults if the index is out of range
m["k"] = 1                // adds or replaces
p.x = 3
orders[i].qty = 4         // any mix of index and field
if a < b { ... } else if a == b { ... } else { ... }
while cond { ... }
for i in 0..n { ... }     // i = 0, 1, ..., n - 1; the bounds are evaluated once
for x in xs { ... }       // each item of a list, in order
for k in keys(m) { ... }  // a map is walked through its keys
return value
break
continue
```

- An empty `[]` or `{}` takes its type from where it is used: a typed `let`, a
  function argument, a `return`, a struct field, an assignment. A list with
  items gets its type from them: `var r = [1]` is a `list[int]`.
- A name cannot be declared while another binding of that name is visible (no
  shadowing). Once a block ends its names are free again, so two loops in a
  row may both use `i`, and both branches of an `if` may declare the same name.
- Function parameters and loop variables cannot be reassigned.
- In `for i in a..b`, the whole of `a` and `b` are the bounds: `0..n + 1` runs
  to `n`.
- `for i in a..b` runs zero times when `a >= b`.
- `for x in xs` looks at positions 0, 1, 2, ... for as long as they exist, so
  items pushed during the loop are visited too.
- There is no `++` and no `? :`. Write `x += 1`, and for a choice between two
  values `let size = if n > 9 { "big" } else { "small" }` (each branch is one
  expression; `else if` chains are allowed).
- `var side = book.bids` makes `side` another name for the same list:
  `side[0].qty = 1` changes the book.
- Recursion thousands of calls deep is fine.

## Expressions

- Literals: `42`, `true`, `false`, `"text"` with escapes `\n \t \" \\`, and
  characters `'a'`, `'\n'`, `'\''`, `'\\'`, `'\0'`. A character is an `int`:
  the byte value. `ord(line, i) == '#'`.
- Arithmetic on ints: `+ - * / %`. Division truncates toward zero and the
  remainder takes the sign of the left operand (`-7 / 2` is `-3`, `-7 % 2` is
  `-1`). Dividing by zero is a fault.
- Comparison: `== !=` on two ints, two bools or two texts. `< <= > >=` on two
  ints, or two texts (byte order, so `"B" < "a"` and `"a" < "ab"`).
- Logic on bools: `&& || !`, short-circuit.
- `+` on two texts joins them. Convert other values first: `"n = " + str(n)`.
  Each `+` copies both sides; to build a long text from many pieces, push them
  to a `list[text]` and `join` once.
- Precedence, loosest first: `||`, `&&`, comparisons, `+ -`, `* / %`, unary `- !`.
- Operands and arguments are evaluated left to right.
- `xs[i]` (zero-based; fault if out of range), `m[key]` (fault if the key is
  absent), `value.field`, `Name { field: value, ... }` (every field, any
  order), `[a, b, c]`, `{key: value, ...}`.

## Built-in functions

Output and input:

| Call | Result |
|---|---|
| `print(x)` | Prints an int, bool or text, then a line break. |
| `input()` | Every line of standard input as `list[text]`, without line ends. A final line break does not add an empty line (input of just one line break is one empty line); a last line without one is still returned; a `\r` directly before a line break is removed (any other `\r` is kept). Empty input gives an empty list. |
| `fault(t)` | Stops the program with the message `t`. |

Text (positions count bytes, from 0):

| Call | Result |
|---|---|
| `len(t)` | Number of bytes. |
| `str(x)` | Text form of an int or bool. |
| `substr(t, from, to)` | Bytes `from` up to but not including `to`. Fault unless `0 <= from <= to <= len(t)`. |
| `ord(t, i)` | The byte at position `i` as an int. Fault if out of range. |
| `chr(n)` | A one-byte text, `n` from 0 to 255. |
| `find(t, part)` | Position of the first occurrence of `part`, or `-1`. |
| `split(t, sep)` | The pieces of `t` between occurrences of `sep`. `split("a,,b", ",")` is `["a", "", "b"]`; `split("", ",")` is `[""]`. `sep` must not be empty. |
| `fields(t)` | The pieces of `t` separated by runs of spaces and tabs, with no empty pieces. `fields("  a  b ")` is `["a", "b"]`. |
| `fields(t, seps)` | The same, but separated by runs of any of the bytes in `seps`. `fields(line, " ")` splits on spaces only; `fields("a, b;c", ",; ")` is `["a", "b", "c"]`. A text of only separators gives an empty list. |
| `words(t)` | The longest runs of ASCII letters: `words("Don't stop9now")` is `["Don", "t", "stop", "now"]`. |
| `pad_left(t, width, fill)` | `t` with the one-byte text `fill` added on the left until it is `width` bytes long: `pad_left(str(7), 3, "0")` is `"007"`. Longer text is returned unchanged. |
| `join(parts, sep)` | The texts of a `list[text]` with `sep` between them. |
| `trim(t)` | Without leading and trailing spaces, tabs and line ends. |
| `lower(t)`, `upper(t)` | ASCII letters changed, other bytes kept. |
| `is_int(t)` | Whether `parse_int(t)` would succeed (so a sign is allowed). |
| `is_digits(t)` | Whether `t` is one or more of the bytes `0`-`9` and nothing else. |
| `parse_int(t)` | The int written in `t`: an optional `+` or `-`, then one or more digits, nothing else. Leading zeros are fine. Fault if it is not of that form or does not fit in 64 bits. |

Ints: `min(a, b)`, `max(a, b)`, `abs(n)`. For one byte `c` (an int, such as
`ord(t, i)`): `is_digit(c)`, `is_alpha(c)` (ASCII letters), `is_space(c)`
(space, tab, `\r`, `\n`).

Lists:

| Call | Result |
|---|---|
| `len(xs)` | Number of items. |
| `push(xs, v)` | Appends `v`. |
| `pop(xs)` | Removes and returns the last item. Fault if empty. |
| `insert(xs, i, v)` | Inserts `v` before position `i` (`i` may equal `len(xs)`). |
| `remove_at(xs, i)` | Removes and returns the item at `i`; later items move down. |
| `slice(xs, from, to)` | A new list of positions `from` up to but not including `to`. |
| `reverse(xs)` | Reverses in place. |
| `repeat(v, n)` | A new list of `n` copies of `v`. A list or struct `v` is shared by all positions, not copied: build a grid by pushing a fresh `repeat(0, cols)` for each row. |
| `sort(xs)` | Sorts a `list[int]` or `list[text]` in place, ascending (text in byte order). |
| `order(xs)` | For a `list[int]` or `list[text]`: the positions of its items in ascending order, as a `list[int]`. Equal items keep their original order (stable). |
| `sort_by(xs, before)` | Sorts any list in place by your own rule. `before` is the **name** of a function `fn before(a: T, b: T) -> bool` that returns true when `a` must come before `b`. Stable. |
| `heap_push(h, v)`, `heap_pop(h)` | Treat a `list[int]` as a priority queue: `heap_pop` removes and returns the smallest value. To queue pairs, pack them into one int, such as `cost * 100000 + cell`. |

```
fn by_count_then_word(a: Entry, b: Entry) -> bool {
  return a.count > b.count || a.count == b.count && a.word < b.word
}
sort_by(entries, by_count_then_word)
```

`order` does the same without a struct, by sorting positions. For two keys,
sort by the minor key first and then stably by the major one:

```
// words by count, highest first; equal counts alphabetically
let by_word = order(words)                    // positions, alphabetical
let key: list[int] = []
for i in by_word { push(key, -counts[i]) }    // major key, in that order
for j in order(key) {
  let i = by_word[j]
  print(words[i] + " " + str(counts[i]))
}
```

Maps:

| Call | Result |
|---|---|
| `len(m)` | Number of keys. |
| `has(m, k)` | Whether the key is present. |
| `get(m, k, default)` | The value for `k`, or `default` if absent. |
| `m[k]` | The value for `k`. Fault if absent. |
| `m[k] = v` | Adds or replaces. |
| `remove(m, k)` | Removes the key if present. |
| `keys(m)` | A new `list[K]` of the keys, in the order they were first added. |

`m[k] += 1` needs the key to exist (a missing key is a fault when it runs,
not an error at `put`); to count, write `m[k] = get(m, k, 0) + 1`. A map or
list held in a struct field is used the same way: `book.totals[k] = v`.

Costs, roughly: `push`, `pop`, indexing and map operations are constant time;
`insert`, `remove_at` and `slice` move or copy the items after the position;
`+` on text copies both sides; `print` is buffered and cheap, and output
printed before a fault is still written.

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
- `rust fn` has a Tern signature and a Rust body. It is called from Tern like
  any function. The body is the body of a Rust closure: its last expression
  (or `return`) is the result. Tern code cannot be called from Rust.
- `rust fn name(...) -> T = some::rust::path` calls that Rust function with
  the parameters, in order.
- `rust type Name = rust::path::Type` makes a Rust type usable in Tern as an
  opaque value. It has no fields and cannot be built in Tern; it comes from a
  `rust fn` and is passed back to others.

How values cross:

| Tern type | The Rust body receives | The Rust body may return |
|---|---|---|
| `int` | `i64` | any integer type |
| `bool` | `bool` | `bool` |
| `text` | `&str` (a fault if it is not UTF-8) | `String`, `&str`, `Cow<str>`, `char`, `Vec<u8>`, `&[u8]` |
| `list[T]` | `Vec<...>` of the above (`Vec<&str>` for `list[text]`) | `Vec<...>` of the above |
| a `rust type` | `&mut Type` | `Type` |
| nothing | | `()` |

- A `text` parameter whose name ends in `_bytes` arrives as `&[u8]` with no
  UTF-8 check: `rust fn count(re: Regex, line_bytes: text) -> int`.
- Structs, enums and maps cannot cross; pass their parts. To return several
  things, return a list or make several calls.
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
  like any other error, with lines numbered from the `rust fn` line. The
  first `put` that adds a crate downloads and builds it, which takes longer.
- Lists and text are copied across; a `rust type` value is shared.

## Faults

A fault prints `fault: message` to standard error and exits with code 2. Under
`tern run` a second line names the function and shows the source line:

```
fault: list index 3 is out of range (length 3)
  at pick, line 2 of `tern show pick`: return xs[i]
```

## The more explicit stored names

`print`, `len`, `str`, `has`, `get`, `remove`, `keys`, `sort`, `order`, and the
operators on text and maps are short forms. `show --stored` names the exact
operation: `@print_int`, `@print_text`, `@print_bool`, `@list_len`,
`@text_len`, `@map_len`, `@int_to_text`, `@bool_to_text`, `@text_concat`,
`@text_eq`, `@text_cmp`, `@map_get`, `@map_set`, `@map_has`, `@map_get_or`,
`@map_remove`, `@map_keys`, `@sort_ints`, `@sort_texts`, `@order_ints`,
`@order_texts`. You never need to write these.
