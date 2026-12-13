#!/usr/bin/env python3
"""Where the time went in an agent's session.

    session_time.py TRANSCRIPT.jsonl [--dir WORKDIR] [--bucket MINUTES]

TRANSCRIPT is the agent's own record: one JSON object a line, each with a
time. From it:
  - each turn of the model: waiting and thinking (request sent to the end of
    its thinking), then writing (thinking done to the end of its tool call or
    answer), and the tokens it wrote;
  - each tool call: from the call to its result, by kind (the compiler's
    commands by their first word; shell; files read, written, edited).
With --dir, WORKDIR/timeline.txt and WORKDIR/errors.log (written by the `c`
wrapper: start, seconds, exit code, command) add what each compiler command
cost and what each refusal cost: the time from a command that failed to the
next of its kind that passed, by the first line of its message.

Nothing of what was thought or written is printed: only times, counts and
the names of commands and files.
"""
import collections
import datetime
import json
import os
import re
import sys


def when(s):
    return datetime.datetime.fromisoformat(s.replace("Z", "+00:00")).timestamp()


def load(path):
    rows = []
    for line in open(path, encoding="utf-8", errors="replace"):
        line = line.strip()
        if not line:
            continue
        try:
            o = json.loads(line)
        except ValueError:
            continue
        if "timestamp" in o:
            o["_t"] = when(o["timestamp"])
            rows.append(o)
    rows.sort(key=lambda o: o["_t"])
    return rows


TOOLS = ("put", "test", "run", "build", "warm", "show", "index", "find", "help", "check", "rm", "mv", "replace", "bundle", "watch", "clippy", "fmt")


def kind_of(name, inp):
    """A tool call's kind, and what it was about (a file, a command's first words)."""
    if name == "Bash":
        cmd = inp.get("command", "")
        m = re.search(r"(?:^|[\s;&|(])\./c\s+(?:--limit\s+\S+\s+)?(?:--db\s+\S+\s+)?(\w[\w-]*)", cmd)
        if m:
            word = m.group(1)
            return ("tool: " + word if word in TOOLS else "tool: other"), word
        if re.search(r"\bcurl\b", cmd) or re.search(r"\b(sh|bash)\s+\S*check\S*\.sh", cmd):
            return "shell: poking the server", ""
        return "shell: other", ""
    if name in ("Write", "Edit", "NotebookEdit"):
        f = os.path.basename(inp.get("file_path", ""))
        return ("write a file" if name == "Write" else "edit a file"), f
    if name == "Read":
        f = os.path.basename(inp.get("file_path", ""))
        return ("read the guide" if f.upper().startswith("SPEC") else "read a file"), f
    return "other: " + name, ""


def turns(rows):
    """The model's turns and the tool calls, in order."""
    sent = None          # when the request for the turn now running was sent
    turn = None
    out, calls, open_calls = [], [], {}
    for o in rows:
        t, kind = o["_t"], o.get("type")
        m = o.get("message") if isinstance(o.get("message"), dict) else {}
        content = m.get("content") if isinstance(m.get("content"), list) else []
        if kind == "api-request":
            sent = t
        elif kind == "assistant":
            mid = m.get("id")
            if turn is None or turn["id"] != mid:
                turn = {"id": mid, "sent": sent if sent is not None else t, "thought": None, "end": t, "tokens": 0, "calls": 0}
                out.append(turn)
            turn["end"] = t
            turn["tokens"] = max(turn["tokens"], (m.get("usage") or {}).get("output_tokens") or 0)
            for c in content:
                if not isinstance(c, dict):
                    continue
                if c.get("type") == "thinking":
                    turn["thought"] = t
                elif c.get("type") == "tool_use":
                    k, about = kind_of(c.get("name", ""), c.get("input") or {})
                    call = {"start": t, "end": None, "kind": k, "about": about, "name": c.get("name", "")}
                    open_calls[c.get("id")] = call
                    calls.append(call)
                    turn["calls"] += 1
        elif kind == "user":
            for c in content:
                if isinstance(c, dict) and c.get("type") == "tool_result" and c.get("tool_use_id") in open_calls:
                    open_calls.pop(c["tool_use_id"])["end"] = t
    return out, [c for c in calls if c["end"] is not None]


def clock(s):
    s = int(round(s))
    return f"{s // 60}:{s % 60:02d}"


def table(title, rows, total):
    print(f"\n{title}")
    width = max([len(r[0]) for r in rows] + [10])
    for name, secs, n, extra in rows:
        share = f"{100 * secs / total:4.1f}%" if total else ""
        print(f"  {name:<{width}}  {clock(secs):>7}  {share:>6}  {n:>4}x  {extra}")


def wrapper(dirpath):
    """The wrapper's log: (start, seconds, exit code, command), and each failure's first line."""
    log, why = [], {}
    path = os.path.join(dirpath, "timeline.txt")
    if os.path.exists(path):
        for line in open(path, encoding="utf-8", errors="replace"):
            p = line.rstrip("\n").split("\t")
            if len(p) >= 4:
                try:
                    log.append((float(p[0]), float(p[1]), int(p[2]), p[3]))
                except ValueError:
                    pass
    path = os.path.join(dirpath, "errors.log")
    if os.path.exists(path):
        at = None
        for line in open(path, encoding="utf-8", errors="replace"):
            if line.startswith("== "):
                try:
                    at = float(line[3:].split("\t")[0])
                except ValueError:
                    at = None
            elif at is not None and line.strip() and at not in why:
                why[at] = line.strip()
    return sorted(log), why


def word(cmd):
    for w in cmd.split():
        if w in TOOLS:
            return w
    return "other"


def shape(message):
    """A message with what is particular to one program taken out, so that like messages count together."""
    m = re.sub(r"`[^`]*`", "`…`", message)
    m = re.sub(r"\b(line|col|column) \d+", r"\1 N", m)
    m = re.sub(r"\d+", "N", m)
    return m[:110]


def main():
    args = sys.argv[1:]
    dirpath, bucket = None, 5.0
    if "--dir" in args:
        i = args.index("--dir")
        dirpath = args[i + 1]
        del args[i:i + 2]
    if "--bucket" in args:
        i = args.index("--bucket")
        bucket = float(args[i + 1])
        del args[i:i + 2]
    if len(args) != 1:
        sys.exit(__doc__)
    rows = load(args[0])
    ts, calls = turns(rows)
    if not ts:
        sys.exit("no turns of a model in that file")
    start, end = min(t["sent"] for t in ts), max([t["end"] for t in ts] + [c["end"] for c in calls])
    total = end - start
    thinking = sum((t["thought"] or t["sent"]) - t["sent"] for t in ts)
    writing = sum(t["end"] - (t["thought"] or t["sent"]) for t in ts)
    tooling = sum(c["end"] - c["start"] for c in calls)
    tokens = sum(t["tokens"] for t in ts)
    print(f"session {clock(total)}: {len(ts)} turns of the model, {len(calls)} tool calls, {tokens} tokens written")
    table("the whole", [
        ("model: waiting and thinking", thinking, len(ts), ""),
        ("model: writing calls and answers", writing, len(ts), f"{tokens / writing:.0f} tokens a second" if writing > 0 else ""),
        ("tools running", tooling, len(calls), ""),
        ("between (the harness)", max(total - thinking - writing - tooling, 0), 0, ""),
    ], total)

    by = collections.defaultdict(lambda: [0.0, 0])
    for c in calls:
        by[c["kind"]][0] += c["end"] - c["start"]
        by[c["kind"]][1] += 1
    table("tool calls, by kind (time running)", sorted(((k, v[0], v[1], "") for k, v in by.items()), key=lambda r: -r[1]), total)

    # What the model wrote its tokens on: each turn's writing time goes to what it called.
    spent = collections.defaultdict(lambda: [0.0, 0, 0])
    at = 0
    for t in ts:
        mine = [c for c in calls if t["sent"] <= c["start"] <= t["end"] + 0.5]
        label = mine[0]["kind"] if mine else "an answer, no call"
        if mine and mine[0]["kind"] in ("write a file", "edit a file"):
            label = f"{mine[0]['kind']}: {mine[0]['about']}"
        w = t["end"] - (t["thought"] or t["sent"])
        spent[label][0] += w
        spent[label][1] += 1
        spent[label][2] += t["tokens"]
    top = sorted(((k, v[0], v[1], f"{v[2]} tokens") for k, v in spent.items()), key=lambda r: -r[1])[:14]
    table("model writing time, by what the turn did (largest first)", top, total)

    print(f"\nover time ({bucket:g}-minute pieces): thinking / writing / tools, and what was touched")
    n = int(total // (bucket * 60)) + 1
    for b in range(n):
        lo, hi = start + b * bucket * 60, start + (b + 1) * bucket * 60
        inside = lambda a, z: max(0.0, min(z, hi) - max(a, lo))
        th = sum(inside(t["sent"], t["thought"] or t["sent"]) for t in ts)
        wr = sum(inside(t["thought"] or t["sent"], t["end"]) for t in ts)
        to = sum(inside(c["start"], c["end"]) for c in calls)
        files = collections.Counter(c["about"] for c in calls if lo <= c["start"] < hi and c["kind"] in ("write a file", "edit a file"))
        cmds = collections.Counter(c["about"] for c in calls if lo <= c["start"] < hi and c["kind"].startswith("tool: "))
        touched = ", ".join(f"{f}×{k}" if k > 1 else f for f, k in files.most_common(4))
        ran = " ".join(f"{w}×{k}" for w, k in cmds.most_common(4))
        print(f"  {clock(lo - start):>6}  {clock(th):>5} / {clock(wr):>5} / {clock(to):>5}   {touched}{'   [' + ran + ']' if ran else ''}")

    if dirpath:
        log, why = wrapper(dirpath)
        if not log:
            print(f"\nno timeline.txt in {dirpath}")
            return
        by = collections.defaultdict(lambda: [0.0, 0, 0])
        for t0, secs, code, cmd in log:
            w = word(cmd)
            by[w][0] += secs
            by[w][1] += 1
            by[w][2] += code != 0
        table("the compiler's commands (the wrapper's own times)", sorted(((k, v[0], v[1], f"{v[2]} failed" if v[2] else "") for k, v in by.items()), key=lambda r: -r[1]), total)
        # What a refusal cost: from the command that failed to the next of its kind that passed.
        cost = collections.defaultdict(lambda: [0.0, 0])
        i = 0
        while i < len(log):
            t0, secs, code, cmd = log[i]
            w = word(cmd)
            if code != 0 and w in ("put", "test", "check", "build", "clippy"):
                j = i + 1
                while j < len(log) and not (word(log[j][3]) == w and log[j][2] == 0):
                    j += 1
                if j < len(log):
                    key = f"{w}: {shape(why.get(t0, '(no message kept)'))}"
                    cost[key][0] += log[j][0] + log[j][1] - (t0 + secs)
                    cost[key][1] += 1
                    i = j
                    continue
            i += 1
        if cost:
            table("what refusals cost (failed command to the next that passed)", sorted(((k, v[0], v[1], "") for k, v in cost.items()), key=lambda r: -r[1])[:12], total)
        else:
            print("\nno command was refused and then passed")


if __name__ == "__main__":
    main()
