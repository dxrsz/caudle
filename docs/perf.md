# Caudle: finding where time and memory go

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

Work done inside `par_map` is charged to the line that calls `par_map`:
to see inside it, run with `CAUDLE_THREADS=1`. A program that starts
tasks is not measured this way: use a system profiler on the built
program (macOS `sample`, Linux `perf`), where each function shows as
`caudle_<name>_<id>`.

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

