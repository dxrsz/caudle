# Caudle reference

No source files. A program is definitions in a database; change it with `caudle put`. More: `caudle help rust | browser | perf | refactor`, `caudle help reference` (long form, edge cases), `caudle CMD --help`.

## Quick start

```
struct Item { name: text, qty: int }

fn total(items: list[Item]) -> int {
  var t = 0
  for it in items { t += it.qty }
  return t
}

fn main() {
  var items: list[Item] = []
  for line in input() {                  // stdin, line by line
    let p = fields(line)                 // split on blanks
    if len(p) != 2 || !is_int(p[1]) { eprint("bad line: " + line); continue }
    push(items, Item { name: p[0], qty: parse_int(p[1]) })
  }
  print("total", total(items))           // parts joined by a space
}

test total_adds { expect total([Item { name: "a", qty: 2 }]) == 2 }
```

```
caudle --db p.db put prog.cdl     # checks all, stores all or nothing, reruns affected tests
caudle --db p.db run < in.txt     # runs main
caudle --db p.db build -o prog    # native binary
```

## Commands

`--db DIR` first (default `$CAUDLE_DB`, else `./caudle.db`; a directory, created if missing).

| Command | Effect |
|---|---|
| `put [FILE...]` | Add or replace the definitions in the text (stdin if no FILE). `--rm NAME` also removes one in the same write. |
| `show NAME...` | Definition text, ready to edit and `put`. `SCOPE::` or `--all` for many. `--stored` for the explicit form. |
| `index [SCOPE]`, `ls [TEXT]` | Signatures, as a scope tree / flat. |
| `find` | `--name PAT` (`*` wildcard), `--sig TEXT`, `--text TEXT` (bodies), `--uses NAME`, `--reaches NAME`, `--makes STRUCT`, `--in SCOPE`. |
| `deps NAME`, `users NAME` | What NAME relies on / what relies on it. |
| `rm NAME...` | Remove (`SCOPE::` for a scope). Refused while used. |
| `mv OLD NEW` | Rename everywhere. `mv NAME... SCOPE::`, `mv OLD:: NEW::`. |
| `replace OLD NEW [OLD2 NEW2...]` | Text replace across definitions as `show` prints them; one checked write. `--in`, `--name`, `--dry-run`. |
| `add-param 'N: T' FN...`, `rm-param FN N`, `add-field STRUCT 'N: T' --default EXPR`, `rm-field STRUCT N` | Change a signature or struct and every caller or literal in one write. See `caudle help refactor`. |
| `test [NAME...]` | Run tests whose result could have changed (every write does this). `--all`, `--list`, `--uncovered`. |
| `run [-- ARG...]` | Run `main`, no build needed. `--limit SECS` faults after that long. `--built`: build first (tasks then run in parallel). `--lines` profiles (`caudle help perf`). |
| `warm` | Compile everything now. `run` interprets definitions changed since the last compile, then compiles them afterwards (`--no-warm`: never); before timing a run, `warm` or `build`. |
| `build -o FILE` | Native program. A large one is compiled in parts, at once, and unchanged parts are reused. `--whole`: as one unit, several times slower to build, sometimes faster to run: use it to measure. |

Develop with `put`, `test` and `run`; `build` once, when done. `put` checks and runs the affected tests; `run` needs no build and runs every program a build does (tasks, sockets, files), with the same results. Build earlier only to measure speed or to hand over a binary.

`put`:
- Same name replaces; new name adds. Identical text is a no-op, so re-putting a whole file is safe.
- Everything is checked first. Any error: nothing is stored, all errors printed, line numbers are those of the submitted text.
- Changing a signature or a struct's fields rechecks its users; if one fails, the write is refused. Put the fixed users in the same write (a new struct field breaks every `Name { ... }` literal).
- `show` adds the type to each `let`/`var`. Both that and the stored form (`@text_concat(a, b)`) are valid input.
- The scope `std` cannot be changed; define your own function of the same name to replace a library one.

## Definitions

- `fn name(p: T, mut q: U) -> R { ... }`. Parameter types required; no `-> R` means it returns nothing (then `return` takes no value). At most 16 parameters.
- A function returning a value must `return` (or `fault`) on every path. A final `match` whose arms all return is enough.
- `struct Name { f: T, ... }` (at most 64 fields), `enum Name { A, B(x: T) }`, `const name: T = literal`, `context name: T = literal`, `test name { ... }`.
- `derive json Name` (a line among definitions) writes `name_to_json(x: Name) -> json::Value` and `name_from_json(v: json::Value) -> result[Name]` (`HttpReply`: `http_reply_to_json`), for `Name` and every struct or enum it holds. They are rewritten whenever the type changes.
- Derived JSON: a struct is an object; an `option` field may be absent or `null`; an enum variant is `"A"` or `{"B": {"x": 1}}`; a tuple is an array; a map (text or int keys) is an object.
- Functions, variables, constants, scopes start lowercase or `_`; structs, enums, variants start uppercase.
- Definitions refer to each other in any order; recursion is fine. No globals: pass state, or use a context.
- Your definition named like a built-in replaces it (in its scope and below); `@name(...)` calls the built-in. Do not name a function `expect`.
- `//` comments directly above a definition and inside bodies are kept. A comment separated from the definition by a blank line is dropped.
- Keywords (`fn struct enum let var if else while for in match return break continue true false int float`) cannot name variables or definitions; they can name fields.

## Types

| Type | Notes |
|---|---|
| `int` | 64-bit signed. `+ - *` wrap silently on overflow; use `big` if that can happen. |
| `float` | 64-bit. Literals need `.` or exponent: `1.0`, `2.5e-3`. |
| `big` | Integer of any size. Slower. |
| `bool`, `text` | `text` is immutable bytes (need not be UTF-8); positions count bytes. |
| `list[T]` | Growable, zero-based. |
| `map[K, V]` | Hash map that keeps insertion order. K: int, text, bool, or a tuple/struct/enum/option/list of those. Not a bare float (use `float_bits(x)`), big, map, result or function. |
| `(A, B)` | Tuple of 2+ parts. |
| `option[T]`, `result[T]`, `result` | A value or nothing; a value or an error text; success or an error text. |
| `result[T, E]`, `result[ok, E]` | The same with an error that is an `E`: a struct or enum of yours. |
| `fn(A, mut B) -> R` | Function value. |
| `Name`, `Name[A, B]` | Struct or enum, with type arguments if it has parameters. |

No null. A set is `map[K, bool]` with `has`. Memory is freed automatically.

## Values and mutation

**Every value is its own.** Assigning, passing, returning or storing a list, map, struct or tuple gives an independent value (copy on write, so free until changed).

```
var b = a;  push(b, 4)           // a unchanged
var first = songs[0]
first.title = "x"                // songs[0] unchanged
songs[0].title = "x"             // changes the list's item
```

- Mutable: a `var`, a `mut` parameter, and any field/item/entry inside one (`album.songs[i].tags["k"] = 2`).
- Immutable: a `let`; a plain parameter; a `for` or `match` variable (a copy: write `xs[i].f = v` instead); a call's result (put it in a `var`).
- `fn add(mut album: Album, t: text)` changes the caller's value. The call is unmarked: `add(mine, "x")`, `add(albums[2], "x")`. Any type can be `mut`, an int included.
- One variable cannot go to two `mut` parameters of one call; two different fields of it can; two items of one list or map cannot.
- Arguments are all evaluated, in order, before anything is changed.
- Changing a copy does not change the original: write it back (`book.pages = side`) or change it in place (`push(book.pages, p)`).
- `for x in xs` iterates the list as it was when the loop began.
- No shadowing: a name cannot be declared while the same name is visible. Sibling blocks may reuse names.

## Statements

One per line, or separated by `;`. A line continues after a binary operator or inside `( )` `[ ]`.

```
let x = 5                    // immutable; type inferred
var total = 0                // mutable
let xs: list[int] = []       // empty [] or {} needs its type from context
let m: map[text, int] = {}
let (a, b) = pair            // `_` skips a part; `var (a, b)` for mutable
total += x                   // -= *= /= %= |= &= ^= <<= >>=   (no ++)
xs[0] = 7                    // fault if out of range
m["k"] = 1                   // adds or replaces
orders[i].qty = 4
if a < b { } else if a == b { } else { }
while cond { }
for i in 0..n { }            // 0 to n-1; bounds evaluated once; `0..n + 1` runs to n
for x in xs { }
for k in keys(m) { }
for (k, v) in entries(m) { }
return v;  break;  continue
let _ = f()                  // discard
```

- `[]`, `{}`, `none`, `err(..)` take their type from a typed `let`, an argument, a `return`, a field, an assignment, or a sibling value (`[none, some(1)]`).
- Parameters and loop variables cannot be reassigned.
- `x += e` with a call on the left is refused: `let i = next(c); xs[i] += 5`.
- `if` as a value: `let s = if n > 9 { "big" } else { "small" }` (one expression per branch; a branch may instead `return`, `fault`, or in a loop `break` or `continue`). No `? :`.
- Very deep recursion faults ("recursion is too deep"); the depth differs between interpreter and native.

## Expressions

- Literals: `42`, `0xff`, `0b1010`, `1.5`, `true`, `"text"` with `\n \r \t \" \\ \0 \x1f`, characters `'a'` `'\n'` (an int: the byte). 
- Multi-line text: `"""` ends a line, lines follow, a line starting with `"""` closes; the closing line's indentation is stripped; no trailing line break.
- Int `/` truncates toward zero, `%` takes the sign of the left (`-7 / 2 == -3`, `-7 % 2 == -1`). Division by zero faults.
- `== !=` on any two values of one type, by content (not on functions). A float inside another value or compared as a `T` is compared by bits: `[nan] == [nan]`, `[0.0] != [-0.0]`. `< <= > >=` on ints, floats, bigs, texts (byte order), and tuples of int/bool/text part by part.
- `&& || !` short-circuit. `& | ^ << >>` on ints (`>>` keeps the sign; `ushift_right`, `rotate_left`).
- `+` joins two texts or two lists. Other values need `str`: `"n = " + str(n)`. To build a long text, push pieces to a `list[text]` and `join` once.
- Precedence, loosest first: `||`, `&&`, comparisons, `|`, `^`, `&`, `<< >>`, `+ -`, `* / %`, unary `- !`. Evaluation is left to right.
- `xs[i]` (fault if out of range), `m[k]` (fault if absent), `v.field`, `t.0`, `Name { f: v, ... }` (every field), `[a, b]`, `{k: v}`, `(a, b)`.

## Numbers

- An int beside a float or big in `+ - * / %` or a comparison is converted. Float and big do not mix. As an argument, convert explicitly: `float(n)`, `big(n)`.
- Float division by zero gives `inf`/`nan`. Floats print with the fewest digits that read back, always with `.` or an exponent (`100.0`).

| Call | Result |
|---|---|
| `float(n)`, `int(x)`, `round(x)` | int to float; truncate; nearest (halves away from zero). |
| `sqrt floor ceil sin cos tan exp ln log10` (x), `pow(x, y)`, `atan2(y, x)` | Floats. |
| `abs(x)`, `min(a, b)`, `max(a, b)` | Ints, floats (and `abs` on bigs). |
| `clamp(x, lo, hi)`, `gcd(a, b)`, `pow_int(base, n)` | Ints. |
| `parse_int(t)`, `parse_float(t)`, `parse_big(t)` | Fault if `t` is not a number (optional sign, digits; nothing else). |
| `try_int(t)`, `try_float(t)` | The same as a `result`. |
| `is_int(t)`, `is_float(t)`, `is_digits(t)` | Whether the parse would succeed; only `0`-`9`. |
| `big(n)`, `to_int(b)`, `big_pow(b, n)` | `to_int` faults if it does not fit. |
| `float_bits(x)`, `bits_float(n)` | A float's 64 bits as an int, and back. |
| `round_to(x, places)`, `fmt::fixed(x, places)` | Rounded float; text with fixed decimals. |

## Results and options

```
fn parse_point(t: text) -> result[(int, int)] {
  let p = fields(t, ",")
  if len(p) != 2 { return err("expected x,y, got " + t) }
  return ok((try_int(p[0])?, try_int(p[1])?))      // ? returns the error from this function
}

fn withdraw(mut a: Account, cents: int) -> result {  // nothing to give: plain result
  if cents > a.cents { return err("not enough") }
  a.cents -= cents
  return ok()
}

match parse_point(s) {
  ok(p) { print(p.0, p.1) }
  err(msg) { print("error: " + msg) }
}

fn find_user(us: list[User], name: text) -> option[User] {
  for u in us { if u.name == name { return some(u) } }
  return none
}
let age = match u.age { some(a) { a } none { 0 } }
```

- `expr?`: on `ok`/`some` gives the value; on `err`/`none` returns it from the enclosing function, which must return a result (for `err`) or an option (for `none`). Usable anywhere in an expression. In a test it fails the test.
- Errors of a type: `fn find(id: int) -> result[Ticket, StoreError]`, `return err(StoreError.NotFound(id))`, `match r { ok(t) { ... } err(e) { match e { NotFound(id) { ... } ... } } }`.
- `?` returns only the enclosing function's own kind of error. To change kinds: `map_err(read_file(p), |m| StoreError.Io(m))?`; to text: `map_err(r, |e| str(e))?`.
- To turn `none` into an error: `let u = match find(n) { some(u) { u } none { return err("no " + n) } }`.
- `is_ok(r)`, `ok_or(r, default)`; `is_some(o)`, `is_none(o)`, `value_or(o, default)`; `lookup(m, key) -> option[V]`; `find_first(xs, f) -> option[T]`.
- Options compare with `==`: `port == some(80)`, `found == none`.
- An arm binds one name per field; destructure a tuple inside: `ok(p) { let (a, b) = p }`.

## Enums and `match`

```
enum Shape { Circle(radius: int), Rect(w: int, h: int), Empty }

fn area(s: Shape) -> int {
  match s {
    Circle(r) { return 3 * r * r }
    Rect(w, h) { return w * h }
    Empty { return 0 }
  }
}
let s = Shape.Rect(2, 3)
let e = Shape.Empty
```

- An arm is `Variant(one name per field) { ... }`; `_` skips a field; no parentheses for a variant without fields. Cover every variant or end with `else { }`. Several variants may share an arm: `Add(a, _), Sub(a, _) { }`.
- Fields are read only through `match`. Arm names are copies and cannot be assigned.
- `match mut x { Node(kids) { push(kids, k) } ... }` changes fields in place (`x` must be mutable). Inside such an arm, change `x` only through the arm's names; an arm that binds no field may replace `x` whole.
- An enum may hold itself (`Neg(inner: Expr)`). In a scope, a variant is `geo::Shape.Rect(2, 3)`.
- As a value, each arm ends in an expression, optionally after `let` lines and calls; an arm may instead `return`, `fault`, or in a loop `break` or `continue` (`let job = match chan::recv(c) { some(j) { j } none { break } }`):
  `let n = match r { ok(v) { v } err(e) { return err("bad: " + e) } }`
- On ints, text, bools, characters or constants: arms are values, several per arm allowed, `else` for the rest (required when used as a value). The subject must not contain a call.

```
match op {
  "inc" { acc += 1 }
  "skip", "pass" { continue }
  else { return err("unknown op " + op) }
}
```

## Function values, lambdas, generics

```
fn apply_twice(f: fn(int) -> int, x: int) -> int { return f(f(x)) }
apply_twice(double, 5)                          // a function's name is a value
let cheap = filter(items, |it| it.price < limit)
let add = |x: int, y: int| x + y                // types written where nothing implies them
fn adder(n: int) -> fn(int) -> int { return |x| x + n }

fn keep[T](xs: list[T], want: fn(T) -> bool) -> list[T] {
  var out: list[T] = []
  for x in xs { if want(x) { push(out, x) } }
  return out
}
struct Slot[T] { label: text, held: option[T] }
enum Tree[T] { Leaf, Node(left: Tree[T], value: T, right: Tree[T]) }
var s: Slot[int] = Slot { label: "n", held: none }
```

- A lambda is `|params| expression` (the body may be an `if` or `match` value). No `return` inside, no `mut` parameters; `?` returns from the lambda itself.
- A lambda copies the variables it uses when it is made: later changes are not seen and it cannot change them.
- Call a function value where it is: `f(x)`, `rule.test(x)`, `table[k](x)`, `adder(2)(40)`. Function values cannot be compared. Where `fn()` is wanted, a `|| ...` giving an int, bool or float is accepted and the value dropped.
- `mut` is part of the type: `fn(mut Game, int)`.
- Type parameters are inferred from arguments, or from where the result is used (`let a: list[int] = empty()`). A `T` value can only be stored, passed, returned and compared with `==`; pass a function for anything else.
- `where` names functions a type must come with: `fn largest[T](xs: list[T]) -> T where compare: fn(T, T) -> int { ... compare(a, b) ... }`. Several: `where compare: fn(K, K) -> int, to_text: fn(K) -> text`.
- A call leaves them out: `largest(points)`. Each is found by name, first match: the caller's own `where` or variable of that name; the function of that name in the scope of a struct or enum the requirement mentions (`geo::compare` for `geo::Point`; a result type counts: `zero: fn() -> T`); one in the caller's scope or an enclosing one; one in the scope of the function that requires it; built in: `compare` for int, bool, text, float (NaN last) and tuples of int, bool and text (-1, 0, 1), `to_text` for anything (`str`). One whose signature does not fit is passed over.
- Or the call gives them, last: `largest(points, |a, b| a.x - b.x)`. `show` prints calls with them filled in. All or none.
- One `compare` per scope (no overloading): give each key type its own scope. To write one: `order_of(a < b, a > b)` gives -1, 0 or 1. A type parameter must appear in a parameter, not only after `where`.
- Wherever a generic type is written, give its arguments: `Slot[int]`, `list[Tree[text]]`. Literals are written without them.
- A struct cannot hold itself directly; use an `option` or list.

## Constants, contexts, scopes

```
const max_depth: int = 64
const days: list[text] = ["mon", "tue"]         // int, float, text, bool, or a list of those

context zone: text = "UTC"                      // read anywhere, like a variable
context mut steps: int = 0                      // code inside a `with` may change it

fn stamp(t: int) -> text { return str(t) + " " + zone }
with zone = req.zone, steps = 0 { print(stamp(req.time)) }   // for the block and all it calls

scope money::convert                            // definitions below are money::convert::NAME
fn to_cents(units: int) -> int { return units * 100 }
scope                                           // back to top level
```

- A context reads as its default outside any `with`; the default is a literal (`[]`/`{}` allowed for `context mut`). Changing a `context mut` outside a `with` that sets it faults. Prefer parameters; use a context for run-wide settings, counters, seeds.
- A scope exists while something is in it; also written in the name: `fn money::convert::to_cents(...)`.
- A name resolves to the nearest definition: same scope, then each enclosing scope, then top level, then `std`. Elsewhere use a path (`convert::to_cents`, resolved the same way); `::name` is top level only. `main` is top level.

## Tests

```
test money::percent_rounds_down {
  expect percent(150, 3) == 4
  show_total(b)
  expect printed() == "total 6\n"      // what the test printed since it last asked
}
```

- Ordinary statements plus `expect COND` (tests only). Fails at the first false `expect` (both sides are reported) or any fault.
- Every write reruns exactly the tests it could have affected and reports `tests: N unaffected, M rerun: P pass, F FAIL`. A failing test does not refuse the write.
- A test must check, so what it calls must exist (put a stub in the same write).
- Tests cannot read input and are not part of the built program. Keep them small: a test is rerun when anything it calls changes. Slow tests are left `pending`; `caudle test` finishes them.

## Built-ins

**I/O**

| Call | Result |
|---|---|
| `print(a, b, ...)` | The values joined by one space, then a line break. Each any type `str` accepts; texts as they are. |
| `write(t)` | Text to stdout, no line break. |
| `eprint(t)` | A line on stderr. |
| `input()` | All stdin lines as `list[text]`, line ends (and a `\r` before them) removed. `for line in input()` streams. A second call gives `[]`. |
| `has_line()`, `read_line()` | Stdin one line at a time. |
| `read_all()` | All of stdin as one text, unchanged. |
| `args()`, `env(name)` | Arguments after `--` under `caudle run`; an environment variable or `""`. |
| `read_file(p)` → `result[text]`; `write_file(p, t)`, `append_file(p, t)` → `result[int]` | |
| `file_exists(p)`, `list_dir(p)` → `result[list[text]]`, `remove_file(p)` → `result[int]` | |
| `is_dir(p)`; `file_size(p)`, `file_modified(p)` (Unix seconds), `make_dir(p)` (with parents), `remove_dir(p)` (empty only), `rename_file(from, to)`, `truncate_file(p, length)` → `result[int]` | |
| `now()`, `clock()` | Unix seconds (int); monotonic seconds (float). `sleep(0.5)` waits (float seconds). `flush()` writes out what was printed so far (output to a pipe or file is otherwise written when the program ends or the buffer fills). |
| `fault(t)`, `exit(code)` | Stop with `fault: t` on stderr, exit code 2; exit with `code`. Either may stand where a value is wanted. |

A fault under `caudle run` also names the function and line. A built program names the functions it was in (macOS). Output printed before a fault is kept.

**Text** (byte positions from 0)

| Call | Result |
|---|---|
| `len(t)` | Bytes. |
| `str(x)` | Text of an int, bool, float, big; of any list, map, tuple, struct, enum, option or result as a program writes it (`[1, 2]`, `P { x: 1 }`, `some("a")`). Not of a text (it is one already) or a function. |
| `substr(t, from, to)` | Bytes `from` to before `to`. Faults unless `0 <= from <= to <= len(t)`. |
| `ord(t, i)`, `chr(n)` | Byte at `i` as an int; one-byte text. |
| `bytes(t)`, `from_bytes(xs)` | Text to `list[int]` and back. |
| `find(t, part)`, `find(t, part, from)`, `index_of(t, part)` | Position of the first occurrence, or -1. |
| `contains(t, part)`, `starts_with(t, p)`, `ends_with(t, p)`, `starts_with(t, p, at)` | Bools. |
| `split(t, sep)` | Pieces between `sep`: `split("a,,b", ",")` is `["a", "", "b"]`; `split("", ",")` is `[""]`. |
| `split_once(t, sep)` | `(before, after)` the first `sep`; `(t, "")` if none. |
| `fields(t)`, `fields(t, seps)` | Pieces separated by runs of blanks, or of any byte in `seps`; no empty pieces. |
| `words(t)` | Runs of ASCII letters. |
| `lines(t)` | Lines without their ends. |
| `join(parts, sep)` | A `list[text]` joined. |
| `replace(t, from, to)` | Every occurrence. |
| `trim(t)`, `trim_left(t)`, `trim_right(t)` | Without blanks at the ends. |
| `lower(t)`, `upper(t)` | ASCII only. |
| `pad_left(t, width, fill)`, `pad_right(t, width, fill)` | `pad_left(str(7), 3, "0")` is `"007"`. |
| `is_digit(c)`, `is_alpha(c)`, `is_space(c)` | On one byte (an int). |

**Lists**

| Call | Result |
|---|---|
| `len(xs)`, `push(xs, v)`, `pop(xs)` | `pop` removes and returns the last; faults if empty. |
| `pop_front(xs)` | Removes and returns the first, O(1): with `push`, a queue. Faults if empty. |
| `insert(xs, i, v)`, `remove_at(xs, i)` | O(n). `remove_at` returns the item. |
| `slice(xs, from, to)`, `take(xs, n)`, `drop(xs, n)`, `chunks(xs, n)` | New lists. |
| `xs + ys`, `extend(xs, ys)` | New list; append in place. |
| `repeat(v, n)` | `n` copies: `repeat(repeat(0, cols), rows)` is a grid. |
| `range(from, to)`, `range_step(from, to, step)` | Lists of ints. |
| `first(xs)`, `last(xs)` | Fault if empty. |
| `contains(xs, x)`, `index_of(xs, x)` | By `==`; -1 if absent. |
| `reverse(xs)`, `reversed(xs)`, `swap(xs, i, j)`, `clear(xs)`, `truncate(xs, n)`, `reserve(xs, n)` | In place, except `reversed`. |
| `sort(xs)`, `sorted(xs)` | Ascending, for `list[int]`, `list[float]`, `list[text]`; in place / a copy. |
| `sort_by(xs, before)`, `sorted_by(xs, before)` | Stable, any list; `before(a, b)` is true when `a` goes first: `sort_by(rows, \|a, b\| a.n > b.n)`. |
| `sort_by_key(xs, key)` | Stable, in place, by an int per item; much faster than `sort_by`. Also `sort_by_key_float`, `sort_by_key_text`. |
| `order(xs)` | Positions of the items in ascending order (stable). |
| `heap_push(h, v)`, `heap_pop(h)` | A `list[int]` as a min-heap. |
| `heap_push_by(h, v, before)`, `heap_pop_by(h, before)` | A heap of anything. For several keys use tuples: `heap_push_by(h, (cost, id), \|a, b\| a < b)`. |
| `sum(xs)`, `min(xs)`, `max(xs)` | `list[int]` or `list[float]`; `min`/`max` fault if empty. |
| `map(xs, f)`, `filter(xs, f)`, `reduce(xs, start, f)` | |
| `any(xs, f)`, `all(xs, f)`, `count(xs, f)`, `position(xs, f)` | `position`: first index `f` holds for, or -1. |
| `sum_by(xs, f)`, `sum_by_float(xs, f)`, `min_by(xs, f)`, `max_by(xs, f)` | Sum of `f(x)`; the item with least / greatest `f(x)`. |
| `unique(xs)`, `flatten(xss)`, `zip(a, b)`, `enumerate(xs)`, `partition(xs, f)` | `enumerate` gives `(i, x)`; `partition` gives `(yes, no)`. |
| `group_by(xs, key)`, `count_by(xs, key)` | A map from `key(x)` to the items / to how many. |
| `par_map(xs, f)` | `map(xs, f)` on all cores in a `caudle build` program; elsewhere in order, same result and output. In `f`: changing a context set outside it faults, reading stdin faults; prints come out in item order; a fault or `exit` ends the program as if run in order. `par_threads()`: cores used; `CAUDLE_THREADS=N` sets it. |
| `lower_bound(xs, x)` | In a sorted `list[int]`, where `x` would go. |
| `mean(xs)`, `median(xs)`, `percentile(xs, p)` | `list[float]`; `p` 0 to 100. |

**Maps**

| Call | Result |
|---|---|
| `len(m)`, `has(m, k)`, `m[k]`, `m[k] = v` | `m[k]` faults if absent. |
| `get(m, k, default)`, `lookup(m, k)` | Value or default; an option. |
| `add_to(m, k, n)` | Adds `n` to the int under `k` (0 if absent): counting. `m[k] += 1` faults on a missing key. |
| `remove(m, k)` | No-op if absent. Empty a map with `m = {}`. |
| `keys(m)`, `values(m)`, `entries(m)` | In insertion order; `entries` gives `(key, value)` tuples. |

Costs: `push`, `pop`, `pop_front`, indexing and map operations are O(1); `insert`, `remove_at`, `slice` are O(n); text `+` copies both sides; `print` is buffered.

## Library modules

All of the above are plain names. Larger modules are called with their scope. `caudle index std::NAME` lists signatures; `caudle show std::NAME::fn` prints one.

| Module | Contents |
|---|---|
| `json::` | `Value` enum (`Null Bool Int Float Text Array Object`); `parse(t) -> result[Value]`, `to_text(v)`, `pretty(v, indent)`; `get(v, key)`, `item(v, i)`, `at(v, "a.b[2].c")` (results); `as_int as_float as_text as_bool as_list`; `has keys length kind`; build with `object([("id", json::num(7)), ...])` `obj() arr() num(n) decimal(x) string(t) boolean(b) null() array(items)`, `set(mut v, key, value)`, `push(mut v, item)`; `equal(a, b)`. |
| `csv::` | `parse(t) -> result[list[list[text]]]`, `parse_with(t, sep)`, `records(t) -> result[list[map[text, text]]]`, `to_text(rows)`, `line(fields)`. |
| `date::` | `Date`, `DateTime` (no zones). `date(y, m, d) -> result[Date]`, `parse(t)`, `iso(d)`, `format(d, pattern)`, `year month day weekday`, `add_days add_months add_years days_between compare`, `datetime(...)`, `from_unix`, `unix`, `add_seconds`, `iso_datetime`, `parse_datetime`. |
| `fmt::` | `fixed(x, places)`, `percent`, `grouped(n)`, `money(cents, symbol)`, `hex(n, width)`, `bin`, `ordinal`; `ljust rjust center` (t, width), `count(t, part)`, `find_last(t, part)`, `html_escape(t)`, `replace_first`, `repeat_text(t, n)`, `reverse_text`, `capitalize`, `title`, `strip_prefix`, `strip_suffix`, `is_blank`, `truncate`, `wrap(t, width)`, `table(header, rows)`, `fill("Hi {name}", values)`. |
| `random::` | `var r = random::rng(seed)`; `below(r, n)`, `randint(r, lo, hi)`, `random(r)`, `chance(r, p)`, `gauss(r, mu, sigma)`, `shuffle(r, mut xs)`; `choice(r, xs)`, `sample(r, xs, k)` (results). Deterministic per seed. |
| `sorted::` | Ordered map with int keys: `var m: sorted::Map[V] = sorted::new()`; `set(m, k, v)`, `remove`, `get(m, k, default)`, `find(m, k) -> option[V]`, `has`, `size`, `keys`, `values`, `entries`, `range(m, from, to)`, `first`, `last`, `at_or_after(m, k)`, `at_or_before(m, k)` (→ `option[(int, V)]`). Compare with `sorted::same(a, b)`, not `==`. |
| `sorted_text::` | The same with text keys (byte order). |
| `ordered::` | The same with any key: `ordered::Map[K, V]`, functions `where compare: fn(K, K) -> int` (found for the key type, or given last: `ordered::set(m, k, v, by_name)`). Keys are the same when `compare` gives 0. As fast as `sorted::`. |
| `fs::` | Files a piece at a time: `open(p)`, `create(p)`, `append(p)` → `result[File]`; `read(f, n)` → `result[text]` ("" at end), `read_line(f)` → `result[option[text]]`, `write(f, t)`, `seek(f, at)`, `seek_end(f)` → length, `sync(f)` (on disk), `close(f)`; `each_line(p, |l| keep_going)`; `walk(dir)` → all files below; `copy(a, b)`, `remove_tree(dir)`; `join(dir, name)`, `base_name`, `dir_name`, `extension`. |
| `proc::` | `run(args)`, `run_with(args, stdin)`, `run_within(args, stdin, seconds)` (ended at the limit: code 124), `shell(line)` → `result[Output]` (`code`, `out`, `err`); `output(args)` → `result[text]` (error unless exit 0). No shell unless `shell`. |
| `net::` | TCP: `connect(host, port)` → `result[Conn]`; `listen(host, port)` → `result[Listener]` (host `""` all addresses, port 0 any: `port(l)`), `accept(l)`; `read(c, n)` ("" when closed), `read_exact(c, n)`, `read_line(c)` → `result[option[text]]`, `read_all(c)`, `write(c, t)`, `close(c)`, `close_listener(l)`, `set_timeout(c, secs)`, `peer(c)`. A task may close what another is reading or accepting on: that call ends (a read with "", an accept with an error), and later calls give errors. Tasks may share a `Conn`, `File` or `Listener`: each read or write is whole. A `read_exact`, `read_line` or `read_all` that times out loses the bytes it had taken. |
| `task::` | Threads: `let t = task::spawn(|| work(x))` → `task::Task[T]`, `join(t)` → `T` (once), `join_all(ts)`, `is_done(t)`; `task::start(|| serve(c))` for one nobody joins; `task::run(|| drain(q))` → `Task[bool]` for one that gives nothing and is joined. A task has its own copy of everything it changes and sees contexts as at its start; share through channels. A fault in any task ends the program; `main` returning ends it too. Under `caudle run` and in a `test`, tasks take turns: one runs until it waits (channel, join, I/O, `sleep`), so results match a built program's except where they depend on which task is first. A built program (and `run --built`) runs them at once on several cores. Tasks that all wait on each other fault under `run`. |
| `chan::` | `let c: chan::Chan[T] = chan::new()` (or `bounded(n)`: senders wait when full); `send(c, v)` → `bool` (false if closed), `recv(c)` → `option[T]` (waits; `none` once closed and empty), `recv_within(c, secs)`, `close(c)`, `is_closed(c)`, `waiting(c)`, `drain(c)` → `list[T]`. `select(cs)` → `option[(int, T)]`: waits on a list of channels, gives the position and value (`some(p) { let (i, v) = p ... }`), `none` once all are closed and empty; `select_within(cs, secs)`. Many senders and receivers. |
| `regex::` | `compile(p)` / `compile_with(p, "ims")` → `result[Regex]`; `is_match`, `full_match`, `find(re, t)` → `option[Match]` (`start`, `end`, `text`, `groups`; `group(m, i)`), `find_all`, `find_all_text`, `count`, `replace(re, t, "$2-$1")`, `replace_first`, `replace_with(re, t, f)`, `split`, `escape(t)`; one-shot `matches(p, t)`, `search`, `substitute`, `split_by` → results. Perl syntax without backreferences or lookaround; bytes, not Unicode; linear time. |
| `tz::` | `load("Europe/Berlin")`, `local()` → `result[Zone]`; `utc()`, `fixed(secs, abbr)`; `offset_at(z, unix)`, `abbreviation_at`, `is_dst_at`; `to_local(z, dt)`, `from_local(z, wall)` → result (skipped time: error; repeated: earlier; `from_local_with(z, wall, later)`, `from_local_shift`); `format(z, dt, pattern)` (+ `%z %:z %Z`), `iso(z, dt)`. Reads the system zone database. |
| `http::` | Client: `get(url)`, `post(url, body, content_type)`, `request(method, url, headers, body)` → `result[Response]` (`status`, `headers`, `body`); `request_with(…, Options)` (timeout, redirects); `https://` goes through the system `curl`. Server: `serve(l, handler)` (a task per connection; handler `fn(Request) -> Response`; `Request`: `method`, `path`, `query`, `headers` (lower-case names), `body`, `params`), `serve_n(l, handler, n)`, `listen_and_serve(port, handler)`; `text_response(200, t)`, `json_response`, `html_response`, `redirect`, `not_found`; `router([Route { method: "GET", pattern: "/users/:id", handler: show }])`; `url_encode`, `url_decode`, `parse_query`, `form_decode`, `parse_url`, `header(headers, name)`. HTTP/1.1; bodies whole, not streamed. |
| `kv::` | A store in one file: `open(path)` → `result[Store]`; `put(mut s, k, v)`, `delete(mut s, k)`, `batch(mut s, [kv::Op::Put(k, v), kv::Op::Delete(k)])` (all or nothing) → results; `get(s, k)` → `option[text]`, `has`, `keys`, `keys_with_prefix`, `range(s, from, to)`, `entries`, `count`; `compact`, `close`; `put_int`/`get_int`, `put_json`/`get_json`. Keys and values any bytes, all held in memory; each change is appended before the call returns; one writer. |
| `bin::` | Binary data in a text: `u8 u16le u16be u32le u32be u64le u64be` and `i…`, `f32le f64le …` `(t, at)`; `pack_u16le(n)` … → text; `hex`, `from_hex`, `base64`, `from_base64`, `base64url`, `from_base64url` (decoders → result); `xor`, `concat`, `fill(byte, n)`, `equal_ct`; `uvarint`, `read_uvarint(t, at)` → `result[(value, next)]`. |
| `hash::` | `sha256(t)` → 32 raw bytes, `sha256_hex`; `sha1`, `md5` (+ `_hex`); `hmac_sha256(key, msg)` (+ `_hex`), `hmac_sha1`; `crc32(t)`, `adler32`, `fnv1a64` → int; streaming `sha256_new()`, `sha256_update(mut s, t)`, `sha256_finish(s)`. |

## Traps

- `print(xs)` works for any value; `"a" + n` does not: use `str(n)` or `print("a", n)`.
- `str(text)` is an error; a text is used as it is.
- `m[k] += 1` faults on a missing key: `add_to(m, k, 1)`.
- `let xs = []` has no type: `let xs: list[int] = []`.
- A changed copy is not written back; change values by their full path.
- No shadowing, no `++`, no `? :`, no `elif` (`else if`), no methods (`len(xs)`, not `xs.len()`), no string interpolation, no `null`.
- Int overflow wraps silently.
