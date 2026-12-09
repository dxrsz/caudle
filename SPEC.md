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
| `tern index [SCOPE]` | The scopes as a tree, each definition as its one-line signature. The way to see what a program contains. A database of more than 300 definitions shows its scopes with counts; `tern index SCOPE` lists one, `--depth N` limits nesting, `--all` lists everything. |
| `tern find ...` | Definitions by `--name PATTERN` (`*` matches anything), `--sig TEXT` (text in the signature, such as a type's name), `--text TEXT` (text in the body, with the lines), `--uses NAME` (direct users) or `--reaches NAME` (uses it through any chain of calls). `--in SCOPE` limits the search. Options combine. |
| `tern ls [TEXT]` | One-line signatures of all definitions (or those whose name contains TEXT). |
| `tern show NAME...` | The text of definitions, ready to edit and `put` back. A scope's name (`money` or `money::`) shows everything in it; `--all` shows everything. |
| `tern put [FILE...]` | Add or replace the definitions in the given text (stdin without FILE). |
| `tern rm NAME...` | Remove definitions (`SCOPE::` for a whole scope). Refused while anything else uses them. |
| `tern mv OLD NEW` | Rename a definition and every reference to it. The new name may be in another scope. `tern mv OLD:: NEW::` moves a whole scope. |
| `tern add-param 'NAME: TYPE' FN...` | Give functions a new last parameter and make every caller supply it, through as many levels of callers as it takes. See "Changing many definitions at once". |
| `tern replace OLD NEW` | Replace the text OLD with NEW in every definition that contains it (`--in SCOPE`, `--name PATTERN` to limit; `--dry-run` to look first). One checked write. |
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

### Changing many definitions at once

There are no global variables, so a value needed deep in a program has to be
passed down to it. When a function needs a new argument, do not edit its
callers one by one or rewrite a dump of the program with a script. Say what
you want:

```
tern add-param 'mode: int' percent --from Order.rounding
```

This gives `percent` a new last parameter `mode: int`, then visits every
function that calls it:

- one that is given an `Order` passes that order's `rounding`
  (`percent(x, 5, o.rounding)`) and is finished;
- one that already has a parameter `mode: int` passes it on;
- any other gains `mode: int` itself and passes it, and then **its** callers
  are visited the same way.

So the parameter is threaded up every chain of calls until it reaches a
function that has the value. It is one write: checked whole, applied whole,
or refused with nothing changed and the reasons listed.

- Several functions can be named at once: `tern add-param 'mode: int' percent
  tax::rate --from Order.rounding`.
- `--from TYPE.field` is optional. Without it the parameter goes all the way
  up. `main` cannot take parameters, so if a chain reaches it, give
  `--default EXPR` for what `main` should pass.
- `--dry-run` prints what would change (how many functions gain the
  parameter, how many pass a value, how many calls) and changes nothing.
- The bodies of the functions you named are not otherwise changed: afterwards
  `put` a new body for each that uses the new parameter.
- It is refused if a function that would gain the parameter is passed as a
  value (to `sort_by`, or as a `fn(...)` argument), since its type would
  change, or if the name is already a variable in a function on the way.

For the same small edit in many places, `tern replace OLD NEW` changes the
text in every definition that has it, as `tern show` prints them:

```
tern replace 'total * pct / 100' 'percent(total, pct, mode)' --in rules --dry-run
```

It prints the lines it changes. The result is checked like any `put`, so an
edit that breaks something changes nothing.

### Scopes

A program has no files. A larger one is organised by **scopes**: a
definition's name may be a path, `money::convert::to_cents`, and `money` and
`money::convert` are then scopes. Nothing declares a scope; it exists while
something is in it.

```
struct Order { qty: int, price: int }

scope money::convert          // the definitions below go in this scope

fn to_cents(units: int) -> int {
  return units * 100
}

fn total(o: Order) -> int {    // this is money::convert::total
  return to_cents(o.qty * o.price)
}

scope                          // back to the top level

fn main() {
  print(money::convert::total(Order { qty: 2, price: 3 }))
}
```

- Write a definition's scope either with a `scope NAME` line before it or in
  its own name: `fn money::convert::to_cents(...)`. `tern show` uses the
  second form, so every definition it prints can be put back on its own.
- **A name means the nearest definition of that name**: one in the same
  scope, else in the scope around it, and so on out to the top level. So
  inside `money::convert`, `to_cents` is found in the same scope and `Order`
  at the top level, and neither needs a path.
- To name something elsewhere, write a path. It is looked up the same way:
  from inside `money::rules`, `convert::to_cents` finds
  `money::convert::to_cents`.
- `::name` means the top-level `name` only, for when a nearer definition has
  the same name.
- Scope names start with a lower-case letter. The last part of a path says
  what it is: `geo::Shape` is a type, `geo::area` a function. Variables,
  parameters, fields and variants are never paths. A variant of an enum in a
  scope is `geo::Shape.Rect(2, 3)`.
- A variable hides a definition of the same name, as at the top level.
- A definition with the name of a built-in takes the built-in's place for
  its own scope and the scopes inside it, not elsewhere.
- What a name means is settled when the definition is written. Adding a
  nearer definition of the same name later does not change stored code;
  `tern show` then prints the longer name that still means the same.
- `fn main()` is at the top level.
- Source text is UTF-8. A program has no access to its command line or
  environment except through a `rust fn`.

## Types

| Type | Notes |
|---|---|
| `int` | 64-bit signed; `+ - *` wrap around on overflow. |
| `float` | 64-bit floating point. Literals need a `.` or an exponent: `1.0`, `2.5e-3`. |
| `big` | An integer of any size. Slower than `int`; use it when 64 bits are not enough. |
| `bool` | `true`, `false`. |
| `text` | A sequence of bytes. Cannot be changed in place. |
| `list[T]` | Growable, zero-based. |
| `map[K, V]` | K is `int` or `text`. Remembers the order keys were first added. |
| `(A, B)` | A tuple of two or more values, possibly of different types. |
| `result[T]` | Either a `T` or an error message (see "Results"). |
| `fn(A, B) -> R` | A function (see "Functions as values"). |
| `Name` | A struct, or an enum: one of several variants (see "Enums"). |

There is no null and no user generics. To return several
things, return a tuple or a struct. To report failure, return a `result[T]`.
For a set, use `map[K, bool]` with `has`.

**Ints wrap around silently** when a result does not fit in 64 bits (about
9.2e18). Nothing faults. If a sum or product can exceed that, use `big`.

**Memory is freed for you.** A value is kept for as long as the program can
still reach it and is freed some time after that; there is nothing to call
and nothing to declare. A loop that builds a new list, text or map on every
pass does not use more memory on every pass. (Two exceptions: a `rust type`
value is never freed, and neither is a Tern struct, enum or map that has been
passed to a `rust fn` as an opaque value.)

Lists, maps, structs, tuples and enum values are **references**: assigning or passing
one does not copy it, and a change made through one name is visible through
the others. This is true however you got the name: after `let o = orders[i]`,
`o.qty = 0` changes the order in the list (`let` only stops `o` itself being
pointed elsewhere), and a function may assign to the fields of a struct
parameter (`p.pos += 1`) though not to the parameter itself.

Text is bytes. Nothing requires it to be UTF-8: `input()`, `len`, `ord`,
`substr` and the rest work on any bytes, and `is_alpha` and friends are false
for bytes 128 and above.

## Numbers

```
let half = 7.0 / 2          // 3.5: an int beside a float or big is converted
let n = int(3.99)           // 3: float to int drops the fraction
let total = big(1) * 999999999999 * 999999999999
let small = to_int(total % 1000)
```

- `+ - * / %` and the comparisons work on two floats or two bigs. If one side
  is an `int` it is converted. A float and a big cannot be mixed.
- Passing an int where a function expects a float or big is an error: write
  `float(n)` or `big(n)`.
- `/` on floats is ordinary division. On bigs it truncates toward zero and `%`
  takes the sign of the left operand, as for ints.
- `print` and `str` write a float with the fewest digits that read back the
  same, always with a `.` or an exponent: `100.0`, `0.1`. Values of 1e16 and
  above, and below 1e-5, are written with an exponent: `1e+21`, `1.5e-07`. Dividing a
  float by zero gives `inf` (or `nan` for `0.0 / 0.0`), not a fault.

| Call | Result |
|---|---|
| `float(n)`, `int(x)`, `round(x)` | int to float; float to int dropping the fraction; float to the nearest int (halves away from zero). `int` and `round` fault if the value does not fit. |
| `sqrt(x)`, `floor(x)`, `pow(x, y)`, `abs(x)`, `min(x, y)`, `max(x, y)` | On floats. |
| `parse_float(t)` | The float written in `t`. Fault if it is not a number. |
| `big(n)`, `to_int(b)` | int to big; big to int (fault if it does not fit). |
| `parse_big(t)` | The integer written in `t`: an optional sign, then digits. Fault otherwise. |
| `big_pow(b, n)`, `abs(b)` | `b` to the power of the int `n`; absolute value. |
| `str(x)`, `print(x)` | Work on floats and bigs. |

## Tuples

```
fn min_max(xs: list[int]) -> (int, int) {
  ...
  return (lo, hi)
}

let (lo, hi) = min_max(xs)       // one name per part; `_` skips a part
let pair = ("k", 2.5)
print(pair.0 + str(pair.1))      // positions are .0, .1, ...
let ps: list[(text, int)] = []
push(ps, ("a", 1))
```

`var (a, b) = ...` makes the names reassignable. Tuples cannot be compared
with `==`.

## Results

`result[T]` holds either a value of type `T` or an error message.

```
fn parse_point(t: text) -> result[(int, int)] {
  let parts = fields(t, ",")
  if len(parts) != 2 { return err("expected x,y but got " + t) }
  return ok((parse_int(parts[0]), parse_int(parts[1])))
}

fn distance(a: text, b: text) -> result[float] {
  let (x1, y1) = parse_point(a)?     // on an error, return it from distance
  let (x2, y2) = parse_point(b)?
  let dx = float(x2 - x1)
  let dy = float(y2 - y1)
  return ok(sqrt(dx * dx + dy * dy))
}

match distance("0,0", "3,4") {
  Ok(d) { print(d) }
  Err(message) { print("error: " + message) }
}
```

- `ok(value)` and `err(message)` build a result. An `err` takes its type from
  where it is used (a `return`, a typed `let`, an argument).
- `expr?` gives the value of an `Ok`, and for an `Err` returns that error from
  the enclosing function at once. The function must itself return a
  `result[...]` (of any type). `?` must be the last thing on the right-hand
  side of a `let`, `var`, `let (a, b) =`, an assignment, or a call standing
  alone as a statement. Anywhere else it is refused: not `g(f(x)?)` and not
  `return f(x)?`. Write `let v = f(x)?` and then use `v`.
- `match` on a result has the arms `Ok(value)` and `Err(message)`.
  `is_ok(r)` tests without unpacking. An arm binds each field to one name; if
  the value is a tuple, take it apart inside the arm: `Ok(p) { let (a, b) = p }`.

## Functions as values

The name of a function, used without calling it, is a value. Its type is
written like a signature without names: `fn(int, int) -> int`, or `fn(text)`
for a function that returns nothing.

```
fn double(n: int) -> int { return n * 2 }

fn apply_twice(f: fn(int) -> int, x: int) -> int {
  return f(f(x))
}

print(apply_twice(double, 5))            // 20
let table: map[text, fn(int) -> int] = {"double": double}
let g = table["double"]                  // hold it in a variable to call it
print(g(21))
```

- Only named functions are values. There are no anonymous functions and
  nothing is captured: to give a function state, pass the state as an
  argument (`fn(game: Game, key: int)`).
- A function value is called through a variable or parameter: `f(x)`. To call
  one held in a struct field or a list, put it in a `let` first.
- `rust fn`s are values too, and function values cannot be compared.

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
  expression; `else if` chains are allowed). Choosing between two lists this
  way gives another name for the chosen list, not a copy.
- `var side = book.bids` makes `side` another name for the same list:
  `side[0].qty = 1` changes the book.
- Recursion hundreds of thousands of calls deep is fine in a native program.
  Deeper than the stack allows is a fault ("recursion is too deep"), with
  whatever was printed before it kept. How deep that is differs between the
  interpreter, compiled code and a release build, so do not rely on a program
  reaching a particular depth. Interpreted in a browser the limit is 1,000
  calls.
- `x += e` is stored, and shown by `tern show`, as `x = x + e`. Because that
  reads the left side twice, the left side may not contain a call: write
  `let i = next(c)` and then `xs[i] += 5`.
- `let _ = f()` discards a value. `_` may be used any number of times and
  cannot be read.

## Expressions

- Literals: `42`, `true`, `false`, `"text"` with escapes `\n \r \t \" \\`, and
  characters `'a'`, `'\n'`, `'\r'`, `'\t'`, `'\''`, `'\\'`, `'\0'`. A character is an `int`:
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
| `print(x)` | Prints an int, bool, text, float or big, then a line break. |
| `input()` | Every line of standard input as `list[text]`, without line ends. A final line break does not add an empty line (input of just one line break is one empty line); a last line without one is still returned; a `\r` directly before a line break is removed (any other `\r` is kept). Empty input gives an empty list. It reads everything the first time it is called; a second call gives an empty list. |
| `fault(t)` | Stops the program with the message `t`. |

Text (positions count bytes, from 0):

| Call | Result |
|---|---|
| `len(t)` | Number of bytes. |
| `str(x)` | Text form of an int, bool, float or big. |
| `substr(t, from, to)` | Bytes `from` up to but not including `to`. Fault unless `0 <= from <= to <= len(t)`. |
| `ord(t, i)` | The byte at position `i` as an int. Fault if out of range. |
| `chr(n)` | A one-byte text, `n` from 0 to 255. |
| `find(t, part)` | Position of the first occurrence of `part`, or `-1`. |
| `split(t, sep)` | The pieces of `t` between occurrences of `sep`. `split("a,,b", ",")` is `["a", "", "b"]`; `split("", ",")` is `[""]`. `sep` must not be empty. |
| `fields(t)` | The pieces of `t` separated by runs of spaces, tabs and line ends (`\r`, `\n`), with no empty pieces. `fields("  a  b ")` is `["a", "b"]`. |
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
| `keys(m)` | A new `list[K]` of the keys, in the order they were added. A key that is removed and added again goes to the end. |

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
- In the example, `compile` is declared to return `Regex` but its body
  returns Rust's `Result<Regex, _>`. That is allowed for any `rust fn`: `Ok`
  gives the value and `Err` stops the program with that error.
- `rust fn` has a Tern signature and a Rust body. It is called from Tern like
  any function. The body is the body of a Rust closure: its last expression
  (or `return`) is the result.
- `rust fn name(...) -> T = some::rust::path` calls that Rust function with
  the parameters, in order.
- `rust type Name = rust::path::Type` makes a Rust type usable in Tern as an
  opaque value. It has no fields and cannot be built in Tern; it comes from a
  `rust fn` and is passed back to others.

### Rust calling Tern

A `rust fn` may take a function as a parameter and call it, any number of
times, before it returns. This is how Rust code that owns a loop (a server,
an event loop, a parser) drives a Tern program.

```
// Rust reads the file; Tern decides what to do with each line.
rust fn each_line(path: text, state: Totals, visit: fn(Totals, text)) {
    if let Ok(contents) = std::fs::read_to_string(path) {
        for line in contents.lines() {
            visit(state, line);
        }
    }
}

struct Totals { lines: int, bytes: int }

fn count(t: Totals, line: text) {
  t.lines += 1
  t.bytes += len(line)
}

fn main() {
  let t = Totals { lines: 0, bytes: 0 }
  each_line("notes.txt", t, count)
  print(t.lines)
}
```

- In the Rust body a function parameter is a closure. Its arguments and
  result convert by the table below, in the other direction: a `text`
  argument is passed as `&str` and a `text` result comes back as `&str`.
- A value of any other Tern type (a struct, enum, map, `big`, `result`, a
  list of structs) crosses as `tern::Any`: Rust cannot look inside it, but can
  keep it, copy it, pass it to a callback, and return it. That is how state
  reaches a callback: `state` above is a `tern::Any` in Rust and a `Totals`
  again in `count`.
- While a `rust fn` is running with a `rust type` value, that value is lent
  to it. Using the same value again before it returns (passing it twice, or
  a callback calling a `rust fn` with it) is a fault. Give the callback what
  it needs some other way, or keep the value out of the outer call.
- Callbacks must happen on the thread the program runs on. Calling one from
  another thread is a fault.

How values cross:

| Tern type | The Rust body receives | The Rust body may return |
|---|---|---|
| `int` | `i64` | any integer type |
| `bool` | `bool` | `bool` |
| `text` | `&str` (a fault if it is not UTF-8) | `String`, `&str`, `Cow<str>`, `char`, `Vec<u8>`, `&[u8]`, `Cow<[u8]>` |
| `list[T]` | `Vec<...>` of the above (`Vec<&str>` for `list[text]`) | `Vec<...>` of the above |
| `float` | `f64` | `f64`, `f32` |
| `(A, B)` (up to four parts) | a Rust tuple of the above | a Rust tuple of the above |
| a `rust type` | `&mut Type` | `Type` |
| `fn(A) -> R` | a closure `Fn(A) -> R` | (cannot be returned) |
| any other type | `tern::Any` | `tern::Any` |
| nothing | | `()` |

- Any `text` parameter whose name ends in `_bytes` arrives as `&[u8]` with no
  UTF-8 check: `rust fn count(re: Regex, line_bytes: text) -> int`. Use this,
  with a byte-oriented API such as `regex::bytes::Regex`, for text that came
  from `input()` and may not be UTF-8; a plain `text` parameter would fault.
- Inside a Rust body, refer to a `rust type` by its Rust path
  (`regex::Regex`), not its Tern name. A `rust type` cannot be put inside a
  tuple or list that crosses. A crate needed only for its traits still needs
  its own `crate` line.
- Structs, enums, maps, `big` and `result` cross only as `tern::Any`; to let
  Rust read their contents, pass the parts. To return several things, return
  a tuple. A Rust `Result` returned from a body
  is not a Tern `result`: its `Err` is a fault.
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
  the `rust fn` line as line 1 (unlike Tern errors, which count within the
  submitted text). The
  first `put` that adds a crate downloads and builds it, which takes longer.
- Lists and text are copied across; a `rust type` value is shared.

## Running in a browser

`tern build --wasm DIR NAME...` makes the named functions callable from a Rust
program compiled to WebAssembly (for example a Leptos or Yew front-end). It
writes `DIR/tern_app.o` to link and `DIR/tern_app.rs` to include; each
function appears in Rust under its own name.

- Only data crosses: parameters and results must be `int`, `bool`, `float`,
  `text`, or lists and tuples of those. A `result[T]` return becomes Rust's
  `Result<T, String>`. Inside, the functions may use anything (structs, maps,
  enums, `big`).
- The functions, and everything they call, must be Tern. One that reaches a
  `rust fn` is refused.
- Nothing is kept between calls, so write these as plain functions of their
  arguments. `print` goes to a hook the Rust side sets; `input()` is empty.
- Text comes back to Rust as a `String`; bytes that are not UTF-8 are
  replaced, so keep such text as numbers if the page needs it exactly.
- A fault ends the call. By default it is a Rust panic; a page should give
  `tern_host::set_fault` a function that throws a JavaScript exception
  instead. Either way treat a fault in a page as a bug to fix, not something
  to recover from repeatedly: each one leaves a little stack unreclaimed.
- Link the page with a larger stack than WebAssembly's default 1 MB, for
  example `cargo:rustc-link-arg=-zstack-size=16777216` in its `build.rs`.
- The same command also writes `tern_rt.o` and `tern_hot.rs`: the same
  functions, interpreted by a page that links the `tern` library and loads
  their definitions as text. `tern bundle -o FILE NAME...` keeps that text in
  FILE, rewritten after every `put`, `rm` and `mv`, so an open page can load
  each change. A change to the signature of a function the page calls is
  refused by the page until it is rebuilt; changes to bodies, and to anything
  those functions use, are picked up.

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
`@order_texts`, and for floats and bigs `@float_add`, `@big_mul`,
`@float_lt` and so on. You never need to write these.
