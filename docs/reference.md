# Caudle: the long reference

SPEC.md is the short reference; this is the long form, with the edge cases. There are no source files. A
program is a set of definitions held in a database, and you change it by
submitting definitions to `caudle put`.

## Working with the database

Every command takes `--db DIR` first: `caudle --db work.db ls`. The database is a
**directory** (created if missing; delete it with `rm -r`). Without `--db` the
directory is `$CAUDLE_DB`, or `./caudle.db`.

| Command | Effect |
|---|---|
| `caudle index [SCOPE]` | The scopes as a tree, each definition as its one-line signature. The way to see what a program contains. A database of more than 300 definitions shows its scopes with counts; `caudle index SCOPE` lists one, `--depth N` limits nesting, `--all` lists everything. |
| `caudle find ...` | Definitions by `--name PATTERN` (`*` matches anything), `--sig TEXT` (text in the signature, such as a type's name), `--text TEXT` (text in the body, with the lines), `--uses NAME` (direct users) or `--reaches NAME` (uses it through any chain of calls). `--makes STRUCT` lists where a struct is constructed. `--in SCOPE` limits the search. Options combine. `--text` searches bodies, not the comment above a definition or its first line. |
| `caudle ls [TEXT]` | One-line signatures of all definitions (or those whose name contains TEXT). |
| `caudle show NAME...` | The text of definitions, ready to edit and `put` back. A scope's name (`money` or `money::`) shows everything in it; `--all` shows everything. |
| `caudle put [FILE...]` | Add or replace the definitions in the given text (stdin without FILE). `--rm NAME` (repeatable) also removes a definition, in the same checked write: for a helper the new code no longer calls, which `rm` alone refuses while the stored callers still use it and `put` alone refuses when the helper no longer checks. The input must hold at least one definition; nothing in `std` can be removed. |
| `caudle rm NAME...` | Remove definitions (`SCOPE::` for a whole scope). Refused while anything else uses them. |
| `caudle mv OLD NEW` | Rename a definition and every reference to it. The new name may be in another scope. `caudle mv NAME... SCOPE::` moves several into a scope, keeping their names; `caudle mv OLD:: NEW::` moves a whole scope. |
| `caudle add-param 'NAME: TYPE' FN...` | Give functions a new last parameter and make every caller supply it, through as many levels of callers as it takes. See "Changing many definitions at once". |
| `caudle add-field STRUCT 'NAME: TYPE' --default EXPR` | Give a struct a new last field and set it to the default everywhere one is made (`Struct { ... }`), as one checked write. `--dry-run` to look first. |
| `caudle rm-field STRUCT NAME` | Take a field away from a struct and its value away from everywhere one is made, as one checked write. Refused while anything still reads the field (the refusal names where), or where a value being dropped holds a call. `--dry-run` to look first. |
| `caudle rm-param FN NAME` | Take a parameter away from a function and its argument away from every call. Refused while the function still uses it. `--dry-run` to look first. |
| `caudle replace OLD NEW` | Replace the text OLD with NEW in every definition that contains it (`--in SCOPE`, `--name PATTERN` to limit; `--dry-run` to look first). One checked write. Several pairs, `replace OLD1 NEW1 OLD2 NEW2 ...`, are still one write, checked and tested once: edits that only check together go in together. The pairs are applied to each definition in the order given, so a later pair sees what an earlier one wrote; a pair that matches nothing anywhere fails the command. |
| `caudle test [NAME...]` | Run the tests whose results could have changed. Every write does this by itself; see "Tests". `--all` reruns every test; `--list` says where each stands; `--uncovered [SCOPE]` lists the functions no passing test called when it last ran. |
| `caudle deps NAME` / `caudle users NAME` | What NAME relies on / what relies on NAME. |
| `caudle run [-- ARG...]` | Run `fn main()`. Standard input and output are the program's; what follows `--` is its `args()`. Code runs compiled where it can; anything just edited is interpreted for that run. `caudle run --limit 10` ends a program that has not finished in ten seconds, as a fault (`fault: the time limit of 10 s has passed`, exit status 2); a built program takes the same from `CAUDLE_TIME_LIMIT=10 ./prog`. |

`caudle COMMAND --help` prints that command's options. Other commands exist (`view`, `check`, `status`, `warm`, `build -o FILE`,
`reindex`; see `caudle help`) but are not needed to write programs.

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
  (The file must be current: one written before a `replace` or `add-field`
  puts back what those changed. `put` says so in a note when it has set a
  definition back to what it was before such an edit.)

`show` prints what you would write, with one difference: every `let` and `var`
of one name carries its type (`let (a, b) = ...` does not). The database itself keeps a more explicit form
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
  Such a function's `return` takes no value, not even a call to another
  that returns nothing: write the call, then `return` on the next line.
- A function takes at most 16 parameters.
- A function that returns a value must end in `return` on every path (or in a
  call to `fault`).
- Definitions may refer to each other in any order and may be recursive.
- There are no global variables. Pass state as arguments. A function cannot
  change what it is given unless the parameter says so: `mut game: Game`
  (see "Values, and changing them"). For a setting that many functions need but few should have to pass along,
  use a context (see "Contexts").
- A definition may have the same name as a built-in function and then takes
  its place in calls. Write `@name(...)` to call the built-in regardless. This
  includes the stored names listed at the end, such as `sort_ints`; `caudle ls`
  marks every definition that does this. Two exceptions: `none` as a value
  is always the option that holds nothing (a function called `none` can
  still be called, `none()`), and a line that starts with `expect` is the
  statement, so a function should not be called `expect`.
- The scope `std` belongs to the library: `put`, `mv`, `rm` and the other
  commands refuse to change it. To replace a library function, define one
  of the same name in your own scope.
- Comments are kept: the block directly above a definition, and comments
  inside a body. A comment that a blank line sets apart from the definition
  below it (a heading for a group of definitions, say) belongs to none and
  is not kept; `put` says so. The same goes for a comment above a `scope` line or after the last definition. A comment at the end of a line of code is moved to the line above
  it. A comment in the middle of a statement (among a call's arguments or
  a list's items written over several lines, after an operator, before
  `else`, between a `match`'s arms) is moved above the statement, and one
  among a struct's fields, an enum's variants or a function's parameters
  joins the comment above the definition.
- A write notes any variable that is set but never used, and any that is
  only ever changed (`push(xs, 1)`, `n += 2`) with nothing reading it.

### Tests

A test is a definition, kept in the database beside the code it checks
(so a test and a function in one scope cannot have the same name):

```
test money::percent_rounds_down {
  expect percent(150, 3) == 4
  let o = Basket { count: 3, unit: 2 }
  expect total(o) == 6
}
```

- The body is ordinary statements plus `expect CONDITION`. A test fails at
  the first `expect` that is false, or if anything in it faults. A failed
  comparison reports both sides, whatever they are (a list, a struct, an
  enum), written as they would be in a program.
- **You do not run tests; writing does.** Every `put` (and `rm`, `mv`,
  `add-param`, `replace`) ends with a line such as

  ```
  tests: 212 unaffected, 9 rerun in 14 ms: 8 pass, 1 FAIL
    FAIL money::percent_rounds_down: expect failed: percent(150, 3) == 4
        left:  5
        right: 4
  ```

  Only tests the write could have affected are rerun: those that, last time
  they passed, called a definition that has now changed, or used a type or
  context that has. Everything else is known to be unaffected and is not
  run. So after any write you know where every test stands.
- A write is not refused because a test fails; it tells you. Fix it with
  another write. A test is still checked like any definition, so what it
  calls must exist: to write a test first, put a stub of the function in
  the same write and watch the test fail.
- Tests that do not finish within a few seconds of a write are `pending`;
  `caudle test` finishes them, giving each up to 20 seconds before it is
  stopped and counted as failing. A test left pending is not tried again by
  later writes until it, or something it depends on, changes. `caudle test` exits with an error while any test
  fails.
- Write small tests of single functions. A test that drives the whole
  program is rerun by almost every change; a test of one function is rerun
  only when that function, or something it calls, changes.
- To check what a function prints, call it and compare `printed()`: the
  text the test has printed since it began, or since it last asked, line
  breaks included (`show(b)` then `expect printed() == "total 6\n"`).
  `printed()` is only for tests.
- A test should depend only on what it is given: it cannot read input, and
  one that calls a `rust fn` which looks at the outside world may be skipped
  when it should not be (`caudle test --all` reruns everything).
- Nothing can call a test, and tests are not part of the program that
  `caudle run` runs or `caudle build` builds. `caudle find --reaches NAME` lists
  the tests that cover a definition.
- `expect` is only for tests. In a function, use `if` and `fault`.
- In a test, `?` on a result that is an error fails the test with that
  error: `expect parse("B12")?.row == 12`. `?` on an option that is
  `none` fails it likewise.
- A test is named like any definition: under a `scope cell` line,
  `test parses { ... }` is `cell::parses`.

### Contexts

A **context** is a value that code can read without being passed it. Declare
it at the top level or in a scope, with its type and a default:

```
context zone: text = "UTC"

fn stamp(t: int) -> text {
  return str(t) + " " + zone          // reads the context like a variable
}

fn handle(req: Request) {
  with zone = req.zone {              // for everything this block does and calls
    print(stamp(req.time))
  }
}
```

- `with NAME = VALUE { ... }` gives the context that value while the block
  runs, including in every function called from it, however deep. When the
  block is left (by reaching its end, `return`, `break`, `continue` or `?`)
  the context has the value it had before. `with` blocks nest.
- `with a = 1, b = 2 { ... }` sets several at once (stored, and shown, as
  one `with` inside another).
- Outside every `with`, a context reads as its default. The default must be a
  literal: a number, `true`, `false` or a text.
- A plain context is only read; `with` is the only way to give it a value.
- **A context that code changes** is declared `context mut`. Inside a `with`
  that sets it, any function may assign to it or change it where it is, and
  everything else inside that `with` sees the change. When the `with` block
  is left, the context is what it was before. Its default may also be `[]`
  or `{}`.

  ```
  context mut steps: int = 0
  context mut warnings: list[text] = []

  fn visit(n: Node) {
    steps += 1                              // any depth below the `with`
    if n.width > 80 { push(warnings, "wide: " + n.name) }
    for kid in n.kids { visit(kid) }
  }

  with steps = 0, warnings = [] {
    visit(root)
    print(str(steps) + " visited, " + str(len(warnings)) + " warnings")
  }
  ```

  Use it for what a whole run keeps and deep code updates: a count, a
  limit being used up, a random seed, collected warnings. Changing one
  outside any `with` that sets it is a fault. A context given to a `mut`
  parameter (`add(warnings, w)`) is lent to that call: until it returns, the
  parameter is the only way to it, and using the context by name inside the
  call is a fault. It is the one way a function
  changes something that is not in its signature, so keep such contexts few;
  the data a program is about belongs in `mut` parameters.
- A variable or parameter of the same name hides it, as with any definition.
- Use one for a setting that belongs to a whole request, order or run and is
  needed far down: a time zone, a locale, a verbosity. When a deeply
  called helper needs a new input, a context changes two or three
  definitions: the helper reads it, and whoever has the value sets it.
  Passing a parameter instead changes every function in between (`caudle
  add-param` does that for you). A parameter is visible in each signature; a
  context is not, though `caudle find --reaches NAME` lists everything that
  depends on it. Prefer a parameter when few functions are in between.

### Changing many definitions at once

A value needed deep in a program is either a context (above) or is passed
down to it. When a function needs a new argument, do not edit its
callers one by one or rewrite a dump of the program with a script. Say what
you want:

```
caudle add-param 'zone: text' format_time --from Request.zone
```

This gives `format_time` a new last parameter `zone: text`, then visits every
function that calls it:

- one that is given a `Request` passes that request's `zone`
  (`format_time(t, req.zone)`) and is finished;
- one that already has a parameter `zone: text` passes it on;
- any other gains `zone: text` itself and passes it, and then **its** callers
  are visited the same way.

So the parameter is threaded up every chain of calls until it reaches a
function that has the value. It is one write: checked whole, applied whole,
or refused with nothing changed and the reasons listed.

- Several functions can be named at once: `caudle add-param 'zone: text' format_time
  log::stamp --from Request.zone`.
- `--from TYPE.field` is optional. Without it the parameter goes all the way
  up. `main` cannot take parameters, so if a chain reaches it, give
  `--default EXPR` for what `main` should pass.
- `--dry-run` prints what would change (how many functions gain the
  parameter, how many pass a value, how many calls) and changes nothing.
- The bodies of the functions you named are not otherwise changed: afterwards
  `put` a new body for each that uses the new parameter.
- It is refused if a function that would gain the parameter uses a context
  or function of the parameter's name (the parameter would hide it), or if a
  function that would gain the parameter is passed as a
  value (to `sort_by`, or as a `fn(...)` argument), since its type would
  change, or if the name is already a variable in a function on the way.

A struct that gains a field needs every `Struct { ... }` that makes one to
set it. `caudle add-field Basket 'note: text' --default '""'` adds the field and
does that in one write; then change the places that should set something
else.

For the same small edit in many places, `caudle replace OLD NEW` changes the
text in every definition that has it, as `caudle show` prints them:

```
caudle replace 'to_text(t, "UTC")' 'to_text(t, zone)' --in report --dry-run
```

It prints the lines it changes. The result is checked like any `put`, so an
edit that breaks something changes nothing. OLD is matched against what
`show` prints, which is not always what was typed (`var t = 0` is shown as
`var t: int = 0`, a long list one item to a line). When OLD is found
nowhere the command fails (exit status 1) and prints the line most like
it, as shown, to copy from.

### Scopes

A program has no files. A larger one is organised by **scopes**: a
definition's name may be a path, `money::convert::to_cents`, and `money` and
`money::convert` are then scopes. Nothing declares a scope; it exists while
something is in it.

```
struct Basket { count: int, unit: int }

scope money::convert          // the definitions below go in this scope

fn to_cents(units: int) -> int {
  return units * 100
}

fn total(b: Basket) -> int {    // this is money::convert::total
  return to_cents(b.count * b.unit)
}

scope                          // back to the top level

fn main() {
  print(money::convert::total(Basket { count: 2, unit: 3 }))
}
```

- Write a definition's scope either with a `scope NAME` line before it or in
  its own name: `fn money::convert::to_cents(...)`. `caudle show` uses the
  second form, so every definition it prints can be put back on its own.
- **A name means the nearest definition of that name**: one in the same
  scope, else in the scope around it, and so on out to the top level. So
  inside `money::convert`, `to_cents` is found in the same scope and `Basket`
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
  `caudle show` then prints the longer name that still means the same.
- `fn main()` is at the top level.
- Source text is UTF-8. A program reads its command line with `args()` and
  its environment with `env(name)` (see "The standard library").

## Types

| Type | Notes |
|---|---|
| `int` | 64-bit signed; `+ - *` wrap around on overflow. |
| `float` | 64-bit floating point. Literals need a `.` or an exponent: `1.0`, `2.5e-3`. |
| `big` | An integer of any size. Slower than `int`; use it when 64 bits are not enough. |
| `bool` | `true`, `false`. |
| `text` | A sequence of bytes. Cannot be changed in place. |
| `list[T]` | Growable, zero-based. |
| `map[K, V]` | K is `int`, `text` or `bool`, or a tuple, struct, enum, option or list made of such things (floats inside are allowed and compared bit for bit): `map[(int, int), Cell]`, `map[Color, int]`, `grid[(x, y)] = c`. Two keys are the same key when `==` says so. Not a key: a float on its own (use `float_bits(x)`), a big, a map, a result, a function. A function or struct may be written for any key type, `fn tally[K](xs: list[K]) -> map[K, int]`, `struct Bag[K] { m: map[K, int] }`; the rule above is then not checked for the type it is used with while the map stays inside such functions (a float is then a key by its bits, a big by its value, a map by what it holds), so keep to it. Floats inside a key are compared bit for bit: `0.0` and `-0.0` are different keys, and so can two nans be. `keys(m)` gives the keys as values. Remembers the order keys were first added. |
| `(A, B)` | A tuple of two or more values, possibly of different types. |
| `result[T]` | Either a `T` or an error message (see "Results"). |
| `option[T]` | Either a `T` or nothing (see "Options"). |
| `fn(A, B) -> R` | A function (see "Functions as values"). |
| `Name` | A struct (at most 64 fields), or an enum: one of several variants (see "Enums"). |
| `Name[A, B]` | A struct or an enum with type parameters, for these types (see "Structs for any type"). |

There is no null. To return several
things, return a tuple or a struct. To report failure, return a `result[T]`.
For a set, use `map[K, bool]` with `has`.

**Ints wrap around silently** when a result does not fit in 64 bits (about
9.2e18). Nothing faults. If a sum or product can exceed that, use `big`. (The
one int with no positive twin, -9223372036854775808, wraps to itself under
`abs`, negation and `/ -1`, and its `% -1` is 0.)

**Memory is freed for you**, as soon as nothing uses a value any more; there
is nothing to call and nothing to declare. (Two exceptions: a `rust type`
value is never freed, and neither is a Caudle struct, enum or map that has been
passed to a `rust fn` as an opaque value.)

## Values, and changing them

**Every value is its own.** Giving a list, map, struct or tuple another name,
passing it to a function, returning it, or storing it in something else gives
a separate value. A change to one is never seen through another.

```
var a = [1, 2, 3]
var b = a
push(b, 4)               // a is still [1, 2, 3]

var first = songs[0]
first.title = "Intro"    // songs[0] is unchanged: `first` is a copy
songs[0].title = "Intro" // this changes the list's own item
```

This costs nothing until one of them is changed: the two names share the
same memory, and only a change to a value that is still shared copies it
(one level: the list, not what its items hold).

**What can be changed.** A change (`x.f = v`, `xs[i] = v`, `m[k] = v`, `push`,
`pop`, `insert`, `remove_at`, `remove`, `reverse`, `sort`, `sort_by`, `sort_by_key`,
`truncate`, `reserve`, `clear`, `swap`, `extend`, `heap_push`, `heap_pop`) is made to a `var`, to a `mut` parameter, or to a
field, item or map entry of one, as deep as you like:
`album.songs[i].tags["mood"] = 2`. Everything else never changes, and the
checker says so with the fix:

| This never changes | Because | To change it |
|---|---|---|
| a `let` | it is a name for one value | declare it with `var` |
| a parameter | the function was given a value, not the caller's variable | declare it `mut name: type` |
| a `for` or `match` variable | it is a copy of the item or field | change the item itself: `xs[i].f = v` |
| what a call returned | it has no name; the change would be lost | put it in a `var` |

**`mut` parameters.** A function that changes its caller's value says so in
its signature, and the caller passes something that can be changed:

```
fn add_song(mut album: Album, title: text) {
  push(album.songs, Song { title: title, tags: {} })
  album.count += 1
}

var mine = new_album("Mine")
add_song(mine, "Intro")              // `mine` has the song
add_song(albums[2], "Outro")         // so does the album in the list
rename(mine.songs[0], "Prelude")     // fn rename(mut s: Song, title: text)
```

- A `mut` parameter can be of any type, an `int` included, and can be given a
  whole new value: `fn next_id(mut counter: int) -> int { counter += 1; return counter }`.
- Nothing marks the call. Read the signature (`caudle ls NAME` or `caudle show
  NAME`): a parameter without `mut` is never changed by the call.
- One variable cannot be given to two `mut` parameters of the same call.
  Two different fields of it can: `apply(s.db, s.log, cmd)`, and so can
  fields of fields (`s.a.x` with `s.a.y`) and parts of a tuple. (Two items of
  one list or map cannot: nothing says they are not the same item.)
- Every argument is evaluated, in order, before anything is changed. So
  `append_all(xs, xs)` (with `mut` on the first) appends the list as it was.
- To change a copy inside a function, make one: `var mine = given`.

**Write a copy back if the original should have it.** The slip to watch for
is changing a copy and expecting the original to follow:

```
var side = book.pages        // a copy
push(side, page)             // book.pages does not have the page
book.pages = side            // now it does

push(book.pages, page)       // better: change it where it is
```

When a separate copy is what you want, `var mine = copy(given)` says so, to
the reader and to the checker (it is the same as `var mine = given`).

The checker notes a copy that is changed and then never used. It cannot see
every case, so prefer changing things by their full path.

**A `for` loop runs over the list as it was** when the loop began. Changing
the list inside the loop does not change what the loop visits.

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
| `sqrt(x)`, `floor(x)`, `pow(x, y)`, `abs(x)`, `min(x, y)`, `max(x, y)` | On floats. `min` and `max` give `nan` if either is `nan`. Arithmetic is done as written: no multiply and add are fused, so results are the same on every machine and way of running. |
| `float_bits(x)`, `bits_float(n)` | A float's 64 bits as an int, and back: for hashing a float, writing it in a binary format, or keeping floats where ints go. |
| `parse_float(t)` | The float written in `t`. Fault if it is not a number. |
| `big(n)`, `to_int(b)` | int to big; big to int (fault if it does not fit). |
| `parse_big(t)` | The integer written in `t`: an optional sign, then digits. Fault otherwise. |
| `big_pow(b, n)`, `abs(b)` | `b` to the power of the int `n`; absolute value. |
| `str(x)`, `print(x)` | Work on floats and bigs. For a set number of decimal places, `fmt::fixed(x, places)`. |

## Tuples

```
fn min_max(xs: list[int]) -> (int, int) {
  ...
  return (lo, hi)
}

let (lo, hi) = min_max(xs)       // one name per part; `_` skips a part
// (only `let` and `var` take a tuple apart: to change variables you have, `lo = lo2` each)
let pair = ("k", 2.5)
print(pair.0 + str(pair.1))      // positions are .0, .1, ...
let ps: list[(text, int)] = []
push(ps, ("a", 1))
```

`var (a, b) = ...` makes the names reassignable.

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
  ok(d) { print(d) }
  err(message) { print("error: " + message) }
}
```

A function that can fail but has nothing to give returns plain `result`:

```
fn withdraw(mut a: Account, cents: int) -> result {
  if cents > a.cents { return err("not enough in " + a.name) }
  a.cents -= cents
  return ok()
}

fn transfer(mut from: Account, mut to: Account, cents: int) -> result {
  withdraw(from, cents)?              // on an error, return it
  to.cents += cents
  return ok()
}

match transfer(a, b, 500) {
  ok { print("done") }
  err(message) { print(message) }
}
```

Calling such a function and reading nothing of what it returns is noted
when the definition is stored.

- `ok(value)` and `err(message)` build a result. An `err` takes its type from
  where it is used (a `return`, a typed `let`, an argument).
- `expr?` gives the value of an `Ok`, and for an `Err` returns that error from
  the enclosing function at once. The function must itself return a
  `result[...]` (of any type). `?` may be used anywhere in an expression:
  `return ok(num(a)? + num(b)?)`, `g(f(x)?)`, `if f(x)? > 3 { ... }`. When it
  meets an error, nothing more of that expression is evaluated.
- `match` on a result has the arms `ok(value)` and `err(message)` (also
  accepted capitalised, which is how `caudle show` prints them).
  `is_ok(r)` tests without unpacking. An arm binds each field to one name; if
  the value is a tuple, take it apart inside the arm: `Ok(p) { let (a, b) = p }`.

### Errors of a type

An error is a text unless the result says otherwise: `result[T, E]` is a `T`
or an error that is an `E`, where `E` is a struct or an enum of yours
(`result[ok, E]` when there is nothing to give). `result[T]` is
`result[T, text]`.

```
enum StoreError { NotFound(id: int), Invalid(field: text, why: text), Io(message: text) }

fn find(ts: list[Ticket], id: int) -> result[Ticket, StoreError] {
  for t in ts { if t.id == id { return ok(t) } }
  return err(StoreError.NotFound(id))
}

fn status(r: result[Ticket, StoreError]) -> int {
  match r {
    ok(_) { return 200 }
    err(e) {
      match e {
        NotFound(_) { return 404 }
        Invalid(_, _) { return 422 }
        Io(_) { return 500 }
      }
    }
  }
}
```

- `?` returns an error only from a function whose errors are of the same
  type. To pass on another kind, say what it becomes:
  `map_err(read_file(p), |m| StoreError.Io(m))?`, or, in a function whose
  errors are text, `map_err(find(ts, id), |e| str(e))?`.
- In a test, `?` on any error fails the test with the error written out.
- `is_ok`, `ok_or`, `==`, `str` and `print` work on every result.

## Options

`option[T]` holds either a value of type `T` or nothing. Use it where there
may be no answer and no reason needs giving (where one does, use a result).

```
struct User { name: text, age: option[int] }

fn find_user(users: list[User], name: text) -> option[User] {
  for u in users {
    if u.name == name { return some(u) }
  }
  return none
}

let label = match u.age {
  some(a) { str(a) }
  none { "unknown" }
}
let age = value_or(u.age, 0)
```

- `some(v)` holds `v`; `none` holds nothing. Which option a `none` is comes
  from where it is used: a `return`, an argument, a field, the other side of
  `==`, or a written type (`var best: option[User] = none`).
  Beside another value of known type it takes that type whichever comes
  first: `[none, some(1)]`, `if c { none } else { some(1) }`,
  `same(none, some(3))`. The same holds for `[]`, `{}` and `err(...)`.
- A variable may be called `none`; where it is in scope, the name means
  the variable.
- `match` on an option has the arms `some(value)` and `none` (printed
  capitalised by `caudle show`). `match mut` changes the value where it is.
- Tuples compare with `<`, `<=`, `>`, `>=` part by part, the first parts
  that differ deciding: `(2, "a") < (2, "b")`. Every part must be an int, a
  bool, text or such a tuple (a float has no place in an order of this kind).
- Options compare with `==` when what they hold does: `port == some(80)`,
  `found == none`.
- From the library: `is_some(o)`, `is_none(o)`, `value_or(o, default)`,
  `find_first(xs, f)` (the first item `f` is true for) and
  `lookup(m, key)` for a map.
- `expr?` on an option gives the value of a `some`, and for `none` returns
  `none` from the function, which must itself return an `option[...]`:
  `let boss = find_user(users, u.boss?)?`. (Not in a test, nor inside
  `|...|`.) In a function that returns a result, say what `none` means:
  `let u = match find_user(users, n) { some(u) { u } none { return err("no user " + n) } }`.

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

- A function value is a named function, or one written in place with
  `|x| ...` (see "Functions written in place"), which carries a copy of the
  variables it uses.
- A `mut` parameter is part of the type: `fn on_key(mut game: Game, key: int)`
  is a `fn(mut Game, int)`, and is called with something that can be changed.
  It is a different type from `fn(Game, int)`.
- A function value is called through a variable or parameter, `f(x)`, or
  where it is held: `rule.test(x)`, `table[key](x)`, `fs[1](x)`.
- `rust fn`s are values too, and function values cannot be compared.

## Functions for any type

A function can leave a type to its caller. Name the types it leaves open in
`[ ]` after its name, and use them in the signature and body:

```
fn last[T](xs: list[T]) -> T {
  return xs[len(xs) - 1]
}

fn keep[T](xs: list[T], want: fn(T) -> bool) -> list[T] {
  var out: list[T] = []
  for x in xs {
    if want(x) { push(out, x) }
  }
  return out
}

fn each_to[T, U](xs: list[T], f: fn(T) -> U) -> list[U] { ... }

print(last([1, 2, 3]))            // T is int
print(last(names))                // T is text
let open = keep(tasks, is_open)   // T is Task
```

- The caller writes nothing extra: each type is worked out from the
  arguments. A type parameter that appears only in the result
  (`fn fail[T](at: int, msg: text) -> result[T]`) is worked out from where
  the call is used, as for `none` and `[]`: a `return`, an argument, or a
  `let` with a written type. So is one whose only argument says nothing
  of its type: `let a: list[int] = id([])`, `let p: Pr[int, text] =
  first([], Pr.Neither)`. One that appears in neither is refused.
- Inside the function, a value of type `T` can be stored, passed, returned
  and compared with `==` and `!=`. Nothing else is known about it: no
  fields, no arithmetic, no `str`. Pass a function for anything more
  (`fn(T) -> text`).
- `mut` parameters work as usual: `fn add_twice[T](mut xs: list[T], x: T)`.
- Functions, structs and enums take type parameters.
- A function with type parameters, like a built-in, is a value only where
  the type of function wanted is known (an argument, a `let` with its
  type written): `map(rows, len)`, `let f: fn(text) -> int = len`. (Each
  such naming is a function of its own: two of them are not `==`.) It
  cannot be a `rust fn`, and each type parameter counts as one of its 16
  parameters.

**Structs for any type.** A struct lists its type parameters after its
name, and a type names it with a type for each:

```
struct Slot[T] { label: text, held: option[T] }
struct Entry[K, V] { key: K, value: V, seen: int }

fn fill[T](mut s: Slot[T], x: T) { s.held = some(x) }

fn all_keys[K, V](es: list[Entry[K, V]]) -> list[K] {
  var out: list[K] = []
  for e in es { push(out, e.key) }
  return out
}

let e = Entry { key: "width", value: 2.5, seen: 0 }     // Entry[text, float]
var s: Slot[int] = Slot { label: "count", held: none }  // the written type says what T is
fill(s, 4)
```

- A struct value is written as always, `Name { field: value, ... }`, with
  no types: they are worked out from the fields' values, or from where the
  value is used when a field alone does not say (`none`, `[]`, `{}`): a
  `let` or `var` with a written type, a `return`, an argument.
- Everywhere a type is written, the types are given: `Slot[int]`,
  `list[Entry[text, float]]`, `Slot[T]` inside a function with a `T`.
  `Slot` alone is refused, with the number of types it takes.
- Every type parameter must be the type of some field, or part of one.
- A field's type may name the struct itself, under an `option` or a list
  as usual: `struct Link[T] { value: T, rest: option[Link[T]] }`.
- `==`, `add-field`, `rm-field`, `mv` and the rest work as for any struct.

**Enums for any type** are written the same way:

```
enum Lookup[T] { Fresh(value: T), Stale(value: T, age: int), Missing }
enum Chain[T] { End, Link(first: T, rest: Chain[T]) }

fn usable[T](l: Lookup[T], limit: int) -> option[T] {
  match l {
    Fresh(v) { return some(v) }
    Stale(v, age) { return if age <= limit { some(v) } else { none } }
    Missing { return none }
  }
}

fn count[T](c: Chain[T]) -> int {
  match c {
    End { return 0 }
    Link(_, rest) { return 1 + count(rest) }
  }
}

let a = Lookup.Stale("cached", 3)                  // Lookup[text]
let none_yet: Lookup[float] = Lookup.Missing       // the written type says what T is
let c: Chain[int] = Chain.Link(1, Chain.Link(2, Chain.End))
```

- A variant is written as always, `Name.Variant(values)`, with no types.
  They are worked out from the values given; a variant that holds nothing
  of the type (`Lookup.Missing`, `Chain.End`) takes it from where it is
  used: a `let` or `var` with a written type, a `return`, an argument, the
  other side of `==`, the other items of a list, the other branch of an
  `if`, or the other fields of the variant or struct it is put in,
  whichever side says more.
  Where nothing says, the error asks for a written type.
- Types name it with a type for each parameter, `Lookup[int]`, and every
  type parameter must be the type of some variant's field, or part of one.
- A variant's field may be the enum itself (`rest: Chain[T]`), as for any
  enum. A type no value of which could ever be made is refused: a
  struct with a field of its own type (hold it in an `option` or a list),
  an enum every variant of which holds the enum.
- A function with type parameters called with a struct or an enum of
  numbers is written once for those types; one whose types grow at each
  call of itself (`Nest[(T, T)]` inside `Nest[T]`) is written once for all
  types instead, and then runs a little slower.

### What a type must come with: `where`

- `where` names functions a type must come with: `fn largest[T](xs: list[T]) -> T where compare: fn(T, T) -> int { ... compare(a, b) ... }`. Several: `where compare: fn(K, K) -> int, to_text: fn(K) -> text`.
- A call leaves them out: `largest(points)`. Each is found by name, first match: the caller's own `where` or variable of that name; the function of that name in the scope of a struct or enum the requirement mentions (`geo::compare` for `geo::Point`); one in the caller's scope or an enclosing one; built in: `compare` for int, bool, text, float (NaN last) and tuples of int, bool and text (-1, 0, 1), `to_text` for anything (`str`). One whose signature does not fit is passed over.
- Or the call gives them, last: `largest(points, |a, b| a.x - b.x)`. `show` prints calls with them filled in. All or none.
- One `compare` per scope (no overloading): give each key type its own scope. A type parameter must appear in a parameter, not only after `where`.
- Adding a requirement to a function changes how many arguments its stored callers must give: they are refused until edited, as when a parameter is added by hand.

The function found is written into the stored call, so `show` prints `largest(points, geo::compare)`: renaming `geo::compare` or changing its signature reaches that call like any other use, and putting the shown text back changes nothing. A type can be ordered in more than one way by giving the function at the call.

## Functions written in place

Where a function is wanted as a value, a function's name will do
(`map(words, len)`, `filter(lines, fmt::is_blank)`, `apply(min, 4, 9)`),
or it can be written there:

```
let cheap = filter(items, |it| it.price < limit)
let names = map(sorted_by(cheap, |a, b| a.price < b.price), |it| it.name)
let add = |x: int, y: int| x + y          // nothing says the types, so they are written
let hello = || "hi"                       // no parameters
```

- It is `|parameters| expression`. The body is one expression (which may be
  an `if` or a `match` used as a value), and is what the function gives.
- A parameter's type is taken from where the function is used (the
  parameter it is passed to, the field or variable it is stored in); where
  nothing says, write it: `|x: int| ...`. `caudle show` always prints them.
- The body can use the variables of the function around it. Each one it
  names is **copied in when the function is made**: a later change to the
  variable is not seen, and the body cannot change the variable (have it
  return the new value instead). A function can therefore be returned or
  stored and called later:

  ```
  fn adder(n: int) -> fn(int) -> int {
    return |x| x + n
  }
  ```

- `?` inside it returns the error from the function written in place, not
  from the function around it, so its value must itself be a result:
  `|t: text| ok(parse_size(t)? * 2)`.
- Not inside it: `return`, a parameter of its own declared `mut`
  (it may read a `mut` parameter of the function around it, as a copy).
  A parameter may have the name of a variable around it, which it
  then hides.
- Where the result is known (a declared type, a parameter it is passed
  to), the body is checked against it, so `|x| []` and `|x| err("no")` work
  there.
- A `context` named in the body is read when the function is called, not
  when it is made: only variables are copied in.
- Its parameters and the variables it copies in can be at most 16 together
  (inside a function with type parameters, each of those counts as one).
- A function value is called by writing arguments after it, wherever it
  comes from: a variable (`f(x)`), a field (`rule.test(x)`), an item
  (`ops[name](a, b)`), or a call (`adder(2)(40)`). One that changes its
  argument (a `mut` parameter), or takes more than 6, is called through a
  variable.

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
- The names an arm gives are copies of the fields: changing one would change
  nothing else, so it is refused. To change a variant's fields where they
  are, write `match mut`:

  ```
  enum Doc { Leaf(text: text), Node(kids: list[Doc]) }

  fn append(mut d: Doc, kid: Doc) {
    match mut d {
      Node(kids) { push(kids, kid) }        // changes d's own list
      Leaf(t) { d = Doc.Node([Doc.Leaf(t), kid]) }   // refused: see below
    }
  }
  ```

  What follows `match mut` must be something that can be changed (a `var`,
  a `mut` parameter, or a field, item or map entry of one; an index or key
  in it must be a constant or a name that never changes). Inside an arm,
  each name stands for that field of it, and can be assigned to, passed as a
  `mut` argument, pushed onto, or opened by another `match mut`. While the
  arm runs, the thing matched can be read by its own name but changed only
  through the arm's names, so the `Leaf` arm above is refused. An arm that
  names no field (`Leaf(_)`, a variant without fields, or `else`) may
  replace the whole value; an arm that needs a field's value to build the
  replacement belongs in an ordinary `match`, whose names are copies.
- One arm may serve several variants: `Add(a, _), Sub(a, _) { ... }` or
  `Nop, Halt { ... }`. The body must make sense for each. It is stored as
  an arm per variant, and shown together again.
- The names bound by an arm cannot be reassigned. Fields are read only through
  `match`. Enum values are compared with `==` like any other value.

**`match` as a value.** Where each arm ends in an expression, a `match` is
an expression itself, like `if ... { a } else { b }`:

```
let width = match shape { Dot { 1 } Line(n) { n } else { 0 } }
return match lookup(table, key) { ok(v) { v } err(_) { fallback } }
```

The arms must all give the same type. It may be written over several lines;
it is stored on one.

Before its value an arm may have `let` lines and calls (separated by new
lines or `;`). Loops and other statements go before the `match` or in a
function:

```
let total = match parse_row(line) {
  ok(row) {
    let net = row.price * row.count
    log("row " + row.id)
    net - row.discount
  }
  err(e) { return err("line " + str(n) + ": " + e) }
}
```

This is for arms that name a variant; an arm of a `match` on numbers or
text, used as a value, is one expression.

An arm of a `match` used as a value, or a branch of an `if` used as a value,
may leave instead of giving a value: `return ...` (the enclosing function
returns) or a call to `fault`. That is how to take the value out of a
`result` or stop:

```
let rows = match csv::parse(input) { ok(r) { r } err(e) { return err("bad input: " + e) } }
let n = if len(xs) > 0 { xs[0] } else { return 0 }
let cfg = match load() { ok(c) { c } err(e) { fault(e) } }
```

### `match` on numbers and text

A `match` whose arms start with a number, text, `true` or `false` compares
its subject with each; an arm may list several values, and `else` takes the
rest:

```
match op {
  "inc" { acc += 1 }
  "dec" { acc -= 1 }
  "skip", "pass" { continue }
  else { return err("unknown op " + op) }
}

let label = match code { 200 { "ok" } 404 { "missing" } else { "other" } }
```

As a value it needs an `else`. An arm may be a character, `'a'`, which is
its number. The subject is compared once per arm, so it may be any
expression that holds no call (`x`, `p.kind`, `xs[0]`, `x % 3`); for a call,
name its result first: `let n = len(xs)`. It is another way to write the `if`
chain, and that chain is what is stored and what `caudle show` prints:
`if op == "inc" { ... } else if op == "dec" { ... } ...`.

## Constants

A value with a name, the same everywhere and never set:

```
const max_depth: int = 64
const op::halt: int = 0
const op::add: int = 1
const greeting: text = "hello"
const weekdays: list[text] = ["mon", "tue", "wed", "thu", "fri"]

fn step(code: int, acc: int) -> int {
  match code {
    op::add { return acc + 1 }
    op::halt { return acc }
    else { fault("unknown code " + str(code)) }
  }
}
```

- A constant is an int, a float, a text or a bool, written as a literal, or
  a list of those (a table). For anything else, write a function that
  returns it.
- A constant list is made once, at its first use, and every use reads that
  one list: `weekdays[i]` in a loop costs an index. It cannot be changed;
  `var mine = weekdays` gives a copy that can.
- It is read by its name, like a variable, and lives in a scope like any
  definition. Changing it rechecks and reruns what uses it.
- A `match` whose arms all name constants compares its subject with each,
  like a `match` on numbers or text, and is stored and shown as that `if`
  chain. Used as a value it needs an `else`, and each arm is one expression.
- Names start with a lower-case letter, as functions' do.

## Statements

One statement per line (or separate with `;`). A line may continue after a
binary operator, or anywhere inside `( )` or `[ ]`.
In an assignment, the indexes and keys on the left are worked out first,
then the value on the right, and then the value is stored (an index out of
range faults at that point).

```
let x = 5                 // never changes; the type is inferred
var total = 0             // can be given a new value, and changed in place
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
for (k, v) in entries(m) { ... }   // each item a tuple, its parts named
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
- `for x in xs` visits the items the list had when the loop began; `x` is a
  copy of each. To change the items, loop over positions:
  `for i in 0..len(xs) { xs[i].done = true }`.
- The words the language is written with (`fn`, `struct`, `enum`, `let`,
  `var`, `if`, `else`, `while`, `for`, `in`, `match`, `return`, `break`,
  `continue`, `true`, `false`, `int`, `float`) cannot name a variable, a
  parameter or a definition. They can name a field: `struct Token { var:
  text, for: int }`, `t.var`, `Token { var: "x", for: 1 }`.
- There is no `++` and no `? :`. Write `x += 1`, and for a choice between two
  values `let size = if n > 9 { "big" } else { "small" }` (each branch is one
  expression; `else if` chains are allowed).
- Recursion hundreds of thousands of calls deep is fine in a native program.
  Deeper than the stack allows is a fault ("recursion is too deep"), with
  whatever was printed before it kept. How deep that is differs between the
  interpreter, compiled code and a release build, so do not rely on a program
  reaching a particular depth. Interpreted in a browser the limit is 1,000
  calls. A recursion that never ends and keeps nothing for after each
  call may, in a release build, run for ever instead of faulting: the C
  compiler makes a loop of it.
- `x += e` means `x = x + e`, and `caudle show` prints either as `x += e`.
  Because that reads the left side twice, the left side may not contain a
  call: write `let i = next(c)` and then `xs[i] += 5`.
- `let _ = f()` discards a value. `_` may be used any number of times and
  cannot be read.

## Expressions

- A text of several lines can be written as a block: `"""` ends a line,
  the text's lines follow, and a line starting with `"""` closes it. The
  closing line's indentation is taken off every line, and the text has no
  line end after its last line (leave a blank line there for one):

  ```
  let page = """
    Usage: report FILE
      -q   print nothing but errors
    """
  // page == "Usage: report FILE\n  -q   print nothing but errors"
  ```

  `//` and `"` are plain text inside it, and the escapes work as in any
  text (so a `\` is written `\\`). `show` prints a text of several lines
  this way, and a short one on one line with `\n`.
- Literals: `42`, `-9223372036854775808` (the smallest int), `0xff`, `0b1010` (hex and binary give the 64 bits written, so `0xffffffffffffffff` is `-1`; `show` prints them in hex or binary again), `true`, `false`, `"text"` with escapes `\n \r \t \" \\ \0` and `\x1f` (two hex digits below 80; for any other byte use `chr(n)`), and
  characters `'a'`, `'\n'`, `'\r'`, `'\t'`, `'\''`, `'\\'`, `'\0'`. A character is an `int`:
  the byte value. `ord(line, i) == '#'`.
- Arithmetic on ints: `+ - * / %`. Division truncates toward zero and the
  remainder takes the sign of the left operand (`-7 / 2` is `-3`, `-7 % 2` is
  `-1`). Dividing by zero is a fault.
- `== !=` on any two values of the same type: they are equal when they hold
  the same things (the same fields, the same items in the same order, the
  same keys with equal values, the same variant with equal fields). Two
  floats compare as numbers; a float inside a struct, list or other value
  compares exactly, bit for bit (so `0.0` and `-0.0` inside two structs
  differ), and so does a float compared through a type parameter or looked
  for with `contains`, `index_of` or `unique`. Not on a type that holds a
  function or a Rust value; where such a value is compared through a type
  parameter (`contains(fs, f)`), two functions are equal when they are the
  same function with equal copied-in values, and two Rust values when they
  are the same one.
- `< <= > >=` on two ints, or two texts (byte order, so `"B" < "a"` and
  `"a" < "ab"`).
- Logic on bools: `&& || !`, short-circuit.
- `+` on two texts joins them. Convert other values first: `"n = " + str(n)`.
  Each `+` copies both sides; to build a long text from many pieces, push them
  to a `list[text]` and `join` once.
- Bits of ints: `a & b`, `a | b`, `a ^ b`, `a << n`, `a >> n` (`>>` keeps the
  sign; `ushift_right(a, n)` does not), and `|=`, `&=`, `^=`, `<<=`, `>>=`.
  A shift by 64 or more, or by a negative count, gives 0 (`>>` gives 0 or
  -1, the sign). Each is the
  built-in `bit_and`, `bit_or`, `bit_xor`, `shift_left`, `shift_right`, and
  `show` prints the operator whichever was written.
- Precedence, loosest first: `||`, `&&`, comparisons, `|`, `^`, `&`, `<< >>`,
  `+ -`, `* / %`, unary `- !`. As in Rust and Python: `a & mask == 0` is
  `(a & mask) == 0`, and `1 << n + 1` is `1 << (n + 1)`.
- Operands and arguments are evaluated left to right.
- `xs[i]` (zero-based; fault if out of range; a negative number written
  as the index is refused when the code is put), `m[key]` (fault if the key is
  absent), `value.field`, `Name { field: value, ... }` (every field, any
  order), `[a, b, c]`, `{key: value, ...}`.

## Built-in functions

Output and input:

| Call | Result |
|---|---|
| `print(a, b, ...)` | Prints the values with a space between, then a line break. Each is a text (as it is) or anything `str` writes. Kept as `print(a + " " + str(b))` and shown with commas again. |
| `input()` | Every line of standard input as `list[text]`, without line ends. Written as the list of a loop, `for line in input() { ... }`, it is read a line at a time and never held whole (so input of any size takes no more memory than its longest line; what the body itself reads from standard input comes out of the lines not yet reached). A final line break does not add an empty line (input of just one line break is one empty line); a last line without one is still returned; a `\r` directly before a line break is removed (any other `\r` is kept). Empty input gives an empty list. Outside such a loop it reads everything left the first time it is called, and a later call gives an empty list; after a loop over `input()` that stopped early (`break`, `return`), the lines not reached are still there for the next `input()`, `read_line()` or `read_all()`. |
| `fault(t)` | Stops the program with the message `t`. |

Text (positions count bytes, from 0):

| Call | Result |
|---|---|
| `len(t)` | Number of bytes. |
| `str(x)` | Text form of an int, bool, float or big. Also of any list, map, tuple, struct, enum, option or result, written as a program writes it, with texts inside in quotes: `str([1, 2])` is `[1, 2]`, `str(p)` is `P { x: 1, y: 2 }`, `str(m)` is `{"a": 1}`, `str(some(3))` is `some(3)`. For looking at a value while finding a fault: `print(str(state))`. A struct or enum in a scope is named in full (`geo::P { x: 1 }`; the library's without `std::`). What it writes reads back as the same value in a program, except a big (written as its digits), `nan` and the infinities, and a text with bytes that are not UTF-8 (written `\xNN`). Not of a value that holds a function, nor of a type that holds itself with an ever larger type inside. |
| `substr(t, from, to)` | Bytes `from` up to but not including `to`. Fault unless `0 <= from <= to <= len(t)`. |
| `ord(t, i)` | The byte at position `i` as an int. Fault if out of range. |
| `chr(n)` | A one-byte text, `n` from 0 to 255. |
| `from_bytes(xs)`, `bytes(t)` | The text with the bytes in a `list[int]` (each 0 to 255, or a fault), and the bytes of a text. To build binary output, push ints onto a list and convert once: far cheaper than joining one-byte texts. |
| `find(t, part)`, `find(t, part, from)` | Position of the first occurrence of `part`, or `-1`; with `from`, the first at or after that byte, so a loop can walk every occurrence. |
| `split(t, sep)` | The pieces of `t` between occurrences of `sep`. `split("a,,b", ",")` is `["a", "", "b"]`; `split("", ",")` is `[""]`. `sep` must not be empty. |
| `fields(t)` | The pieces of `t` separated by runs of spaces, tabs and line ends (`\r`, `\n`), with no empty pieces. `fields("  a  b ")` is `["a", "b"]`. |
| `fields(t, seps)` | The same, but separated by runs of any of the bytes in `seps`. `fields(line, " ")` splits on spaces only; `fields("a, b;c", ",; ")` is `["a", "b", "c"]`. A text of only separators gives an empty list. |
| `words(t)` | The longest runs of ASCII letters: `words("Don't stop9now")` is `["Don", "t", "stop", "now"]`. |
| `bit_and(a, b)`, `bit_or(a, b)`, `bit_xor(a, b)`, `shift_left(a, n)`, `shift_right(a, n)` | Bit operations on ints; the same as the operators `&`, `|`, `^`, `<<`, `>>`. `shift_right` keeps the sign. |
| `ushift_right(a, n)`, `rotate_left(a, n)` | A shift right that brings in zeros, and a turn of all 64 bits: what hashes and random generators are written with. |
| `trim_left(t)`, `trim_right(t)` | `t` without blanks (spaces, tabs, line ends) at the start, or at the end. |
| `pad_right(t, width, fill)` | The same, with the fill added on the right. |
| `has_line()`, `read_line()` | Standard input a line at a time, for input too large to hold whole: `while has_line() { let line = read_line() ... }`. A line is as `input()` gives it. `read_line()` with no input left is a fault. |
| `write(t)` | The text on standard output with nothing added: no line break. For a line built from parts without joining them first. |
| `read_all()` | Everything on standard input as one text, byte for byte: nothing removed, nothing split. Use it instead of `input()` when line ends or a missing last line break matter. |
| `pad_left(t, width, fill)` | `t` with the one-byte text `fill` added on the left until it is `width` bytes long: `pad_left(str(7), 3, "0")` is `"007"`. Longer text is returned unchanged. |
| `join(parts, sep)` | The texts of a `list[text]` with `sep` between them. |
| `trim(t)` | Without leading and trailing spaces, tabs and line ends. |
| `lower(t)`, `upper(t)` | ASCII letters changed, other bytes kept. |
| `is_int(t)` | Whether `parse_int(t)` would succeed (so a sign is allowed). |
| `is_float(t)` | Whether `parse_float(t)` would succeed. |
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
| `remove_at(xs, i)` | Removes and returns the item at `i`; later items move down. Taking the first of a list of more than 16 items, `remove_at(xs, 0)`, does not move the rest: a list pushed at the end and taken from at the front is a queue, at no cost per item. |
| `slice(xs, from, to)` | A new list of positions `from` up to but not including `to`. |
| `reverse(xs)` | Reverses in place. |
| `reserve(xs, n)` | Makes room in the list for `n` more items now, so that adding them moves nothing. Changes nothing you can see; only worth it before a long run of `push` whose length is known. Faults if `n` is negative. |
| `truncate(xs, n)` | Keeps the first `n` items in place, and the list's room: filling it again allocates nothing. Faults if `n` is negative or more than `len(xs)`. |
| `repeat(v, n)` | A new list of `n` copies of `v`. `repeat(repeat(0, cols), rows)` is a grid whose rows are separate. |
| `sort(xs)` | Sorts a `list[int]`, `list[float]` or `list[text]` in place, ascending (text in byte order; a float that is not a number comes last; -0.0 and 0.0 are equal). |
| `order(xs)` | For a `list[int]`, `list[float]` or `list[text]`: the positions of its items in ascending order, as a `list[int]`. Equal items keep their original order (stable). |
| `sort_by(xs, before)` | Sorts any list in place by your own rule. `before` is the name of a function `fn before(a: T, b: T) -> bool` that returns true when `a` must come before `b`, or one written in place, `sort_by(rows, |a, b| a.n > b.n)` (which is kept, and shown, as `rows = sorted_by(rows, |a, b| a.n > b.n)`; the list is then a variable, a field or an item at a position that is a name or written out, not one found by a call). Stable. (A rule that contradicts itself still leaves every item in the list, in some order.) |
| `heap_push(h, v)`, `heap_pop(h)` | Treat a `list[int]` as a priority queue: `heap_pop` removes and returns the smallest value. |
| `heap_push_by(h, v, before)`, `heap_pop_by(h, before)` | A priority queue of anything: `before(a, b)` says `a` comes out first. For several keys queue tuples, which compare part by part: `heap_push_by(h, (cost, id), \|a, b\| a < b)`, then `let (cost, id) = heap_pop_by(h, \|a, b\| a < b)`. Faults on an empty list. |
| `pop_front(xs)` | Removes and returns the first item (`remove_at(xs, 0)`), at no cost per item: with `push` a queue; with `pop` too, a queue open at both ends. Faults on an empty list. |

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
| `has(m, k)` | Whether the key is present. Asking a map for the key it was last asked for is free, so `if has(m, k) { ... m[k] ... }` searches once. |
| `get(m, k, default)` | The value for `k`, or `default` if absent. |
| `m1 == m2` | Two maps are equal when they hold the same keys with equal values, in whatever order they were added. |
| `m[k]` | The value for `k`. Fault if absent. |
| `m[k] = v` | Adds or replaces. |
| `remove(m, k)` | Removes the key if present. To empty a map, give it a new one: `m = {}`. |
| `add_to(m, k, n)` | Adds `n` to the int under `k`, which counts as 0 if absent: `add_to(counts, word, 1)`. One lookup, where `m[k] = get(m, k, 0) + n` makes two. |
| `keys(m)` | A new `list[K]` of the keys, in the order they were added. A key that is removed and added again goes to the end. |

`m[k] += 1` needs the key to exist (a missing key is a fault when it runs,
not an error at `put`); to count, write `m[k] = get(m, k, 0) + 1`. A map or
list held in a struct field is used the same way: `book.totals[k] = v`.

Costs, roughly: `push`, `pop`, indexing and map operations are constant time;
`insert`, `remove_at` and `slice` move or copy the items after the position
(taking the first item of a long list aside, which moves nothing);
`+` on text copies both sides; `print` is buffered and cheap, and output
printed before a fault is still written.

## The standard library

More functions come with every database, written in Caudle, in the scope
`std`. Call them by their plain names: a name that is not one of your
definitions is looked for there. `caudle index std::` lists them with their
signatures, `caudle show std::NAME` prints one, and `caudle find --in std --sig
TEXT` searches them. A definition of your own with the same name takes its
place.

**Lists.** Functions that take a function take the name of one, or one
written in place (`|x| ...`).

| Call | Gives |
|---|---|
| `map(xs, f)` | A list of `f(x)` for each item. |
| `filter(xs, keep)` | The items `keep(x)` is true for. |
| `any(xs, f)`, `all(xs, f)`, `count(xs, f)` | Whether `f` holds for one, for all; for how many. |
| `position(xs, f)` | The position of the first item `f` holds for, or -1. |
| `reduce(xs, start, f)` | `f(f(f(start, x0), x1), ...)`. |
| `clear(xs)` | Empties a list where it is (`xs` is a `var` or other place), keeping its room: `truncate(xs, 0)`. |
| `extend(xs, ys)` | Adds every item of `ys` to the end of `xs`, where it is. |
| `sum_by(xs, f)`, `min_by(xs, f)`, `max_by(xs, f)` | The sum of `f(x)` (ints); the item with the least or greatest `f(x)`. |
| `first(xs)`, `last(xs)` | The first or last item (a fault if there is none). |
| `take(xs, n)`, `drop(xs, n)`, `chunks(xs, n)` | The first n, the rest, runs of n. |
| `unique(xs)`, `flatten(xss)`, `reversed(xs)` | Without repeats (the first of each kept, in order; quick for ints and texts, and for other items each is compared with every one kept, so use a map for many); one list of several; a reversed copy. |
| `sorted_by(xs, before)` | A sorted copy, by your own rule (`before(a, b)`: a comes first). Stable. |
| `sort_by_key(xs, key)` | Sorts any list in place by an int worked out for each item (`sort_by_key(orders, total_of)`, or a function written in place), smallest first; equal ones keep their order. The key function is called once for each item, in order, before anything moves. Many times quicker than `sort_by` on a long list. `sort_by_key_float` and `sort_by_key_text` do the same by a float (not-a-number last) and by a text (byte order). For largest first, negate the key or `reverse` after. |
| `zip(a, b)`, `enumerate(xs)` | Pairs `(a[i], b[i])`; pairs `(i, xs[i])`. |
| `range(from, to)` | The ints from `from` up to, not including, `to`. |
| `range_step(from, to, step)` | The same in steps of `step`, which may be negative: `range_step(0, 10, 3)` is `[0, 3, 6, 9]`, `range_step(5, 0, -2)` is `[5, 3, 1]`. Fault if `step` is 0. `for i in range_step(a, b, 2)` with the step written as a number counts, and makes no list. |
| `swap(xs, i, j)` | Exchanges two items of a list, where it is. |
| `group_by(xs, key)`, `count_by(xs, key)` | A map from `key(x)` (anything that can be a map key: `|w| len(w)`, `|p| (p.x, p.y)`) to the items, or to how many. |
| `par_map(xs, f)` | `map(xs, f)` with the work spread over the machine's cores in a program made by `caudle build`; under `caudle run`, in tests and in the browser the tasks run in order, with the same result and the same output. A task sees contexts as they were at the call and faults if it changes one it did not set itself with `with`; it faults if it reads standard input. What tasks print comes out in the items' order, and a fault or `exit` in one ends the program as if they had run in order. `par_threads()` is how many run at once; `CAUDLE_THREADS=N` sets it. |
| `partition(xs, f)` | `(those f holds for, the rest)`. |
| `entries(m)` | A map as a list of `(key, value)`, in the order the keys were added. |
| `lower_bound(xs, x)` | In a sorted `list[int]`, where `x` would go. |

**Numbers and text.** `clamp(x, lo, hi)`, `gcd(a, b)`, `pow_int(base, n)`,
`lines(t)` (a text's lines, without their ends), and for input that may be
wrong, `try_int(t)` and `try_float(t)`: a `result` holding the number or an
error that quotes the text, where `parse_int` and `parse_float` fault
(`n += try_int(field)?`).

**Built into the language** (these work on several types, which a Caudle
function cannot):

| Call | Gives |
|---|---|
| `xs + ys` | A new list: the items of `xs`, then of `ys`. |
| `contains(xs, x)`, `index_of(xs, x)` | Whether a list has an item equal to `x`; where (or -1). |
| `contains(t, part)`, `index_of(t, part)` | The same for a text within a text. |
| `starts_with(t, p)`, `ends_with(t, p)` | Whether a text begins or ends with another. `starts_with(t, p, at)`: whether `p` is what `t` holds from byte `at` on (false when `at` is outside `t`); no text is made, unlike `substr(t, at, at + len(p)) == p`. |
| `replace(t, from, to)` | Every `from` in `t` replaced by `to`. |
| `sum(xs)`, `min(xs)`, `max(xs)` | Over a `list[int]` or `list[float]` (min and max fault on an empty list). |
| `sorted(xs)` | A sorted copy of a `list[int]`, `list[float]` or `list[text]`. |
| `split_once(t, sep)` | The parts of `t` before and after the first `sep`, as a pair; `(t, "")` if there is none. |
| `ok_or(r, default)` | A result's value, or `default` if it is an error. |
| `map_err(r, f)` | The same result with its error changed by `f`. |
| `round_to(x, places)` | A float rounded to `places` decimals. |
| `int_entries(m)` | The same as `entries` (which takes a map with any keys), kept for maps with int keys. |
| `sum_by_float(xs, f)` | Like `sum_by`, where `f` gives a float. |
| `mean(xs)`, `median(xs)`, `percentile(xs, p)` | Of a `list[float]`; `p` from 0 to 100. Fault on an empty list. |
| `percentiles(xs, ps)` | `percentile(xs, p)` for each `p` in `ps`, sorting once: use it for several of the same list. |
| `values(m)` | A map's values, in the order its keys were added. |
| `sin cos tan exp ln log10 ceil` (one float), `atan2(y, x)` | As named. |

**Modules.** Larger parts of the library are scopes inside `std`, called with
the scope's name: `json::parse(t)`, `date::iso(d)`. `caudle index std::json`
lists a module with a line about each function.

### JSON for a struct or enum

`derive json Name`, on a line of its own among definitions, has the tool
write two functions beside `Name`:

```
struct Pos { line: int, col: int }
enum Tok { Word(text: text, at: Pos), Num(value: float), End }
struct Doc { title: text, toks: list[Tok], first: option[Pos] }

derive json Doc

fn save(d: Doc) -> text {
  return json::to_text(doc_to_json(d))
}

fn load(t: text) -> result[Doc] {
  return doc_from_json(json::parse(t)?)
}
```

- The functions are `doc_to_json(x: Doc) -> json::Value` and
  `doc_from_json(v: json::Value) -> result[Doc]`: the type's name in lower
  case with `_` between its words, in the type's scope.
- The types `Doc` holds (`Tok`, `Pos`) get theirs too, unless the program
  already has functions of those names.
- They are ordinary definitions: `caudle show doc_from_json` prints one. The
  comment above each says it is derived. When a `put` changes the type, they
  are written again in the same write; a derived function edited by hand is
  overwritten then (remove its comment's first words to keep the edit).
- The form: a struct is an object of its fields; an `option` is the value or
  `null`, and as a field may be absent; a list or tuple is an array; a map
  with text or int keys is an object; an enum variant with no fields is its
  name as a text, and any other is `{"Word": {"text": "x", "at": {...}}}`.
- An error from reading names the field: `first: col: expected a whole
  number but found the text "x"`.
- Refused, with what to write instead: a type that holds a function, a
  `result`, a `big`, a `rust type`, a map with other keys, or type parameters.

| Module | What it has |
|---|---|
| `json::` | `Value` (an enum: `Null`, `Bool`, `Int`, `Float`, `Text`, `Array`, `Object`); `parse(t) -> result[Value]`; `to_text(v)`, `pretty(v, indent)`; `get(v, key)`, `item(v, i)`, `at(v, "a.b[2].c")`, each a `result`; `as_int`, `as_float`, `as_text`, `as_bool`, `as_list`; `has`, `keys`, `length`, `kind`; `obj()`, `arr()`, `num(n)`, `decimal(x)`, `string(t)`, `boolean(b)`, `null()`, `array(items)`; `set(mut v, key, value)`, `push(mut v, item)`; `equal(a, b)`. |
| `csv::` | `parse(t) -> result[list[list[text]]]` (quotes, doubled quotes, line breaks inside quotes), `parse_with(t, separator)`; `records(t) -> result[list[map[text, text]]]` (first row as names); `to_text(rows)`, `line(fields)`. |
| `date::` | `Date` and `DateTime` (no time zones). `date(y, m, d) -> result[Date]`, `year month day weekday weekday_name day_of_year iso_week`; `add_days add_months add_years days_between compare before after first_of_month last_of_month next_weekday`; `parse(t)`, `parse_with(t, pattern)`, `iso(d)`, `format(d, pattern)` (`YYYY MM DD M D MMMM MMM dddd ddd hh mm ss`); `datetime(y, mo, d, h, mi, s)`, `from_unix`, `unix`, `add_seconds`, `iso_datetime`, `parse_datetime`; `duration_text(seconds)`. |
| `fmt::` | Numbers: `fixed(x, places)`, `percent(x, places)`, `grouped(n)` (`1,234,567`), `money(cents, symbol)`, `hex(n, width)`, `bin(n, width)`, `ordinal(n)`. Text: `ljust rjust center` (to a width), `count(t, part)`, `index_of(t, part, from)`, `find_last(t, part)`, `html_escape(t)`, `replace_first`, `repeat_text`, `reverse_text`, `capitalize`, `title`, `strip_prefix`, `strip_suffix`, `is_blank`, `truncate(t, width)`, `wrap(t, width)`. `table(header, rows)`; `fill("Hello {name}", values) -> result[text]`. |
| `random::` | `rng(seed) -> Rng`, then with `mut r`: `below(r, n)`, `randint(r, lo, hi)`, `random(r)` (a float below 1), `uniform`, `chance(r, p)`, `gauss(r, mu, sigma)`, `shuffle(r, mut xs)`; and, as results (an error for an empty list, or for more than there is), `choice(r, xs) -> result[T]`, `weighted_choice(r, xs, weights) -> result[T]`, `sample(r, xs, k) -> result[list[T]]`. The same seed gives the same sequence. |
| `sorted::` | A map with int keys kept in order: `var m: sorted::Map[V] = sorted::new()`, then `set(m, k, v)`, `remove(m, k)`, `get(m, k, default)`, `find(m, k) -> option[V]`, `has`, `size`; `keys`, `values`, `entries` (pairs) come out smallest key first; `range(m, from, to)` is the pairs with `from <= key < to`; `first(m)`, `last(m)`, `at_or_after(m, k)`, `at_or_before(m, k)` give `option[(int, V)]`. Every call is written with the scope: `sorted::set(m, 7, "x")`. To walk part of it without making a list: `var p = sorted::seek(m, from)` (or `sorted::start(m)`), then `while sorted::more(m, p) { ... sorted::key(m, p) ... sorted::value(m, p) ... sorted::step(m, p) }`, on a map that does not change meanwhile. `==` is refused on a sorted map and on anything holding one, and so are `contains`, `index_of` and `unique` on lists of them (two that hold the same may be arranged differently): `sorted::same(a, b)` compares them, as long as their values are not sorted maps themselves. A function of your own written for any type (`fn eq[T](a: T, b: T)`) is not refused when given one, and compares arrangement: do not. Its fields are its own: leave them alone. To change a value that holds a list or a map without copying it (`get`, change, `set` copies, because the map still holds the value while it is changed), exchange it: `var lv = sorted::put(m, k, stand_in)` puts a small stand-in for `k` and gives back the value that was there, now held by nothing else; change it; `sorted::put(m, k, lv)` puts it back. `put` is a fault for a key the map does not have. Searching is by halving; adding or removing a key moves about the square root of the number of keys. It is held in pieces, so a copy kept elsewhere (an earlier state for undo, a snapshot) costs little when the map is then changed, where a sorted list would be copied whole: use it for an ordered collection or an index that changes while earlier states are kept. |
| `sorted_text::` | The same with text keys, in byte order. For a key of several parts, join them into one text that sorts the same way (numbers that are not negative padded to one width: `fmt::rjust(str(n), 10)`). |
| `ordered::` | The same with any key: `ordered::Map[K, V]`, whose functions have `where compare: fn(K, K) -> int`: found for the key type, or given as the last argument (`ordered::set(m, k, v, by_name)`) for another order. Two keys are the same when `compare` gives 0. As fast as `sorted::`. |
| `fs::` | Files a piece at a time: `open(p)`, `create(p)`, `append(p)` → `result[File]`; `read(f, n)` → `result[text]` ("" at end), `read_line(f)` → `result[option[text]]`, `write(f, t)`, `seek(f, at)`, `seek_end(f)` → length, `sync(f)` (on disk), `close(f)`; `each_line(p, |l| keep_going)`; `walk(dir)` → all files below; `copy(a, b)`, `remove_tree(dir)`; `join(dir, name)`, `base_name`, `dir_name`, `extension`. |
| `proc::` | `run(args)`, `run_with(args, stdin)`, `run_within(args, stdin, seconds)` (ended at the limit: code 124), `shell(line)` → `result[Output]` (`code`, `out`, `err`); `output(args)` → `result[text]` (error unless exit 0). No shell unless `shell`. |
| `net::` | TCP: `connect(host, port)` → `result[Conn]`; `listen(host, port)` → `result[Listener]` (host `""` all addresses, port 0 any: `port(l)`), `accept(l)`; `read(c, n)` ("" when closed), `read_exact(c, n)`, `read_line(c)` → `result[option[text]]`, `read_all(c)`, `write(c, t)`, `close(c)`, `close_listener(l)`, `set_timeout(c, secs)`, `peer(c)`. A task may close what another is reading or accepting on: that call ends (a read with "", an accept with an error), and later calls give errors. |
| `task::` | Threads: `let t = task::spawn(|| work(x))` → `task::Task[T]`, `join(t)` → `T` (once), `join_all(ts)`, `is_done(t)`; `task::start(|| serve(c))` for one nobody joins; `task::run(|| drain(q))` → `Task[bool]` for one that gives nothing and is joined. A task has its own copy of everything it changes and sees contexts as at its start; share through channels. A fault in any task ends the program; `main` returning ends it too. Under `caudle run` and in a `test`, tasks take turns: one runs until it waits (channel, join, I/O, `sleep`), so results match a built program's except where they depend on which task is first. A built program (and `run --built`) runs them at once on several cores. Tasks that all wait on each other fault under `run`. |
| `chan::` | `let c: chan::Chan[T] = chan::new()` (or `bounded(n)`: senders wait when full); `send(c, v)` → `bool` (false if closed), `recv(c)` → `option[T]` (waits; `none` once closed and empty), `recv_within(c, secs)`, `close(c)`, `is_closed(c)`, `waiting(c)`, `drain(c)` → `list[T]`. `select(cs)` → `option[(int, T)]`: waits on a list of channels, gives the position and value (`some(p) { let (i, v) = p ... }`), `none` once all are closed and empty; `select_within(cs, secs)`. Many senders and receivers. |
| `regex::` | `compile(p)` / `compile_with(p, "ims")` → `result[Regex]`; `is_match`, `full_match`, `find(re, t)` → `option[Match]` (`start`, `end`, `text`, `groups`; `group(m, i)`), `find_all`, `find_all_text`, `count`, `replace(re, t, "$2-$1")`, `replace_first`, `replace_with(re, t, f)`, `split`, `escape(t)`; one-shot `matches(p, t)`, `search`, `substitute`, `split_by` → results. Perl syntax without backreferences or lookaround; bytes, not Unicode; linear time. |
| `tz::` | `load("Europe/Berlin")`, `local()` → `result[Zone]`; `utc()`, `fixed(secs, abbr)`; `offset_at(z, unix)`, `abbreviation_at`, `is_dst_at`; `to_local(z, dt)`, `from_local(z, wall)` → result (skipped time: error; repeated: earlier; `from_local_with(z, wall, later)`, `from_local_shift`); `format(z, dt, pattern)` (+ `%z %:z %Z`), `iso(z, dt)`. Reads the system zone database. |
| `http::` | Client: `get(url)`, `post(url, body, content_type)`, `request(method, url, headers, body)` → `result[Response]` (`status`, `headers`, `body`); `request_with(…, Options)` (timeout, redirects); `https://` goes through the system `curl`. Server: `serve(l, handler)` (a task per connection; handler `fn(Request) -> Response`; `Request`: `method`, `path`, `query`, `headers` (lower-case names), `body`, `params`), `serve_n(l, handler, n)`, `listen_and_serve(port, handler)`; `text_response(200, t)`, `json_response`, `html_response`, `redirect`, `not_found`; `router([Route { method: "GET", pattern: "/users/:id", handler: show }])`; `url_encode`, `url_decode`, `parse_query`, `form_decode`, `parse_url`, `header(headers, name)`. HTTP/1.1; bodies whole, not streamed. |
| `kv::` | A store in one file: `open(path)` → `result[Store]`; `put(mut s, k, v)`, `delete(mut s, k)`, `batch(mut s, [kv::Op::Put(k, v), kv::Op::Delete(k)])` (all or nothing) → results; `get(s, k)` → `option[text]`, `has`, `keys`, `keys_with_prefix`, `range(s, from, to)`, `entries`, `count`; `compact`, `close`; `put_int`/`get_int`, `put_json`/`get_json`. Keys and values any bytes, all held in memory; each change is appended before the call returns; one writer. |
| `bin::` | Binary data in a text: `u8 u16le u16be u32le u32be u64le u64be` and `i…`, `f32le f64le …` `(t, at)`; `pack_u16le(n)` … → text; `hex`, `from_hex`, `base64`, `from_base64`, `base64url`, `from_base64url` (decoders → result); `xor`, `concat`, `fill(byte, n)`, `equal_ct`; `uvarint`, `read_uvarint(t, at)` → `result[(value, next)]`. |
| `hash::` | `sha256(t)` → 32 raw bytes, `sha256_hex`; `sha1`, `md5` (+ `_hex`); `hmac_sha256(key, msg)` (+ `_hex`), `hmac_sha1`; `crc32(t)`, `adler32`, `fnv1a64` → int; streaming `sha256_new()`, `sha256_update(mut s, t)`, `sha256_finish(s)`. |

**The system.** What can fail gives a `result`.

| Call | Gives |
|---|---|
| `args()` | The program's arguments (`list[text]`). Under `caudle run`, those after `--`: `caudle run -- config.json in.log`. |
| `env(name)` | An environment variable, or `""`. |
| `read_file(path)` | `result[text]`: the whole file. |
| `write_file(path, t)`, `append_file(path, t)` | `result[int]`: the bytes written. |
| `file_exists(path)`, `list_dir(path)`, `remove_file(path)` | A bool; `result[list[text]]`, sorted; `result[int]`. |
| `now()`, `clock()` | Seconds since 1970 (int); seconds on a clock that only goes forward (float), for timing. |
| `eprint(t)`, `exit(code)` | A line on standard error; end the program now, with what was printed written out first (the system keeps the low 8 bits of `code`, so use 0 to 255). Like `fault`, it can end a function that returns a value, or stand where a value is wanted. |

A test that reads a file or the clock depends on more than the code, so its
kept result can go stale: keep such calls out of what tests run, or pass
the data in.

## Rust and the browser

Two things are documented separately, since most programs need neither:

- **Rust.** A definition can be a `rust fn` whose body is Rust, crates from
  crates.io can be used (`crate regex = "1"`), Rust types can be held as
  values, and Rust can call Caudle functions back. Read `caudle help rust`
  before using any of it.
- **A browser.** Functions can be built into a WebAssembly page, compiled or
  interpreted with live reload. Read `caudle help browser`.

## Faults

A fault prints `fault: message` to standard error and exits with code 2. Under
`caudle run` a second line names the function and shows the source line:

```
fault: list index 3 is out of range (length 3)
  at pick, line 2 of `caudle show pick`: return xs[i]
```

## Finding where time goes

In a program made by `caudle build`, each function keeps its name: a
profiler (`sample` on macOS, `perf` on Linux) shows `caudle_NAME_ID`, with
`::` written `__`, and a function with type parameters once for each
choice of types it is used with, as `caudle_NAME_ID_forN`. A function
written in place is counted under the
function that holds it or as `tn_l...`; the runtime's own work (maps,
lists, text, reference counts) shows as `tr_...`.

`caudle run --lines` says which lines: as the program ends (by returning,
by `exit`, or by a fault) it lists the
lines it was found on most often (it looks every millisecond) and the
lines that made the most blocks of memory, each as `show` prints it:

```
  time:
     41.3%         212  layout::place, line 9: let w: int = width(cells[i]) + gap
  blocks made (480311 in all):
     62.5%      300000  layout::place, line 12: push(out, Box { at: x, size: w })
```

It builds the program as `caudle build` does (which takes a second or so
first) and measures that, so the shares are close to those of the
program you would ship (noting which line it is on makes the measured
run slower, up to twice on code that is all short lines, so a share is
good to a few points in ten, and with fewer than a few hundred looks only
the top lines mean anything: give it more input); a development run is
some thirty times slower on tight loops, and not evenly. A line is charged for the built-ins it calls, for freeing
what it lets go of (`xs = []` pays for the old list; a `return` pays for
the variables the function still holds), and a function's own
lines for the time in it, not the line that called it. A block
is made for each list, map and text built, and for each enum
value with fields that is not all numbers. A struct or a tuple of up to
sixteen parts makes none while it is in a variable, a parameter or a
list: it is kept as its parts, and a list of them holds the parts of
every item side by side, so `rows[i].n` in a loop reads straight out of
the list, and `push(out, (k, v))` makes no block. It becomes a block
when it is put in a field of a struct, a map, an option or another tuple
(so does an enum value that is all numbers). A line that makes a block per item of a long loop
is where to look first. Copying such a struct that holds texts or lists
(`var a = rows[i]`, passing it on to be kept) takes hold of each of
those, which is quick but not free; the item of `for r in rows`, and a
`let` read out of a parameter or such an item (`let r = rows[i]` where
`rows` is a parameter), take hold of nothing, whatever they hold (a
text, a list, a struct). `run --interp --lines` measures the interpreter
instead, where every such value is a block.

A value held in two places is copied when one of them is changed. That is
what makes `let before = table` safe, and it is also the usual cause of a
program that is unexpectedly slow: a function that takes hold of a large
list or map (`let before = table`, `let ix = g.indexes[name]`, a struct
that keeps it in a field), then changes the original while the other name
is still needed, copies the whole of it, on every call. A name stops
holding its value after the last statement of its block that uses it, so
one that was only read from earlier costs nothing; what copies is a holder
used again after the change (or kept in a struct or a list). When any
amount worth noticing was copied, `run --lines` ends with the lines that
did it:

```
  items copied because a value about to be changed was held somewhere else too (1259400 in all):
    100.0%     1259400  graph::add, line 3: g.indexes[name].entries[key] = [id]
```

The line named is the change; the holder is above it. A holder that is
meant to last, such as a copy of the whole state kept for undo, makes
every later change copy each list and struct on the way to what it
changes, whole: keep what changed (the command, or the old item) rather
than the state, or keep a copy only every so often. (A map is the
exception: one of 128 entries or more that is held elsewhere is not
copied when it is changed. The changed map keeps its changes and shares
the rest, so a list of earlier states whose bulk is in maps costs far
less than whole copies: each change under a held copy copies the map's
own changes so far, which are folded into a whole map again when they
pass about three times the square root of its length. (So about the
square root of the map's size for each change, not nothing: for a long
history of small changes, a log of the changes is still less.) What such a map does copy, its own changes
when it is copied again and the whole when they are folded in, is counted
in the copy figures like any other; `CAUDLE_MAP_WHOLE=1` turns the
sharing off, to compare. A long list held elsewhere is still copied
whole: keep large collections that change under a snapshot in a map, or,
where order matters, in a `sorted::Map`.) Read what you need
from the holder before the change, or change first and read after. For
the total alone, run compiled code or a built program (not `run
--interp`) with `CAUDLE_COPY_STATS=1`:
`[copies] 600 values were copied ... 180000000 items in all (1440.0 MB)`.

`CAUDLE_RC_STATS=1` prints, as the program ends, how many blocks of memory
it made and how many were never freed (none, unless the tool has a bug);
`CAUDLE_RC_CHECK=1` also faults at any use of a block after it was freed.
A program made by `caudle build` has that check only if it was built with
`CAUDLE_RC_CHECK=1` set as well (`CAUDLE_RC_CHECK=1 caudle build -o prog`,
then `CAUDLE_RC_CHECK=1 ./prog`); built without, it runs some 10% faster
and says so if it is asked to check.
A program ended by `exit` or a fault frees nothing on its way out, so no
count is given for it.

## The more explicit stored names

`print`, `len`, `str`, `has`, `get`, `remove`, `keys`, `sort`, `order`, and the
operators on text and maps are short forms. `show --stored` names the exact
operation: `@print_int`, `@print_text`, `@print_bool`, `@list_len`,
`@text_len`, `@map_len`, `@int_to_text`, `@bool_to_text`, `@text_concat`,
`@text_eq`, `@text_cmp`, `@map_get`, `@map_set`, `@map_has`, `@map_get_or`,
`@map_remove`, `@map_keys`, `@sort_ints`, `@sort_texts`, `@order_ints`,
`@order_texts`, and for floats and bigs `@float_add`, `@big_mul`,
`@float_lt` and so on. You never need to write these.
