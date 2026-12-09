#!/usr/bin/env python3
"""Regression check: runs every examples/NN.in and compares with the
reference output (examples/NN.out) or, failing that, tests/golden/NN.out.

    tests/regress.py            compare all
    tests/regress.py save N...  record current output of examples N as golden
"""
import os, subprocess, sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
EX = os.path.join(ROOT, "examples")
GOLD = os.path.join(HERE, "golden")


def run(n):
    with open(os.path.join(EX, "%s.in" % n)) as f:
        return subprocess.run([os.path.join(ROOT, "run")], stdin=f, capture_output=True, text=True).stdout


def main():
    if sys.argv[1:2] == ["save"]:
        for n in sys.argv[2:]:
            n = "%02d" % int(n)
            open(os.path.join(GOLD, n + ".out"), "w").write(run(n))
        return
    bad = 0
    for f in sorted(os.listdir(EX)):
        if not f.endswith(".in"):
            continue
        n = f[:-3]
        ref = os.path.join(EX, n + ".out")
        if not os.path.exists(ref):
            ref = os.path.join(GOLD, n + ".out")
        if not os.path.exists(ref):
            print("%s: no reference" % n)
            continue
        if run(n) != open(ref).read():
            print("%s: DIFFERS" % n)
            bad += 1
    print("ok" if not bad else "%d differ" % bad)


main()
