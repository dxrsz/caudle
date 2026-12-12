#!/usr/bin/env python3
"""Runs random programs every way Caudle runs a program and compares.

    parity.py CAUDLE FIRST LAST [--jobs N] [--keep DIR]

For each seed from FIRST to LAST, gen.py writes a program (every third one
with tasks). It must be accepted, and then print the same, end with the same
exit code and fault with the same words when it is
  interpreted                   caudle run --interp --no-warm
  compiled a function at a time caudle run --no-warm
  half and half                 caudle run --mix 0, --mix 1
  built                         caudle build, then the program
and leave no block unfreed in any of them. A seed that fails is kept under
DIR (default: a fuzz-failures directory beside the working directory's
temporary files) with the program and what each way printed.
"""
import concurrent.futures
import os
import shutil
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
WAYS = [
    ("interp", ["run", "--interp", "--no-warm"]),
    ("compiled", ["run", "--no-warm"]),
    # (Every other function interpreted, the rest compiled, both ways round:
    # calls cross between the two at every step.)
    ("mix0", ["run", "--mix", "0"]),
    ("mix1", ["run", "--mix", "1"]),
    ("built", None),
]


def run(cmd, cwd, env=None, limit=120):
    full = dict(os.environ, CAUDLE_TIME_LIMIT="60", CAUDLE_RC_STATS="1", **(env or {}))
    try:
        p = subprocess.run(cmd, cwd=cwd, env=full, stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=limit)
        return p.returncode, p.stdout.decode("utf-8", "replace"), p.stderr.decode("utf-8", "replace")
    except subprocess.TimeoutExpired:
        return -9, "", "did not finish\n"


def seen(code, out, err):
    """What a run is compared by: its output, exit code, fault and leaks."""
    fault = [l for l in err.splitlines() if l.startswith("fault:")]
    # (How deep recursion may go differs between the ways; SPEC says so.)
    rc = [l.split("made, ")[-1] for l in err.splitlines() if l.startswith("[rc]")]
    return {"out": out, "code": code, "fault": fault[:1], "leaks": rc}


def one(caudle, seed):
    work = tempfile.mkdtemp(prefix=f"caudle-fuzz-{seed}-")
    src = os.path.join(work, "prog.cdl")
    kind = ["tasks"] if seed % 3 == 0 else []
    text = subprocess.run([sys.executable, os.path.join(HERE, "gen.py"), str(seed)] + kind, stdout=subprocess.PIPE, check=True).stdout
    with open(src, "wb") as f:
        f.write(text)
    db = os.path.join(work, "p.db")
    code, out, err = run([caudle, "--db", db, "put", src], work)
    if code != 0:
        return seed, work, "the program was refused:\n" + (out + err)[-1500:]
    results = {}
    for name, args in WAYS:
        if args is None:
            exe = os.path.join(work, "prog")
            code, out, err = run([caudle, "--db", db, "build", "-o", exe, "--quick"], work)
            if code != 0:
                return seed, work, "the build failed:\n" + (out + err)[-1500:]
            got = run([exe], work)
        else:
            got = run([caudle, "--db", db] + args, work)
        with open(os.path.join(work, name + ".txt"), "w") as f:
            f.write(f"exit {got[0]}\n--- out\n{got[1]}--- err\n{got[2]}")
        results[name] = seen(*got)
    first = results["interp"]
    for name, r in results.items():
        for what in ("out", "code", "fault"):
            if r[what] != first[what]:
                return seed, work, f"{name} differs from interp in {what}"
        if r["code"] == 0 and r["leaks"] not in (["0 never freed"],):
            return seed, work, f"{name} leaves blocks: {r['leaks']}"
    if first["code"] not in (0, 2):
        return seed, work, f"ended with exit code {first['code']}"
    shutil.rmtree(work, ignore_errors=True)
    return seed, None, "fault" if first["code"] == 2 else "ok"


def main():
    args = sys.argv[1:]
    jobs, keep = 2, None
    if "--jobs" in args:
        i = args.index("--jobs")
        jobs = int(args[i + 1])
        del args[i : i + 2]
    if "--keep" in args:
        i = args.index("--keep")
        keep = args[i + 1]
        del args[i : i + 2]
    caudle, first, last = os.path.abspath(args[0]), int(args[1]), int(args[2])
    bad, faults, n = [], 0, 0
    with concurrent.futures.ThreadPoolExecutor(jobs) as pool:
        for seed, work, verdict in pool.map(lambda s: one(caudle, s), range(first, last + 1)):
            n += 1
            if work is None:
                faults += verdict == "fault"
                continue
            where = work
            if keep:
                os.makedirs(keep, exist_ok=True)
                where = os.path.join(keep, f"seed-{seed}")
                shutil.rmtree(where, ignore_errors=True)
                shutil.move(work, where)
            bad.append(seed)
            print(f"FAIL seed {seed}: {verdict}\n  kept in {where}", flush=True)
    print(f"{n} programs, {n - len(bad)} the same every way ({faults} of them ending in a fault), {len(bad)} failed" + (f": seeds {bad}" if bad else ""))
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
