#!/usr/bin/env python3
"""usage: gen_ref.py ROOT [LANG]

After the reference developer (default: python) has closed every ticket,
writes what its program printed at each stage:

  ROOT/queue/ref/KK/JJ.out     example J, run by the program as it stood
                               when ticket K was closed (J <= K)
  ROOT/queue/hidden/JJ.in      a variant of example J with different numbers
  ROOT/queue/hidden/KK/JJ.out  the same, for the variants

The developers of the other languages are then shown ref/KK/KK.out with
ticket K, and can check earlier examples against ref/KK/. They never see
the variants, which are what the work is graded on.
"""
import os, re, subprocess, sys

root = sys.argv[1]
lang = sys.argv[2] if len(sys.argv) > 2 else "python"
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import base64, json, zlib
tickets = json.loads(zlib.decompress(base64.b64decode(open(os.path.join(root, "queue", "tickets.bin")).read())))

# Lines whose numbers are dates, rates, sizes or loop counts: left alone.
KEEP = ("date", "period", "holiday", "calendar", "repeat", "while", "if", "let", "print", "config", "currency", "taxclass",
        "customer set", "commission", "carrier", "product set", "debug", "job", "standing", "budget", "bin", "stock put",
        "carton", "route", "road", "year", "price break", "promo", "discount add", "kit", "count", "statement", "report",
        "audit", "find", "summarize", "help", "errors", "quote new", "transfer", "bill", "ledger", "echo", "search")


def variant(text):
    out = []
    block = 0
    for line in text.splitlines():
        s = line.strip()
        if s.startswith(("import csv", "template define")):
            block = 1
        elif block and s in (".", "end"):
            block = 0
        if block or s.startswith(KEEP) or s.startswith("#"):
            out.append(line)
            continue
        words = []
        for w in line.split(" "):
            if re.fullmatch(r"[1-9]\d{0,2}", w):
                w = str(int(w) + 1)
            elif re.fullmatch(r"\d+\.\d\d", w):
                w = "%.2f" % (float(w) + 0.10)
            words.append(w)
        out.append(" ".join(words))
    return "\n".join(out) + "\n"


def run(snap, script):
    try:
        r = subprocess.run([os.path.join(snap, "run")], input=script, capture_output=True, text=True, timeout=600, cwd=snap)
        return r.stdout
    except subprocess.TimeoutExpired:
        return "(timed out)\n"


hid = os.path.join(root, "queue", "hidden")
os.makedirs(hid, exist_ok=True)
for t in tickets:
    open(os.path.join(hid, "%02d.in" % t["n"]), "w").write(variant(t["example"]))
done = 0
for k in range(1, len(tickets) + 1):
    snap = os.path.join(root, "snap", lang, "%02d" % k)
    if not os.path.isdir(snap):
        break
    for kind, base in (("ref", None), ("hidden", hid)):
        d = os.path.join(root, "queue", kind, "%02d" % k)
        os.makedirs(d, exist_ok=True)
        for t in tickets[:k]:
            j = t["n"]
            target = os.path.join(d, "%02d.out" % j)
            if os.path.exists(target):
                continue
            script = t["example"] if base is None else open(os.path.join(base, "%02d.in" % j)).read()
            open(target, "w").write(run(snap, script))
    done = k
print("reference outputs for", done, "tickets")
