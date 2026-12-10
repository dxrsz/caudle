#!/usr/bin/env python3
"""The larger version of gen.py: the same kind of pricing system at about ten
times the size, organised in scopes (Caudle) and modules (Rust).

usage: gen_large.py OUT [RULES_PER_FAMILY] [SEED]

Twelve families of rules. Each family has three helpers of its own, which
differ in shape from family to family, and its rules call those as well as
the shared helpers. In Caudle a rule is a scope, `rules::retail::r017`, holding
`base`, `discount`, `charge`, `total`, `valid` and `line`; in Rust it is the
module `rules::retail::r017` with the same functions.

The change is the one in gen.py: an order gains a rounding mode that every
percentage must respect. Here a percentage is not always worked out by the
shared `percent`: some families do the arithmetic themselves, so finding
every place is part of the job.
"""
import os, random, re, sys

out = sys.argv[1]
PER = int(sys.argv[2]) if len(sys.argv) > 2 else 50
rng = random.Random(int(sys.argv[3]) if len(sys.argv) > 3 else 11)
FAMILIES = ["retail", "wholesale", "export", "online", "outlet", "contract", "seasonal", "clearance", "partner", "staff", "bulk", "premium"]
r = rng.randrange


def family(f, name):
    markup = rng.choice([
        ("pct", "percent(total, pct{m})"),
        ("inline", "total * pct / 100"),
        ("pct", "percent(total, pct{m}) + percent(total, 1{m})"),
        ("flat", f"clamp(pct * {r(20, 400)}, 0, total)"),
    ])
    surcharge = rng.choice([
        ("pct", f"fee_of(total, {r(10, 300)}, tier + {r(1, 4)}{{m}})"),
        ("pct", f"bulk_rate(total, {r(2000, 60000)}, {r(1, 5)}, {r(6, 15)}{{m}})"),
        ("flat", f"tier * {r(10, 90)} + {r(5, 200)}"),
        ("inline", f"total * (tier + {r(1, 5)}) / 100 + {r(1, 50)}", ),
    ])
    return dict(name=name, markup=markup, surcharge=surcharge, cap=r(2000, 200000), rules=[rule(f * PER + j) for j in range(PER)])


def rule(k):
    a, b, c = sorted([r(1, 10), r(10, 25), r(25, 40)])
    base = rng.choice([
        ([], f"qty * price + {r(5, 400)}"),
        ([], f"qty * (price - {r(1, 40)})"),
        (["gross = qty * price"], f"gross - bulk_break(qty, {r(5, 30)}, {r(10, 200)})"),
        (["gross = qty * price", f"extra = clamp(qty - {r(3, 12)}, 0, {r(20, 60)})"], f"gross + extra * {r(2, 30)}"),
    ])
    disc = rng.choice([
        ([], f"percent(total, tier_rate(tier, {a}, {b}, {c}){{m}})"),
        ([], f"cap(markup(total, tier_rate(tier, {a}, {b}, {c}){{fm}}))"),
        ([f"first = percent(total, {a}{{m}})", f"rest = markup(total - first, tier * {r(1, 6)}{{fm}})"], "first + rest"),
        ([], f"clamp(tier * {r(10, 300)}, 0, total)"),
        ([], f"cap(surcharge(total, tier{{fs}}) / 2)"),
    ])
    charge = rng.choice([
        ([], f"fee_of(total, {r(0, 500)}, {r(1, 9)}{{m}})"),
        ([], f"{r(50, 900)}"),
        ([], f"clamp(markup(total, {r(1, 5)}{{fm}}), {r(10, 90)}, {r(1000, 9000)})"),
        ([], f"clamp(total / {r(150, 400)}, {r(5, 50)}, {r(500, 5000)})"),
        ([], f"surcharge(total, 1{{fs}})"),
    ])
    return dict(k=k, p=f"r{k:03d}", base=base, disc=disc, charge=charge, step=rng.choice([1, 5, 10, 25]), maxq=r(50, 5000), tag=f"R{k:03d}" + rng.choice(["", "X", "Q"]))


fams = [family(f, n) for f, n in enumerate(FAMILIES)]
N = len(fams) * PER
TY = {"caudle": {"int": "int", "bool": "bool", "Order": "Order"}, "rust": {"int": "i64", "bool": "bool", "Order": "&Order"}}


def fn(lang, name, params, lets, result, ret="int", pyname=None, mangle=lambda s: s):
    if lang == "py":
        fix = lambda s: mangle(s).replace("/", "//")
        body = "".join(f"    {fix(l)}\n" for l in lets) + f"    return {fix(result)}\n"
        return f"def {pyname or name}({', '.join(n for n, _ in params)}):\n{body}\n"
    ps = ", ".join(f"{n}: {TY[lang][t]}" for n, t in params)
    if lang == "caudle":
        return f"fn {name}({ps}) -> {TY[lang][ret]} {{\n" + "".join(f"  let {l}\n" for l in lets) + f"  return {result}\n}}\n\n"
    return f"pub fn {name}({ps}) -> {TY[lang][ret]} {{\n" + "".join(f"    let {l};\n" for l in lets) + f"    {result}\n}}\n\n"


def mode_of(after, kind):
    return ", mode" if after and kind != "flat" else ""


def family_fns(lang, F, after):
    mg = lambda s: re.sub(r"\b(markup|surcharge|cap)\(", lambda x: f"{F['name']}_{x.group(1)}(", s)
    s = ""
    for name, params in (("markup", [("total", "int"), ("pct", "int")]), ("surcharge", [("total", "int"), ("tier", "int")])):
        kind, body = F[name][0], F[name][1]
        uses = after and kind != "flat"
        if kind == "inline" and after:
            # The same arithmetic, rounded by the mode.
            head, tail = body.split(" / 100")
            body = f"({head} + mode_bump(mode)) / 100{tail}"
        s += fn(lang, name, params + ([("mode", "int")] if uses else []), [], body.format(m=", mode" if after else ""), pyname=f"{F['name']}_{name}", mangle=mg)
    s += fn(lang, "cap", [("x", "int")], [], f"clamp(x, 0, {F['cap']})", pyname=f"{F['name']}_cap", mangle=mg)
    return s


def rule_fns(lang, F, R, after):
    P = f"{F['name']}_{R['p']}_"
    def mg(s):
        s = re.sub(r"\b(markup|surcharge|cap)\(", lambda x: f"{F['name']}_{x.group(1)}(", s)
        return re.sub(r"\b(base|discount|charge|total|valid)\(", lambda x: P + x.group(1) + "(", s)
    marks = dict(m=", mode" if after else "", fm=mode_of(after, F["markup"][0]), fs=mode_of(after, F["surcharge"][0]))
    s = fn(lang, "base", [("qty", "int"), ("price", "int")], *R["base"], pyname=P + "base", mangle=mg)
    passes = {}
    for name, key, params in (("discount", "disc", [("total", "int"), ("tier", "int")]), ("charge", "charge", [("total", "int")])):
        lets = [l.format(**marks) for l in R[key][0]]
        res = R[key][1].format(**marks)
        uses = ", mode" in res or any(", mode" in l for l in lets)
        passes[name] = ", o.rounding" if uses else ""
        s += fn(lang, name, params + ([("mode", "int")] if uses else []), lets, res, pyname=P + name, mangle=mg)
    s += fn(lang, "total", [("o", "Order")],
            ["start = base(o.qty, o.price)", f"net = clamp(start - discount(start, o.tier{passes['discount']}), 0, start)"],
            f"round_to(net + charge(net{passes['charge']}), {R['step']})", pyname=P + "total", mangle=mg)
    s += fn(lang, "valid", [("o", "Order")], [], f"clamp(o.qty, 1, {R['maxq']}) == o.qty", ret="bool", pyname=P + "valid", mangle=mg)
    if lang == "caudle":
        s += f'fn line(o: Order) -> text {{\n  return tag("{R["tag"]}", o.code) + " " + money(total(o))\n}}\n\n'
    elif lang == "rust":
        s += f'pub fn line(o: &Order) -> String {{\n    format!("{{}} {{}}", tag("{R["tag"]}", o.code), money(total(o)))\n}}\n\n'
    else:
        s += f'def {P}line(o):\n    return tag("{R["tag"]}", o.code) + " " + money({P}total(o))\n\n'
    return s


WHAT = (("total", "int", "0"), ("valid", "bool", "false"), ("line", "text", '""'))
RT = {"int": "i64", "bool": "bool", "text": "String"}
RD = {"0": "0", "false": "false", '""': "String::new()"}
PD = {"0": "0", "false": "False", '""': '""'}


def family_dispatch(lang, F):
    s = ""
    for what, ret, default in WHAT:
        if lang == "caudle":
            s += f"fn {what}_for(o: Order) -> {ret} {{\n" + "".join(f"  if o.rule == {R['k']} {{ return {R['p']}::{what}(o) }}\n" for R in F["rules"]) + f"  return {default}\n}}\n\n"
        elif lang == "rust":
            s += f"pub fn {what}_for(o: &Order) -> {RT[ret]} {{\n    match o.rule {{\n" + "".join(f"        {R['k']} => {R['p']}::{what}(o),\n" for R in F["rules"]) + f"        _ => {RD[default]},\n    }}\n}}\n\n"
        else:
            s += f"def {F['name']}_{what}_for(o):\n" + "".join(f"    if o.rule == {R['k']}:\n        return {F['name']}_{R['p']}_{what}(o)\n" for R in F["rules"]) + f"    return {PD[default]}\n\n"
    return s


def top_dispatch(lang):
    s = ""
    for what, ret, default in WHAT:
        if lang == "caudle":
            s += f"fn {what}_for(o: Order) -> {ret} {{\n  let family = o.rule / {PER}\n" + "".join(f"  if family == {i} {{ return rules::{F['name']}::{what}_for(o) }}\n" for i, F in enumerate(fams)) + f"  return {default}\n}}\n\n"
        elif lang == "rust":
            s += f"pub fn {what}_for(o: &Order) -> {RT[ret]} {{\n    match o.rule / {PER} {{\n" + "".join(f"        {i} => rules::{F['name']}::{what}_for(o),\n" for i, F in enumerate(fams)) + f"        _ => {RD[default]},\n    }}\n}}\n\n"
        else:
            s += f"def {what}_for(o):\n    family = o.rule // {PER}\n" + "".join(f"    if family == {i}:\n        return {F['name']}_{what}_for(o)\n" for i, F in enumerate(fams)) + f"    return {PD[default]}\n\n"
    return s


# The shared helpers and the program around them are gen.py's, with `fee`
# called `fee_of` so that a rule's own functions can have plain names.
import importlib.util
spec = importlib.util.spec_from_file_location("small", os.path.join(os.path.dirname(os.path.abspath(__file__)), "gen.py"))
sys.argv = [sys.argv[0], os.path.join(out, ".small"), "1", "1"]
small = importlib.util.module_from_spec(spec)
spec.loader.exec_module(small)


def main(lang, after):
    return small.main(lang, after).replace("ok_for", "valid_for")


def helpers(lang, after):
    fill = small.BUMP if after else small.NONE
    text = small.HAND[lang] % fill + "".join(small.fn(lang, *f) for f in small.shared(after))
    return re.sub(r"\bfee\(", "fee_of(", text)


def write(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    open(path, "w").write(text)


def emit(dir, after):
    # Caudle: one file of definitions, placed in scopes.
    t = helpers("caudle", after) + top_dispatch("caudle") + main("caudle", after)
    for F in fams:
        t += f"\nscope rules::{F['name']}\n\n" + family_fns("caudle", F, after) + family_dispatch("caudle", F)
        for R in F["rules"]:
            t += f"scope rules::{F['name']}::{R['p']}\n\n" + rule_fns("caudle", F, R, after)
    write(f"{dir}/system.cdl", t)
    # Python: one flat file.
    p = "import sys\n\n\n" + helpers("py", after)
    for F in fams:
        p += family_fns("py", F, after) + "".join(rule_fns("py", F, R, after) for R in F["rules"]) + family_dispatch("py", F)
    write(f"{dir}/ref.py", p + top_dispatch("py") + main("py", after))
    # Rust: a module per family and, inside it, one per rule.
    write(f"{dir}/rust/Cargo.toml", '[package]\nname = "pricing"\nversion = "0.1.0"\nedition = "2021"\n\n[profile.dev]\nopt-level = 0\ndebug = false\n')
    write(f"{dir}/rust/src/shared.rs", helpers("rust", after))
    write(f"{dir}/rust/src/rules/mod.rs", "".join(f"pub mod {F['name']};\n" for F in fams))
    for F in fams:
        mods = "".join(f"pub mod {R['p']};\n" for R in F["rules"])
        write(f"{dir}/rust/src/rules/{F['name']}/mod.rs", "use crate::shared::*;\n\n" + mods + "\n" + family_fns("rust", F, after) + family_dispatch("rust", F))
        for R in F["rules"]:
            write(f"{dir}/rust/src/rules/{F['name']}/{R['p']}.rs", "use super::*;\n\n" + rule_fns("rust", F, R, after))
    write(f"{dir}/rust/src/main.rs", "mod rules;\nmod shared;\n\nuse shared::*;\nuse std::io::Read;\n\n" + top_dispatch("rust") + main("rust", after))


emit(f"{out}/before", False)
emit(f"{out}/after", True)


def case(lines, after, seed):
    g = random.Random(seed)
    rows = []
    for _ in range(lines):
        F = g.choice(fams)
        R = g.choice(F["rules"])
        qty = g.choice([0, R["maxq"] + 1]) if g.random() < 0.05 else g.randrange(1, min(R["maxq"], 400) + 1)
        row = [R["k"] if g.random() > 0.02 else N + 3, qty, g.randrange(100, 20000), g.randrange(0, 4), g.randrange(0, 10000)]
        if after:
            row.append(g.randrange(0, 3))
        rows.append(" ".join(map(str, row)))
    return "\n".join(rows) + "\n"


for i in range(12):
    write(f"{out}/tests/{i:02d}.in", case(3000, True, 2000 + i))
write(f"{out}/sample.in", case(300, True, 199))
write(f"{out}/old.in", case(3000, False, 198))
