#!/usr/bin/env python3
"""The parity lint: nothing in the language is left to one way of running.

    parity_lint.py CAUDLE [--write]

Two checks.

1. No message in the compiler or runtime refuses something in one way of
   running a program ("only in a built program", ...), except those listed
   in tests/parity.allow with their reason.

2. Every feature (kind of statement, kind of expression, operator on each
   kind of value, built-in, kind of definition: `caudle features --all`)
   is used by at least one program that tests/run.sh runs every way and
   compares (`load NAME` and `ways NAME`), except those listed in
   tests/parity.uncovered. A feature added to the language therefore fails
   this until a program in that corpus uses it. The list may only shrink:
   an entry that is now covered fails too, until it is removed (--write
   rewrites the list as it stands, for that).
"""
import os
import re
import subprocess
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
REFUSAL = re.compile(r'"[^"\n]*(only in a built|outside a built|only when built|only when interpreted|not when interpreted|cannot be interpreted|in a browser|in a page|from the browser|browser build)[^"\n]*"')


def listed(path):
    out = []
    if os.path.exists(path):
        for line in open(path):
            line = line.split("#")[0].strip()
            if line:
                out.append(line)
    return out


def refusals():
    allow = listed(os.path.join(ROOT, "tests", "parity.allow"))
    bad = []
    src = os.path.join(ROOT, "src")
    for dirpath, _, files in os.walk(src):
        for name in sorted(files):
            if not name.endswith((".rs", ".c", ".cdl")):
                continue
            path = os.path.join(dirpath, name)
            for n, line in enumerate(open(path, errors="replace"), 1):
                m = REFUSAL.search(line)
                if m and not any(a in line for a in allow):
                    bad.append(f"{os.path.relpath(path, ROOT)}:{n}: {m.group(0)[:150]}")
    return bad


def corpus():
    text = open(os.path.join(ROOT, "tests", "run.sh")).read()
    names = set(re.findall(r"^load ([a-z0-9_]+)$", text, re.M))
    names |= set(re.findall(r'^ways "\$PWD/tests/([a-z0-9_]+)\.out"', text, re.M))
    return sorted(n for n in names if os.path.exists(os.path.join(ROOT, "tests", n + ".cdl")))


def main():
    caudle = os.path.abspath(sys.argv[1])
    write = "--write" in sys.argv
    failed = False
    bad = refusals()
    if bad:
        failed = True
        print("refused in one way of running (make it work every way, or list it in tests/parity.allow with the reason):")
        for b in bad:
            print("  " + b)
    used = set()
    with tempfile.TemporaryDirectory() as work:
        db = os.path.join(work, "all.db")
        every = subprocess.run([caudle, "--db", db, "features", "--all"], stdout=subprocess.PIPE, check=True).stdout.decode().split()
        for name in corpus():
            db = os.path.join(work, name + ".db")
            p = subprocess.run([caudle, "--db", db, "put", os.path.join(ROOT, "tests", name + ".cdl")], stdout=subprocess.PIPE, stderr=subprocess.PIPE)
            if p.returncode != 0:
                print(f"tests/{name}.cdl was refused")
                failed = True
                continue
            p = subprocess.run([caudle, "--db", db, "features"], stdout=subprocess.PIPE, stderr=subprocess.PIPE)
            if p.returncode != 0:
                continue  # (no `main`: not a program that is run)
            used |= set(p.stdout.decode().split())
    unknown = sorted(used - set(every))
    if unknown:
        failed = True
        print("used by a program but not in `caudle features --all` (add it to features::all):")
        print("  " + " ".join(unknown))
    uncovered = [f for f in every if f not in used]
    path = os.path.join(ROOT, "tests", "parity.uncovered")
    if write:
        with open(path, "w") as f:
            f.write("# Features no program in the parity corpus uses yet (see tests/parity_lint.py).\n# This list may only shrink.\n")
            f.write("\n".join(uncovered) + "\n")
        print(f"wrote {len(uncovered)} uncovered features of {len(every)}")
        sys.exit(1 if bad or unknown else 0)
    known = set(listed(path))
    new = [f for f in uncovered if f not in known]
    stale = sorted(known - set(uncovered))
    if new:
        failed = True
        print("no program run every way uses these (add one to a tests/NAME.cdl that tests/run.sh loads):")
        print("  " + " ".join(new))
    if stale:
        failed = True
        print("listed in tests/parity.uncovered but now covered or gone (remove them):")
        print("  " + " ".join(stale))
    print(f"parity lint: {len(every)} features, {len(every) - len(uncovered)} used by the {len(corpus())} programs run every way, {len(uncovered)} listed as uncovered" + ("; FAILED" if failed else "; ok"))
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
