#!/usr/bin/env python3
"""Runs random programs every way Caudle runs a program and compares.

    parity.py CAUDLE FIRST LAST [--jobs N] [--keep DIR] [--wasm]

For each seed from FIRST to LAST, gen.py writes a program (every third one
with tasks). It must be accepted, and then print the same, end with the same
exit code and fault with the same words when it is
  interpreted                   caudle run --interp --no-warm
  compiled a function at a time caudle run --no-warm
  half and half                 caudle run --mix 0, --mix 1
  built                         caudle build, then the program
and leave no block unfreed in any of them. With --wasm (which needs the
wasm32-unknown-unknown Rust target, a clang that targets wasm32, and node), a
program without tasks is also built for a page and called three times there: every
call must print what the others did. A seed that fails is kept under
DIR (default: a fuzz-failures directory beside the working directory's
temporary files) with the program and what each way printed.
"""
import concurrent.futures
import os
import shutil
import subprocess
import sys
import tempfile
import threading

HERE = os.path.dirname(os.path.abspath(__file__))
WAYS = [
    ("interp", ["run", "--interp", "--no-warm"]),
    ("compiled", ["run", "--no-warm", "--stats"]),
    # (Every other function interpreted, the rest compiled, both ways round:
    # calls cross between the two at every step.)
    ("mix0", ["run", "--mix", "0", "--stats"]),
    ("mix1", ["run", "--mix", "1", "--stats"]),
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


PAGE_TARGETS = {}


def page(caudle, db, work):
    """Builds `main` for a page and calls it three times under node."""
    app = os.path.join(work, "app")
    code, out, err = run([caudle, "--db", db, "build", "--wasm", app, "main"], work)
    if code != 0:
        return None, "the page build failed:\n" + (out + err)[-1500:]
    # (One target directory to a worker: only the program is linked anew.)
    target = PAGE_TARGETS.setdefault(threading.get_ident(), tempfile.mkdtemp(prefix="caudle-fuzz-page-"))
    crate = os.path.join(HERE, "wasm")
    code, out, err = run(["cargo", "build", "--release", "--quiet", "--target", "wasm32-unknown-unknown"], crate, {"CAUDLE_APP_DIR": app, "CARGO_TARGET_DIR": target}, limit=600)
    if code != 0:
        return None, "the page did not link:\n" + (out + err)[-1500:]
    module = os.path.join(work, "page.wasm")
    shutil.copy(os.path.join(target, "wasm32-unknown-unknown", "release", "caudle_fuzz_page.wasm"), module)
    return run(["node", os.path.join(crate, "run.mjs"), module], work), None


def one(caudle, seed, wasm=False):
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
    # (A run uses the compiled functions there are: `warm` makes them.)
    code, out, err = run([caudle, "--db", db, "warm", "--quiet"], work)
    if code != 0:
        return seed, work, "warm failed:\n" + (out + err)[-1500:]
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
        # Each way must be what it says: all compiled, or some of each.
        stats = [l for l in got[2].splitlines() if l.startswith("[caudle] ")]
        # (A run that ends in a fault prints no count.)
        if not stats and got[0] != 0:
            continue
        if name == "compiled" and not (stats and " 0 interpreted" in stats[-1]):
            return seed, work, f"the compiled run interpreted something: {stats[-1:]}"
        if name.startswith("mix") and not (stats and "[caudle] 0 compiled" not in stats[-1] and " 0 interpreted" not in stats[-1]):
            return seed, work, f"the {name} run was not a mix: {stats[-1:]}"
    if wasm and not kind:
        got, why = page(caudle, db, work)
        if why:
            return seed, work, why
        with open(os.path.join(work, "page.txt"), "w") as f:
            f.write(f"exit {got[0]}\n--- out\n{got[1]}--- err\n{got[2]}")
        if "a later call differs" in got[2]:
            return seed, work, "in a page, a later call differs from the first"
        results["page"] = seen(*got)
        # (A page frees a call's memory all at once: nothing to count.)
        results["page"]["leaks"] = ["0 never freed"]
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
    wasm = "--wasm" in args
    if wasm:
        args.remove("--wasm")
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
        for seed, work, verdict in pool.map(lambda s: one(caudle, s, wasm), range(first, last + 1)):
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
    for target in PAGE_TARGETS.values():
        shutil.rmtree(target, ignore_errors=True)
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
