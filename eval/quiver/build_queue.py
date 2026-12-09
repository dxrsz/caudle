#!/usr/bin/env python3
"""usage: build_queue.py ROOT  -> ROOT/queue/tickets.bin from tickets-*.txt,
kept in a form a developer will not read by accident."""
import base64, glob, json, os, re, sys, zlib

here = os.path.dirname(os.path.abspath(__file__))
text = "".join(open(f).read() for f in sorted(glob.glob(os.path.join(here, "tickets-*.txt"))))
out = []
for part in re.split(r"(?m)^=== ", text)[1:]:
    head, rest = part.split("\n", 1)
    n, title = head.split(" ", 1)
    body, example = rest.split("\n--- example\n")
    out.append({"n": int(n), "title": title.strip(), "body": body.strip() + "\n", "example": example.strip() + "\n"})
assert [t["n"] for t in out] == list(range(1, len(out) + 1)), "tickets must be numbered in order"
root = sys.argv[1]
os.makedirs(os.path.join(root, "queue"), exist_ok=True)
open(os.path.join(root, "queue", "tickets.bin"), "w").write(base64.b64encode(zlib.compress(json.dumps(out).encode())).decode())
print(len(out), "tickets")
