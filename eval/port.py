#!/usr/bin/env python3
"""port.py FILE.cdl: applies what the checker's messages spell out, until none are left.
`let x` that is changed becomes `var x`; a parameter that is changed becomes `mut`.
Prints what is left for a person."""
import re, subprocess, sys, tempfile, os
T = os.environ.get("CAUDLE", "caudle")
path = sys.argv[1]
for rounds in range(200):
    db = tempfile.mkdtemp()
    out = subprocess.run([T, "--db", db, "put", path], capture_output=True, text=True)
    errs = [l for l in (out.stdout + out.stderr).split("\n") if l.startswith("error")]
    lines = open(path).read().split("\n")
    changed = 0
    for e in errs:
        m = re.search(r"line (\d+): `(\w+)` was declared with `let`", e)
        if m:
            n, x = int(m.group(1)), m.group(2)
            for i in range(n - 1, -1, -1):
                new = re.sub(r"\blet(\s+(?:\([^)]*\b%s\b[^)]*\)|%s\b))" % (x, x), r"var\1", lines[i], count=1)
                if new != lines[i]:
                    lines[i] = new; changed += 1; break
                if re.match(r"\s*(fn|test)\s", lines[i]): break
            continue
        m = re.search(r"line (\d+): `(\w+)` is a parameter", e)
        if m:
            n, x = int(m.group(1)), m.group(2)
            for i in range(n - 1, -1, -1):
                if re.match(r"\s*fn\s", lines[i]):
                    new = re.sub(r"(?<!mut )\b%s\s*:" % x, "mut %s:" % x, lines[i], count=1)
                    if new != lines[i]:
                        lines[i] = new; changed += 1
                    break
    if not changed:
        for e in errs: print(e)
        print("%s: %d rounds, %d left" % (path, rounds, len(errs)))
        break
    open(path, "w").write("\n".join(lines))
