"""Command-line driver: statements on stdin, one per line; results on stdout."""

import io
import sys

from .session import Session


def main():
    session = Session()
    stdin = io.TextIOWrapper(sys.stdin.buffer, encoding="utf-8", errors="replace", newline=None)
    out = io.TextIOWrapper(sys.stdout.buffer, encoding="utf-8", newline="\n")
    for line in stdin:
        line = line.rstrip("\n")
        for text in session.feed(line):
            out.write(text + "\n")
    for text in session.close():
        out.write(text + "\n")
    out.flush()
