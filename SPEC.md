# Tern: language and tool reference

This is everything a model needs to write Tern. There are no source files. A
program is a set of definitions held in a database, and you change it by
submitting definitions to `tern put`.

## Working with the database

| Command | Effect |
|---|---|
| `tern ls [TEXT]` | One-line signatures of all definitions (or those whose name contains TEXT). |
| `tern show NAME...` | The stored text of definitions. `--all` for everything. |
| `tern put [FILE...]` | Add or replace the definitions in the given text (stdin without FILE). |
| `tern rm NAME...` | Remove definitions. Refused while anything else uses them. |
| `tern mv OLD NEW` | Rename a definition and every reference to it. |
| `tern deps NAME` / `tern users NAME` | What NAME relies on / what relies on NAME. |
| `tern run` | Run `fn main()`. |

Rules for `put`:

- A definition whose name already exists replaces the old one. Any other name is added.
- The write is checked before anything is stored. If any definition fails to
  check, **nothing is changed** and the errors are printed. Line numbers refer
  to the text you submitted.
- Changing a function's parameter or result types, or a struct's fields,
  changes its *interface*. Every stored definition that uses it is rechecked.
  If one no longer checks, the write is refused: submit the fixed users in the
  same `put`.
- Editing only a function's body never affects any other definition.

You may write the short forms below. The database stores an expanded form
(`tern show` prints it), and that form is also valid input.

## Definitions

```
// Comment lines directly above a definition are kept as its documentation.
struct Point { x: int, y: int }

fn manhattan(a: Point, b: Point) -> int {
  let dx = a.x - b.x
  let dy = a.y - b.y
  return abs_int(dx) + abs_int(dy)
}

fn abs_int(n: int) -> int {
  if n < 0 { return -n }
  return n
}

fn main() {
  print(manhattan(Point { x: 1, y: 2 }, Point { x: 4, y: 6 }))
}
```

- Function names and variable names start with a lowercase letter or `_`.
  Struct names start with a capital letter.
- Parameter types are required. Omit `-> type` when a function returns nothing.
- A function takes at most 8 parameters.
- A function that returns a value must end in `return` on every path.
- Definitions may refer to each other in any order and may be recursive.
- There are no global variables. Pass state as arguments.
- Comments inside a function body are accepted but not stored.

## Types

`int` (64-bit signed, wraps on overflow), `bool`, `text` (bytes), `list[T]`,
and struct names. There is no null, no floating point, and no user generics.

Lists and structs are references: assigning or passing one does not copy it,
and a change made through one name is visible through the others. Text cannot
be changed in place.

## Statements

One statement per line (or separate with `;`). A line may continue after a
binary operator, or anywhere inside `( )` or `[ ]`.

```
let x = 5                 // cannot be reassigned
var total = 0             // can be reassigned
let xs: list[int] = []    // an empty list needs its type from the context
total = total + x
xs[0] = 7                 // faults if the index is out of range
p.x = 3
if a < b { ... } else if a == b { ... } else { ... }
while cond { ... }
for i in 0..n { ... }     // i = 0, 1, ..., n - 1; the bounds are evaluated once
return value
break
continue
```

A name cannot be declared twice where the first is still visible (no
shadowing). Function parameters and loop variables cannot be reassigned.

## Expressions

- Literals: `42`, `true`, `false`, `"text"` with escapes `\n \t \" \\`.
- Arithmetic on ints: `+ - * / %`. Division truncates toward zero and the
  remainder takes the sign of the left operand. Dividing by zero is a fault.
- Comparison: `== !=` on two ints, two bools or two texts; `< <= > >=` on ints.
- Logic on bools: `&& || !`, short-circuit.
- `+` on two texts joins them. Convert other values first: `"n = " + str(n)`.
- Precedence, loosest first: `||`, `&&`, comparisons, `+ -`, `* / %`, unary `- !`.
- Operands and arguments are evaluated left to right.
- `xs[i]` (zero-based), `value.field`, `Name { field: value, ... }` (every
  field, any order), `[a, b, c]`.

## Built-in functions

| Call | Result |
|---|---|
| `print(x)` | Prints an int, bool or text and a line break. |
| `len(x)` | Number of items in a list, or bytes in a text. |
| `str(x)` | Text form of an int or bool. |
| `push(xs, v)` | Appends `v` to the list. |
| `pop(xs)` | Removes and returns the last item. Fault if empty. |
| `substr(t, from, to)` | Bytes `from` up to but not including `to`. Fault if out of range. |
| `ord(t, i)` | The byte at position `i` as an int. |
| `chr(n)` | A one-byte text, `n` from 0 to 255. |
| `parse_int(t)` | The int written in `t` (optional sign, then digits). Fault otherwise. |
| `input()` | Every line of standard input, as `list[text]`. |
| `fault(t)` | Stops the program with the message `t`. |

`print`, `len`, `str`, and `+ == !=` on text are short forms. The stored form
names the exact operation: `print_int`, `print_text`, `print_bool`,
`list_len`, `text_len`, `int_to_text`, `bool_to_text`, `text_concat`,
`text_eq`. Either spelling is accepted.

A fault prints `fault: message` to standard error and exits with code 2.
