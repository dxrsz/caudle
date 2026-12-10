#!/usr/bin/env python3
"""Generates the same pricing system three times over: as Caudle definitions,
as a Rust crate, and as a Python reference. Then generates it again with one
wide change already made (the answer), and hidden tests from that.

usage: gen.py OUT [RULES] [SEED]

OUT/before/  what a model is given:  system.cdl, rust/, ref.py
OUT/after/   the change made by the generator, used to check the task is fair
OUT/tests/   NN.in and NN.out, in the format after the change
OUT/sample.in, OUT/sample.out   one case the model may see

The system: RULES pricing rules, each a handful of small functions over a set
of shared helpers, and a program that prices orders read from standard input.
Rules differ in shape, so that the change is not one textual substitution.

The change: an order gains a rounding mode, and every percentage worked out
while pricing it must round that way. `percent` is called by other shared
helpers and by most rules, some of them twice, some not at all.
"""
import os, random, sys

out = sys.argv[1]
N = int(sys.argv[2]) if len(sys.argv) > 2 else 60
rng = random.Random(int(sys.argv[3]) if len(sys.argv) > 3 else 7)


def rule(k):
    """Bodies as (lets, result) with expressions that read the same in all
    three languages. `{m}` is where the rounding mode goes after the change
    (", mode" or ", o.rounding"), and is empty before it."""
    r = rng.randrange
    p = f"r{k:02d}"
    base = rng.choice([
        ([], f"qty * price + {r(5, 400)}"),
        ([], f"qty * (price - {r(1, 40)})"),
        ([f"gross = qty * price"], f"gross - bulk_break(qty, {r(5, 30)}, {r(10, 200)})"),
        ([f"gross = qty * price", f"extra = clamp(qty - {r(3, 12)}, 0, {r(20, 60)})"], f"gross + extra * {r(2, 30)}"),
    ])
    a, b, c = sorted([r(1, 10), r(10, 25), r(25, 40)])
    disc = rng.choice([
        ("pct", [], f"percent(total, tier_rate(tier, {a}, {b}, {c}){{m}})"),
        ("pct", [f"rate = tier_rate(tier, {a}, {b}, {c})"], f"clamp(percent(total, rate{{m}}), 0, {r(500, 90000)})"),
        ("pct", [f"first = percent(total, {a}{{m}})", f"rest = percent(total - first, tier * {r(1, 6)}{{m}})"], "first + rest"),
        ("flat", [], f"clamp(tier * {r(10, 300)}, 0, total)"),
        ("pct", [f"cut = bulk_rate(total, {r(1000, 50000)}, {a}, {b}{{m}})"], f"cut + tier * {r(1, 9)}"),
    ])
    fee = rng.choice([
        ("pct", [], f"fee(total, {r(0, 500)}, {r(1, 9)}{{m}})"),
        ("flat", [], f"{r(50, 900)}"),
        ("pct", [f"part = percent(total, {r(1, 5)}{{m}})"], f"clamp(part, {r(10, 90)}, {r(1000, 9000)})"),
        ("flat", [], f"clamp(total / {r(50, 400)}, {r(5, 50)}, {r(500, 5000)})"),
    ])
    return dict(k=k, p=p, base=base, disc=disc, fee=fee, step=rng.choice([1, 5, 10, 25]), maxq=r(50, 5000), tagp=p.upper() + rng.choice(["", "X", "Q"]))


rules = [rule(k) for k in range(N)]

# Shared helpers: (name, params, lets, result, uses_mode). `percent` is the
# one whose behaviour changes; `fee` and `bulk_rate` call it.
def shared(after):
    m = ", mode" if after else ""
    pm = [("mode", "int")] if after else []
    if after:
        percent = ("percent", [("total", "int"), ("p", "int"), ("mode", "int")],
                   ["scaled = total * p", "bump = mode_bump(mode)"], "(scaled + bump) / 100")
    else:
        percent = ("percent", [("total", "int"), ("p", "int")], [], "total * p / 100")
    fns = [
        percent,
        ("round_to", [("x", "int"), ("step", "int")], [], "x / step * step"),
        ("fee", [("total", "int"), ("flat", "int"), ("pct", "int")] + pm, [], f"flat + percent(total, pct{m})"),
        ("bulk_rate", [("total", "int"), ("line", "int"), ("low", "int"), ("high", "int")] + pm,
         ["over = clamp(total - line, 0, total)"], f"percent(total - over, low{m}) + percent(over, high{m})"),
    ]
    return fns


LANGS = ("caudle", "rust", "py")


def fn(lang, name, params, lets, result, ret="int"):
    ty = {"caudle": {"int": "int", "bool": "bool", "Order": "Order"}, "rust": {"int": "i64", "bool": "bool", "Order": "&Order"}}
    if lang == "py":
        result = result.replace("/", "//")
        lets = [l.replace("/", "//") for l in lets]
        body = "".join(f"    {l}\n" for l in lets) + f"    return {result}\n"
        return f"def {name}({', '.join(n for n, _ in params)}):\n{body}\n"
    ps = ", ".join(f"{n}: {ty[lang][t]}" for n, t in params)
    if lang == "caudle":
        body = "".join(f"  let {l}\n" for l in lets) + f"  return {result}\n"
        return f"fn {name}({ps}) -> {ty[lang][ret]} {{\n{body}}}\n\n"
    body = "".join(f"    let {l};\n" for l in lets) + f"    {result}\n"
    return f"pub fn {name}({ps}) -> {ty[lang][ret]} {{\n{body}}}\n\n"


# The helpers that need a branch are written out per language.
HAND = {
    "caudle": '''struct Order { rule: int, qty: int, price: int, tier: int, code: int%(field_t)s }

fn clamp(x: int, lo: int, hi: int) -> int {
  if x < lo { return lo }
  if x > hi { return hi }
  return x
}

fn tier_rate(tier: int, a: int, b: int, c: int) -> int {
  if tier <= 0 { return a }
  if tier == 1 { return b }
  return c
}

fn bulk_break(qty: int, threshold: int, off: int) -> int {
  if qty >= threshold { return off }
  return 0
}

fn tag(prefix: text, code: int) -> text {
  return prefix + "-" + pad_left(str(code), 4, "0")
}

fn money(cents: int) -> text {
  return str(cents / 100) + "." + pad_left(str(cents %% 100), 2, "0")
}

%(bump_t)s''',
    "rust": '''pub struct Order {
    pub rule: i64,
    pub qty: i64,
    pub price: i64,
    pub tier: i64,
    pub code: i64,%(field_r)s
}

pub fn clamp(x: i64, lo: i64, hi: i64) -> i64 {
    if x < lo {
        return lo;
    }
    if x > hi {
        return hi;
    }
    x
}

pub fn tier_rate(tier: i64, a: i64, b: i64, c: i64) -> i64 {
    if tier <= 0 {
        return a;
    }
    if tier == 1 {
        return b;
    }
    c
}

pub fn bulk_break(qty: i64, threshold: i64, off: i64) -> i64 {
    if qty >= threshold {
        return off;
    }
    0
}

pub fn tag(prefix: &str, code: i64) -> String {
    format!("{prefix}-{code:04}")
}

pub fn money(cents: i64) -> String {
    format!("{}.{:02}", cents / 100, cents %% 100)
}

%(bump_r)s''',
    "py": '''class Order:
    def __init__(self, rule, qty, price, tier, code%(field_p)s):
        self.rule, self.qty, self.price, self.tier, self.code = rule, qty, price, tier, code%(field_p2)s


def clamp(x, lo, hi):
    return lo if x < lo else hi if x > hi else x


def tier_rate(tier, a, b, c):
    return a if tier <= 0 else b if tier == 1 else c


def bulk_break(qty, threshold, off):
    return off if qty >= threshold else 0


def tag(prefix, code):
    return "%%s-%%04d" %% (prefix, code)


def money(cents):
    return "%%d.%%02d" %% (cents // 100, cents %% 100)


%(bump_p)s''',
}
BUMP = dict(
    bump_t='fn mode_bump(mode: int) -> int {\n  if mode == 1 { return 50 }\n  if mode == 2 { return 99 }\n  return 0\n}\n\n',
    bump_r='pub fn mode_bump(mode: i64) -> i64 {\n    match mode {\n        1 => 50,\n        2 => 99,\n        _ => 0,\n    }\n}\n\n',
    bump_p='def mode_bump(mode):\n    return 50 if mode == 1 else 99 if mode == 2 else 0\n\n\n',
    field_t=", rounding: int", field_r="\n    pub rounding: i64,", field_p=", rounding", field_p2="\n        self.rounding = rounding",
)
NONE = {k: "" for k in BUMP}


def rule_fns(lang, R, after):
    p, m, mo = R["p"], (", mode" if after else ""), (", o.rounding" if after else "")
    s = ""
    lets, res = R["base"]
    s += fn(lang, f"{p}_base", [("qty", "int"), ("price", "int")], lets, res)
    for part in ("disc", "fee"):
        kind, lets, res = R[part]
        uses = after and kind == "pct"
        ps = [("total", "int")] + ([("tier", "int")] if part == "disc" else []) + ([("mode", "int")] if uses else [])
        name = f"{p}_discount" if part == "disc" else f"{p}_fee"
        s += fn(lang, name, ps, [l.format(m=m) for l in lets], res.format(m=m))
    dm = mo if R["disc"][0] == "pct" else ""
    fm = mo if R["fee"][0] == "pct" else ""
    s += fn(lang, f"{p}_total", [("o", "Order")],
            [f"base = {p}_base(o.qty, o.price)", f"net = clamp(base - {p}_discount(base, o.tier{dm}), 0, base)"],
            f"round_to(net + {p}_fee(net{fm}), {R['step']})")
    s += fn(lang, f"{p}_ok", [("o", "Order")], [], f"clamp(o.qty, 1, {R['maxq']}) == o.qty", ret="bool")
    if lang == "caudle":
        s += f'fn {p}_line(o: Order) -> text {{\n  return tag("{R["tagp"]}", o.code) + " " + money({p}_total(o))\n}}\n\n'
    elif lang == "rust":
        s += f'pub fn {p}_line(o: &Order) -> String {{\n    format!("{{}} {{}}", tag("{R["tagp"]}", o.code), money({p}_total(o)))\n}}\n\n'
    else:
        s += f'def {p}_line(o):\n    return tag("{R["tagp"]}", o.code) + " " + money({p}_total(o))\n\n'
    return s


def dispatch(lang, what, ret, default):
    if lang == "caudle":
        t = {"int": "int", "bool": "bool", "text": "text"}[ret]
        s = f"fn {what}_for(o: Order) -> {t} {{\n"
        for R in rules:
            s += f"  if o.rule == {R['k']} {{ return {R['p']}_{what}(o) }}\n"
        return s + f"  return {default}\n}}\n\n"
    if lang == "rust":
        t = {"int": "i64", "bool": "bool", "text": "String"}[ret]
        s = f"pub fn {what}_for(o: &Order) -> {t} {{\n    match o.rule {{\n"
        for R in rules:
            s += f"        {R['k']} => rules::{R['p']}::{R['p']}_{what}(o),\n"
        d = {"0": "0", "false": "false", '""': "String::new()"}[default]
        return s + f"        _ => {d},\n    }}\n}}\n\n"
    s = f"def {what}_for(o):\n"
    for R in rules:
        s += f"    if o.rule == {R['k']}:\n        return {R['p']}_{what}(o)\n"
    d = {"0": "0", "false": "False", '""': '""'}[default]
    return s + f"    return {d}\n\n"


def main(lang, after):
    n = 6 if after else 5
    if lang == "caudle":
        extra = ", rounding: parse_int(f[5])" if after else ""
        return f'''fn read_order(f: list[text]) -> Order {{
  return Order {{ rule: parse_int(f[0]), qty: parse_int(f[1]), price: parse_int(f[2]), tier: parse_int(f[3]), code: parse_int(f[4]){extra} }}
}}

fn main() {{
  let lines = input()
  var sum = 0
  var bad = 0
  for n in 0..len(lines) {{
    let f = fields(lines[n])
    if len(f) != {n} {{ continue }}
    let o = read_order(f)
    if !ok_for(o) {{
      print("line " + str(n + 1) + ": rule " + str(o.rule) + " refuses quantity " + str(o.qty))
      bad += 1
      continue
    }}
    print(line_for(o))
    sum += total_for(o)
  }}
  print("TOTAL " + money(sum) + " refused " + str(bad))
}}
'''
    if lang == "rust":
        extra = "\n        rounding: f[5].parse().unwrap()," if after else ""
        return f'''pub fn read_order(f: &[&str]) -> Order {{
    Order {{
        rule: f[0].parse().unwrap(),
        qty: f[1].parse().unwrap(),
        price: f[2].parse().unwrap(),
        tier: f[3].parse().unwrap(),
        code: f[4].parse().unwrap(),{extra}
    }}
}}

fn main() {{
    let mut text = String::new();
    std::io::stdin().read_to_string(&mut text).unwrap();
    let mut out = String::new();
    let (mut sum, mut bad) = (0i64, 0i64);
    for (n, line) in text.lines().enumerate() {{
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.len() != {n} {{
            continue;
        }}
        let o = read_order(&f);
        if !ok_for(&o) {{
            out.push_str(&format!("line {{}}: rule {{}} refuses quantity {{}}\\n", n + 1, o.rule, o.qty));
            bad += 1;
            continue;
        }}
        out.push_str(&line_for(&o));
        out.push('\\n');
        sum += total_for(&o);
    }}
    out.push_str(&format!("TOTAL {{}} refused {{}}\\n", money(sum), bad));
    print!("{{out}}");
}}
'''
    return f'''def main():
    total, bad = 0, 0
    for n, line in enumerate(sys.stdin.read().split("\\n")):
        f = line.split()
        if len(f) != {n}:
            continue
        o = Order(*[int(x) for x in f])
        if not ok_for(o):
            print("line %d: rule %d refuses quantity %d" % (n + 1, o.rule, o.qty))
            bad += 1
            continue
        print(line_for(o))
        total += total_for(o)
    print("TOTAL %s refused %d" % (money(total), bad))


main()
'''


def write(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    open(path, "w").write(text)


def emit(dir, after):
    fill = BUMP if after else NONE
    dispatches = lambda lang: dispatch(lang, "total", "int", "0") + dispatch(lang, "ok", "bool", "false") + dispatch(lang, "line", "text", '""')
    helpers = lambda lang: HAND[lang] % fill + "".join(fn(lang, *f) for f in shared(after))
    # Caudle: one file of definitions, to be `put` into a database.
    write(f"{dir}/system.cdl", helpers("caudle") + "".join(rule_fns("caudle", R, after) for R in rules) + dispatches("caudle") + main("caudle", after))
    # Python: one file.
    write(f"{dir}/ref.py", "import sys\n\n\n" + helpers("py") + "".join(rule_fns("py", R, after) for R in rules) + dispatches("py") + main("py", after))
    # Rust: a crate with one module per rule.
    write(f"{dir}/rust/Cargo.toml", '[package]\nname = "pricing"\nversion = "0.1.0"\nedition = "2021"\n\n[profile.dev]\nopt-level = 1\n')
    write(f"{dir}/rust/src/shared.rs", helpers("rust"))
    write(f"{dir}/rust/src/rules/mod.rs", "".join(f"pub mod {R['p']};\n" for R in rules))
    for R in rules:
        write(f"{dir}/rust/src/rules/{R['p']}.rs", "use crate::shared::*;\n\n" + rule_fns("rust", R, after))
    write(f"{dir}/rust/src/main.rs", "mod rules;\nmod shared;\n\nuse shared::*;\nuse std::io::Read;\n\n" + dispatches("rust") + main("rust", after))


emit(f"{out}/before", False)
emit(f"{out}/after", True)


def case(lines, after, seed):
    g = random.Random(seed)
    rows = []
    for _ in range(lines):
        R = g.choice(rules)
        qty = g.choice([0, R["maxq"] + 1]) if g.random() < 0.05 else g.randrange(1, min(R["maxq"], 400) + 1)
        row = [R["k"] if g.random() > 0.02 else N + 3, qty, g.randrange(100, 20000), g.randrange(0, 4), g.randrange(0, 10000)]
        if after:
            row.append(g.randrange(0, 3))
        rows.append(" ".join(map(str, row)))
    return "\n".join(rows) + "\n"


os.makedirs(f"{out}/tests", exist_ok=True)
for i in range(12):
    write(f"{out}/tests/{i:02d}.in", case(400, True, 1000 + i))
write(f"{out}/sample.in", case(40, True, 99))
write(f"{out}/old.in", case(400, False, 98))
