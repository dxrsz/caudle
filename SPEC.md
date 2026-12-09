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
| `tern run` | Run `fn main()`. Standard input and output are the program's. |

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
  its place in calls. Write `@name(...)` to call the built-in regardless.
- Comments inside a function body are accepted but not stored.

## Types

| Type | Notes |
|---|---|
| `int` | 64-bit signed; `+ - *` wrap around on overflow. |
| `bool` | `true`, `false`. |
| `text` | A sequence of bytes. Cannot be changed in place. |
| `list[T]` | Growable, zero-based. |
| `map[K, V]` | K is `int` or `text`. Remembers the order keys were first added. |
| `Name` | A struct. |

There is no null, no floating point, no tuples, no enums or sum types, no
function values and no user generics. To return several things, return a
struct. To report failure, return a struct with an `ok: bool` field, or a
sentinel such as `-1`.

Lists, maps and structs are **references**: assigning or passing one does not
copy it, and a change made through one name is visible through the others.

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
  function argument, a `return`, a struct field, an assignment.
- A name cannot be declared while another binding of that name is visible (no
  shadowing). Once a block ends its names are free again, so two loops in a
  row may both use `i`, and both branches of an `if` may declare the same name.
- Function parameters and loop variables cannot be reassigned.
- In `for i in a..b`, the whole of `a` and `b` are the bounds: `0..n + 1` runs
  to `n`.
- `for i in a..b` runs zero times when `a >= b`.
- `for x in xs` looks at positions 0, 1, 2, ... for as long as they exist, so
  items pushed during the loop are visited too.
- There is no `++`, no `? :` and no `if` used as a value: write `x += 1`, and
  assign in both branches of an `if` statement.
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
| `input()` | Every line of standard input as `list[text]`, without line ends. A final line break does not add an empty line; a last line without one is still returned; a `\r` directly before a line break is removed (any other `\r` is kept). Empty input gives an empty list. |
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
| `fields(t, seps)` | The same, but separated by runs of any of the bytes in `seps`. `fields(line, " ")` splits on spaces only; `fields("a, b;c", ",; ")` is `["a", "b", "c"]`. |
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

There is no sort with a custom comparison. Sort records by building a key
list and using `order`. For two keys, sort by the minor key first and then
stably by the major one:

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

`m[k] += 1` needs the key to exist; to count, write `m[k] = get(m, k, 0) + 1`.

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

- Structs and maps cannot cross; pass their parts.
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
