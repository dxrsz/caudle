# What this is

Caudle is a new programming language and tool. You are one of several engineers
each building a moderately complex application in it, in order to **find
problems with the language and the tool before other people do**. The
application matters less than what you learn building it.

Your folder holds `caudle` (the tool) and `SPEC.md` (the complete reference).
Work only inside your folder. Do not read Caudle's source code, and do not look
in other folders, unless your brief below names a path you may use. You may
use the network only where your brief says so.

## How to work

1. Read SPEC.md fully. It is the only description of the language you get.
2. Build the application in a database at `./app.db` (`./caudle --db app.db ...`).
   Build it the way a real project grows: in several stages, with `put` of a
   few definitions at a time, changing earlier definitions as needs change
   (including changing signatures and struct fields that other definitions
   use), renaming with `mv`, removing with `rm`. Do not write it all in one
   file and `put` it once.
3. Test it properly. Write your own checks; where it makes sense, compare
   against a quick reference you write in Python. Run it every way the tool
   offers that applies: `run --interp --no-warm` (interpreted), `warm` then
   `run --no-warm` (compiled), `build -o FILE` then the executable (release).
   **Any difference between those is a bug in Caudle: report it.**
4. When something goes wrong, work out whether it is your mistake or Caudle's.
   If it might be Caudle's, reduce it to the smallest program or command
   sequence that shows it, and keep that as a file under `./repro/`.
5. Do not work around a suspected Caudle bug silently. Record it first, then
   work around it if you need to keep going.

## What to hand back

Write `ISSUES.md` in your folder:

- **Bugs**: each with a one-line summary, severity (wrong result / crash /
  data loss / confusing but correct), the exact commands or program that show
  it (or the file under `./repro/`), what happened, and what you expected.
  Only list things you reproduced. Say plainly if you are unsure it is a bug.
- **Spec problems**: places SPEC.md is wrong, contradicts the tool, or left
  you guessing. Quote the sentence.
- **Friction**: things that are not bugs but cost you time, with how much.
- **What you built**: size, what works, what you verified and how, and
  anything you did not finish.

Then reply with a short summary: the bugs you are confident in (worst first),
and how far the application got. If you found no bugs, say so; do not pad the
list.
