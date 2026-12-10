#!/usr/bin/env python3
"""usage: grade.py ROOT LANG [BUILD_COMMAND...]

Grades a developer's work against the reference, on the hidden variants.
For each ticket K the program as it stood when K was closed is run on the
variant of example K and compared with the reference at the same stage
("new work"), and on the variants of all earlier examples ("still works").
Prints one line per ticket and totals, and writes ROOT/grade-LANG.tsv.
"""
import os, subprocess, sys, json

root, lang = sys.argv[1], sys.argv[2]
state = json.load(open(os.path.join(root, "queue", lang + ".json")))
hid = os.path.join(root, "queue", "hidden")
rows = []
new_ok = old_ok = old_all = 0
k = 1
while os.path.isdir(os.path.join(root, "snap", lang, "%02d" % k)) and os.path.isdir(os.path.join(hid, "%02d" % k)):
    snap = os.path.join(root, "snap", lang, "%02d" % k)
    # Snapshots leave out the tool itself; a Caudle one needs it to run.
    if lang == "caudle" and not os.path.exists(os.path.join(snap, "caudle")):
        os.symlink(os.path.join(root, "caudle", "caudle"), os.path.join(snap, "caudle"))
    passed = []
    for j in range(1, k + 1):
        script = open(os.path.join(hid, "%02d.in" % j)).read()
        want = open(os.path.join(hid, "%02d" % k, "%02d.out" % j)).read()
        try:
            got = subprocess.run([os.path.join(snap, "run")], input=script, capture_output=True, text=True, timeout=900, cwd=snap).stdout
        except subprocess.TimeoutExpired:
            got = "(timed out)\n"
        passed.append(got == want)
    secs = state["closed"][str(k)] - state["started"][str(k)]
    new_ok += passed[-1]
    old_ok += sum(passed[:-1])
    old_all += k - 1
    rows.append((k, int(passed[-1]), sum(passed[:-1]), k - 1, round(secs), state["lines"].get(str(k), 0)))
    print("ticket %02d  new work %s  earlier %d/%d  %5ds  %6d lines" % (k, "pass" if passed[-1] else "FAIL", sum(passed[:-1]), k - 1, secs, rows[-1][5]))
    k += 1
with open(os.path.join(root, "grade-%s.tsv" % lang), "w") as f:
    f.write("ticket\tnew_work\tearlier_pass\tearlier_total\tseconds\tlines\n")
    for r in rows:
        f.write("\t".join(map(str, r)) + "\n")
n = len(rows)
if n:
    print("\n%s: %d tickets; new work passes %d/%d; earlier examples still passing %d/%d; %d seconds in all; %d lines" %
          (lang, n, new_ok, n, old_ok, old_all, sum(r[4] for r in rows), rows[-1][5]))
