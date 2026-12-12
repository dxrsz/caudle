# Caudle: changing many definitions at once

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

