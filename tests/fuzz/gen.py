#!/usr/bin/env python3
"""Writes a random Caudle program that checks, for one seed.

The program is its own oracle only in one sense: run interpreted, compiled a
function at a time, and built, it must print the same and end the same way
(see parity.py). So it avoids only what may rightly differ between those:
the clock, random numbers, and which of several tasks gets somewhere first.
Faults are welcome: a fault must come at the same point with the same words.
"""
import random
import sys

INT, BOOL, TEXT, FLOAT = "int", "bool", "text", "float"
LI, LT, MAP, OPT, TUP, REC, ENUM = "list[int]", "list[text]", "map[text, int]", "option[int]", "(int, text)", "Rec", "Kind"
TYPES = [INT, BOOL, TEXT, FLOAT, LI, LT, MAP, OPT, TUP, REC, ENUM]
WORDS = ["a", "bb", "Cat", "dog ", " e", "", "zebra", "9", "k1", "k2", "k3", "x y"]
KEYS = ["k1", "k2", "k3", "a", "zebra"]

PRELUDE = """struct Rec { n: int, name: text, items: list[int] }
enum Kind { Idle, Count(n: int), Named(name: text, n: int) }
context mut level: int = 3
const primes: list[int] = [2, 3, 5, 7, 11, 13]
const names: list[text] = ["ash", "bay", "cog", "dew"]
const limit: int = 41
const scale: float = 1.5

fn at(xs: list[int], i: int) -> int {
  if len(xs) == 0 { return 0 }
  return xs[abs(i % len(xs))]
}

fn word(ts: list[text], i: int) -> text {
  if len(ts) == 0 { return "-" }
  return ts[abs(i % len(ts))]
}

fn small(n: int) -> int {
  return abs(n % 5)
}

fn pick[T](xs: list[T], i: int, otherwise: T) -> T {
  if i < 0 || i >= len(xs) { return otherwise }
  return xs[i]
}

fn twice[T](x: T, f: fn(T) -> T) -> T {
  return f(f(x))
}

fn checked(n: int) -> result[int, Kind] {
  if n % 3 == 0 { return err(Kind.Count(n)) }
  if n % 7 == 0 { return err(Kind.Named("seven", n)) }
  if n < 0 { return err(Kind.Idle) }
  return ok(n / 2)
}

fn both(a: int, b: int) -> result[int, Kind] {
  return ok(checked(a)? ^ checked(b)?)
}

fn settle(a: int, b: int) -> int {
  match both(a, b) {
    ok(v) { return v }
    err(k) { return weigh(k) }
  }
}

fn weigh(k: Kind) -> int {
  match k {
    Idle { return level }
    Count(n) { return n + level }
    Named(name, n) { return len(name) * 10 + n }
  }
}
"""


class Gen:
    def __init__(self, seed, tasks):
        self.r = random.Random(seed)
        self.tasks = tasks
        self.n = 0
        self.out = []
        self.ind = 1
        self.scopes = []  # each: list of (name, type, mutable)
        self.fns = []  # (name, [(ptype, mut)], ret)
        self.in_lambda = 0
        self.loops = 0
        self.budget = 0
        # Functions that print nothing, for tasks: what tasks print would
        # come in whatever order they run. While one is being written,
        # `quiet` holds: it prints nothing and calls only its like.
        self.quiet_fns = set()
        self.quiet = False

    # ---- names and scopes
    def name(self, stem="v"):
        self.n += 1
        return f"{stem}{self.n}"

    def line(self, text):
        self.out.append("  " * self.ind + text)

    def vars(self, ty, mutable=False):
        return [v[0] for s in self.scopes for v in s if v[1] == ty and (v[2] or not mutable)]

    def declare(self, name, ty, mutable):
        self.scopes[-1].append((name, ty, mutable))

    def block(self, head, body, tail="}"):
        self.line(head)
        self.ind += 1
        self.scopes.append([])
        body()
        self.scopes.pop()
        self.ind -= 1
        if tail:
            self.line(tail)

    # ---- expressions
    def lit(self, ty):
        r = self.r
        if ty == INT:
            return str(r.choice([0, 1, 2, 3, 7, 10, 63, 64, 255, 1000, 65536, 2147483647, 4611686018427387904, 9223372036854775807]))
        if ty == BOOL:
            return r.choice(["true", "false"])
        if ty == TEXT:
            return '"' + r.choice(WORDS) + '"'
        if ty == FLOAT:
            return r.choice(["0.0", "1.0", "0.5", "2.25", "1.0e10", "3.0e-3", "100.0", "0.1"])
        if ty == LI:
            return "[" + ", ".join(self.expr(INT, 0) for _ in range(r.randint(1, 4))) + "]"
        if ty == LT:
            return "[" + ", ".join(self.expr(TEXT, 0) for _ in range(r.randint(1, 3))) + "]"
        if ty == MAP:
            keys = r.sample(KEYS, r.randint(1, 3))
            return "{" + ", ".join(f'"{k}": {self.expr(INT, 0)}' for k in keys) + "}"
        if ty == OPT:
            return f"some({self.expr(INT, 0)})"
        if ty == TUP:
            return f"({self.expr(INT, 0)}, {self.expr(TEXT, 0)})"
        if ty == REC:
            return f"Rec {{ n: {self.expr(INT, 0)}, name: {self.expr(TEXT, 0)}, items: {self.expr(LI, 0)} }}"
        if ty == ENUM:
            return r.choice(["Kind.Idle", f"Kind.Count({self.expr(INT, 0)})", f"Kind.Named({self.expr(TEXT, 0)}, {self.expr(INT, 0)})"])
        raise ValueError(ty)

    def call(self, ty, d):
        """A call of a generated function that gives `ty` and changes nothing."""
        fits = [f for f in self.fns if f[2] == ty and not any(m for _, m in f[1]) and (not self.quiet or f[0] in self.quiet_fns)]
        if not fits or self.in_lambda > 1:
            return None
        name, params, _ = self.r.choice(fits)
        return f"{name}(" + ", ".join(self.expr(t, d - 1) for t, _ in params) + ")"

    def expr(self, ty, d=3):
        r = self.r
        e = lambda t: self.expr(t, d - 1)
        vs = self.vars(ty)
        if d <= 0 or r.random() < 0.18:
            return r.choice(vs) if vs and r.random() < 0.75 else self.lit(ty)
        if vs and r.random() < 0.3:
            return r.choice(vs)
        if r.random() < 0.12:
            c = self.call(ty, d)
            if c:
                return c
        # A constant: a list of them is made at its first use, and kept.
        if r.random() < 0.07 and ty in (INT, TEXT, FLOAT, LI, LT):
            return {
                INT: r.choice(["limit", f"at(primes, {self.expr(INT, 0)})", "len(names)"]),
                TEXT: f"word(names, {self.expr(INT, 0)})",
                FLOAT: "scale",
                LI: "primes",
                LT: "names",
            }[ty]
        if ty == INT:
            k = r.randint(0, 23)
            if k < 5:
                return f"({e(INT)} {r.choice(['+', '-', '*'])} {e(INT)})"
            if k == 5:
                return f"({e(INT)} {r.choice(['/', '%'])} ({e(INT)} | 1))"
            if k == 6 and r.random() < 0.15:
                return f"({e(INT)} {r.choice(['/', '%'])} {e(INT)})"
            if k == 7:
                return f"({e(INT)} {r.choice(['&', '|', '^'])} {e(INT)})"
            if k == 8:
                return f"({e(INT)} {r.choice(['<<', '>>'])} small({e(INT)}))"
            if k == 9:
                return f"len({e(r.choice([LI, LT, TEXT, MAP]))})"
            if k == 10:
                return f"at({e(LI)}, {e(INT)})"
            if k == 11:
                return f"{r.choice(['min', 'max'])}({e(INT)}, {e(INT)})"
            if k == 12:
                return f"abs({e(INT)})"
            if k == 13:
                return f"sum({e(LI)})"
            if k == 14:
                return f"value_or({e(OPT)}, {e(INT)})"
            if k == 15:
                return f"value_or(lookup({e(MAP)}, {e(TEXT)}), {e(INT)})"
            if k == 16:
                return f"{e(TUP)}.0"
            if k == 17:
                return f"{e(REC)}.n"
            if k == 18:
                return f"weigh({e(ENUM)})" if r.random() < 0.6 else f"settle({e(INT)}, {e(INT)})"
            if k == 19 and not self.in_lambda:
                self.in_lambda += 1
                x = self.name("a")
                self.scopes.append([(x, INT, False)])
                body = self.expr(INT, 1)
                self.scopes.pop()
                acc = self.name("acc")
                out = f"reduce({e(LI)}, {e(INT)}, |{acc}, {x}| {acc} + {body})"
                self.in_lambda -= 1
                return out
            if k == 20:
                return f"find({e(TEXT)}, {e(TEXT)})"
            if k == 21:
                return f"index_of({e(LI)}, {e(INT)})"
            if k == 22:
                return f"pick({e(LI)}, small({e(INT)}), {e(INT)})"
            if k == 23:
                return f"int({e(FLOAT)} * 0.001)" if r.random() < 0.3 else f"clamp({e(INT)}, {e(INT)}, {e(INT)})"
            return f"(-{e(INT)})"
        if ty == BOOL:
            k = r.randint(0, 9)
            if k < 3:
                return f"({e(INT)} {r.choice(['<', '<=', '>', '>=', '==', '!='])} {e(INT)})"
            if k == 3:
                return f"({e(BOOL)} {r.choice(['&&', '||'])} {e(BOOL)})"
            if k == 4:
                return f"(!{e(BOOL)})"
            if k == 5:
                t = r.choice([TEXT, LI, OPT, TUP, REC, ENUM, MAP, LT])
                return f"({e(t)} {r.choice(['==', '!='])} {e(t)})"
            if k == 6:
                return f"has({e(MAP)}, {e(TEXT)})"
            if k == 7:
                return f"contains({e(LI)}, {e(INT)})"
            if k == 8:
                return f"({e(TEXT)} {r.choice(['<', '>='])} {e(TEXT)})"
            return f"({e(FLOAT)} {r.choice(['<', '>', '<=', '=='])} {e(FLOAT)})" if r.random() < 0.5 else f"is_some({e(OPT)})"
        if ty == TEXT:
            k = r.randint(0, 9)
            if k < 2:
                return f"({e(TEXT)} + {e(TEXT)})"
            if k == 2:
                return f"str({e(r.choice([INT, BOOL, LI, OPT, TUP, REC, ENUM, FLOAT, MAP, LT]))})"
            if k == 3:
                return f"{r.choice(['upper', 'lower', 'trim'])}({e(TEXT)})"
            if k == 4:
                return f"join({e(LT)}, {e(TEXT)})"
            if k == 5:
                return f"word({e(LT)}, {e(INT)})"
            if k == 6:
                return f"{e(TUP)}.1"
            if k == 7:
                return f"{e(REC)}.name"
            if k == 8:
                return f"fmt::repeat_text({e(TEXT)}, small({e(INT)}))"
            return f"twice({e(TEXT)}, |t: text| t + {self.lit(TEXT)})" if not self.in_lambda else self.lit(TEXT)
        if ty == FLOAT:
            k = r.randint(0, 6)
            if k < 3:
                return f"({e(FLOAT)} {r.choice(['+', '-', '*', '/'])} {e(FLOAT)})"
            if k == 3:
                return f"float({e(INT)} % 1000)"
            if k == 4:
                return f"sqrt(abs({e(FLOAT)}))"
            if k == 5:
                return f"{r.choice(['floor', 'ceil'])}({e(FLOAT)})"
            return f"({e(FLOAT)} * {e(INT)} % 7)" if r.random() < 0.3 else self.lit(FLOAT)
        if ty == LI:
            k = r.randint(0, 8)
            if k == 0:
                return f"({e(LI)} + {e(LI)})"
            if k == 1 and not self.in_lambda:
                return self.lam(f"map({e(LI)}, ", INT, INT)
            if k == 2 and not self.in_lambda:
                return self.lam(f"filter({e(LI)}, ", INT, BOOL)
            if k == 3:
                return f"sorted({e(LI)})"
            if k == 4:
                return f"range(0, small({e(INT)}))"
            if k == 5:
                return f"{e(REC)}.items"
            if k == 6:
                return f"values({e(MAP)})"
            return self.lit(LI)
        if ty == LT:
            k = r.randint(0, 5)
            if k == 0:
                return f"({e(LT)} + {e(LT)})"
            if k == 1:
                return f"keys({e(MAP)})"
            if k == 2:
                return f"split({e(TEXT)}, {self.lit(TEXT) if r.random() < 0.5 else chr(34) + ' ' + chr(34)})"
            if k == 3 and not self.in_lambda:
                return self.lam(f"map({e(LI)}, ", INT, TEXT)
            if k == 4:
                return f"sorted({e(LT)})"
            return self.lit(LT)
        if ty == OPT:
            k = r.randint(0, 3)
            if k == 0:
                return f"lookup({e(MAP)}, {e(TEXT)})"
            if k == 1 and not self.in_lambda:
                return self.lam(f"find_first({e(LI)}, ", INT, BOOL)
            return self.lit(OPT)
        return self.lit(ty)

    def lam(self, head, pty, rty):
        self.in_lambda += 1
        x = self.name("x")
        self.scopes.append([(x, pty, False)])
        body = self.expr(rty, 2)
        self.scopes.pop()
        self.in_lambda -= 1
        return f"{head}|{x}| {body})"

    # ---- statements
    def stmts(self, n, ret=None):
        for _ in range(n):
            if self.budget <= 0:
                break
            self.budget -= 1
            self.stmt(ret)

    def stmt(self, ret):
        r = self.r
        k = r.randint(0, 27)
        if k < 4:
            ty = r.choice(TYPES)
            name = self.name()
            mutable = r.random() < 0.6
            typed = f": {ty}" if r.random() < 0.3 else ""
            self.line(f"{'var' if mutable else 'let'} {name}{typed} = {self.expr(ty)}")
            self.declare(name, ty, mutable)
        elif k < 6:
            ty = r.choice([INT, INT, TEXT, BOOL, FLOAT, LI, OPT, TUP, REC, ENUM, MAP, LT])
            vs = self.vars(ty, True)
            if vs:
                self.line(f"{r.choice(vs)} = {self.expr(ty)}")
        elif k == 6:
            vs = self.vars(INT, True)
            if vs:
                op = r.choice(["+=", "-=", "*=", "^=", "|=", "&="])
                self.line(f"{r.choice(vs)} {op} {self.expr(INT, 2)}")
        elif k == 7:
            vs = self.vars(LI, True)
            if vs:
                v = r.choice(vs)
                if r.random() < 0.6:
                    self.line(f"push({v}, {self.expr(INT, 2)})")
                else:
                    self.block(f"if len({v}) > 0 {{", lambda: self.line(f"{v}[abs({self.expr(INT, 2)} % len({v}))] = {self.expr(INT, 2)}"))
        elif k == 8:
            vs = self.vars(MAP, True)
            if vs:
                self.line(f"{r.choice(vs)}[{self.expr(TEXT, 1)}] = {self.expr(INT, 2)}")
        elif k == 9:
            vs = self.vars(REC, True)
            if vs:
                v = r.choice(vs)
                self.line(r.choice([f"{v}.n = {self.expr(INT, 2)}", f"{v}.name = {self.expr(TEXT, 2)}", f"push({v}.items, {self.expr(INT, 2)})", f"{v}.n += {self.expr(INT, 1)}"]))
        elif k < 13:
            other = r.random() < 0.5
            self.block(f"if {self.expr(BOOL)} {{", lambda: self.stmts(r.randint(1, 3), ret), None if other else "}")
            if other:
                self.block("} else {", lambda: self.stmts(r.randint(1, 3), ret))
        elif k == 13 and self.loops < 2:
            self.loops += 1
            i = self.name("i")

            def body():
                self.declare(i, INT, False)
                self.stmts(r.randint(1, 4), ret)
                if r.random() < 0.2:
                    self.line(f"if {self.expr(BOOL, 1)} {{ {r.choice(['break', 'continue'])} }}")

            self.block(f"for {i} in 0..{r.randint(1, 5)} {{", body)
            self.loops -= 1
        elif k == 14 and self.loops < 2:
            self.loops += 1
            x = self.name("x")
            ty, lty = r.choice([(INT, LI), (TEXT, LT)])

            def body():
                self.declare(x, ty, False)
                self.stmts(r.randint(1, 3), ret)

            self.block(f"for {x} in {self.expr(lty, 2)} {{", body)
            self.loops -= 1
        elif k == 15 and self.loops < 2:
            self.loops += 1
            c = self.name("w")
            self.line(f"var {c} = 0")
            self.declare(c, INT, False)

            def body():
                self.line(f"{c} += 1")
                self.stmts(r.randint(1, 3), ret)

            self.block(f"while {c} < {r.randint(1, 4)} {{", body)
            self.loops -= 1
        elif k == 16:
            n, t, m = self.name("n"), self.name("t"), self.name("n")
            self.line(f"match {self.var_or_new(ENUM)} {{")
            self.ind += 1
            self.block("Idle {", lambda: self.stmts(1, ret))
            self.block(f"Count({n}) {{", lambda: (self.declare(n, INT, False), self.stmts(r.randint(1, 2), ret)))
            self.block(f"Named({t}, {m}) {{", lambda: (self.declare(t, TEXT, False), self.declare(m, INT, False), self.stmts(r.randint(1, 2), ret)))
            self.ind -= 1
            self.line("}")
        elif k == 17:
            v = self.name("o")
            self.line(f"match {self.var_or_new(OPT)} {{")
            self.ind += 1
            self.block(f"some({v}) {{", lambda: (self.declare(v, INT, False), self.stmts(r.randint(1, 2), ret)))
            self.block("none {", lambda: self.stmts(1, ret))
            self.ind -= 1
            self.line("}")
        elif k == 18:
            name = self.name()
            o = self.var_or_new(OPT)
            self.line(f"let {name} = match {o} {{ some(s) {{ s + 1 }} none {{ {self.expr(INT, 1)} }} }}")
            self.declare(name, INT, False)
        elif k == 19:
            name = self.name()
            self.line(f"let {name} = if {self.expr(BOOL, 2)} {{ {self.expr(TEXT, 2)} }} else {{ {self.expr(TEXT, 2)} }}")
            self.declare(name, TEXT, False)
        elif k == 20:
            # A call that changes one of our variables.
            fits = [f for f in self.fns if any(m for _, m in f[1]) and (not self.quiet or f[0] in self.quiet_fns)]
            if fits and not self.in_lambda:
                fname, params, rty = r.choice(fits)
                args = []
                for t, m in params:
                    if m:
                        vs = self.vars(t, True)
                        if not vs:
                            return
                        args.append(r.choice(vs))
                    else:
                        args.append(self.expr(t, 2))
                callee = f"{fname}({', '.join(args)})"
                if rty:
                    name = self.name()
                    self.line(f"let {name} = {callee}")
                    self.declare(name, rty, False)
                else:
                    self.line(callee)
        elif k == 21:
            a, b = self.name("p"), self.name("q")
            self.line(f"let ({a}, {b}) = {self.expr(TUP, 2)}")
            self.declare(a, INT, False)
            self.declare(b, TEXT, False)
        elif k == 22:
            self.block(f"with level = small({self.expr(INT, 2)}) {{", lambda: self.stmts(r.randint(1, 3), ret))
        elif k == 23:
            v = self.name("e")
            n = self.name("z")
            self.line(f"let {n} = {self.expr(INT, 2)} % 3")
            self.declare(n, INT, False)
            self.line(f"match {n} {{")
            self.ind += 1
            self.block("0 {", lambda: self.stmts(1, ret))
            self.block("1, -1 {", lambda: self.stmts(1, ret))
            self.block("else {", lambda: self.stmts(1, ret))
            self.ind -= 1
            self.line("}")
        elif k == 24 and r.random() < 0.04:
            self.line(f"let {self.name()} = {self.expr(LI, 2)}[{self.expr(INT, 1)}]")
        elif k == 25 and ret and r.random() < 0.3:
            self.line(f"if {self.expr(BOOL, 2)} {{ return {self.expr(ret, 2)} }}")
        elif not self.quiet:
            ty = r.choice(TYPES)
            self.line(f"print({self.lit(TEXT)}, {self.expr(ty)})")

    def var_or_new(self, ty):
        vs = self.vars(ty)
        if vs and self.r.random() < 0.7:
            return self.r.choice(vs)
        name = self.name()
        self.line(f"let {name} = {self.expr(ty, 2)}")
        self.declare(name, ty, False)
        return name

    # ---- definitions
    def function(self, quiet=False):
        r = self.r
        self.quiet = quiet
        name = self.name("f")
        params = []
        has_mut = False
        for _ in range(r.randint(0, 4)):
            ty = r.choice(TYPES)
            m = not has_mut and r.random() < 0.25
            has_mut |= m
            params.append((self.name("p"), ty, m))
        ret = r.choice(TYPES + [None]) if has_mut else r.choice(TYPES)
        head = ", ".join(f"{'mut ' if m else ''}{n}: {t}" for n, t, m in params)
        self.ind = 0
        self.scopes = [[(n, t, m) for n, t, m in params]]
        self.loops = 0
        self.budget = r.randint(3, 12)

        def body():
            self.stmts(self.budget, ret)
            # What the function came to, where a wrong value in the middle
            # might otherwise never reach the output.
            if not self.quiet:
                shown = [v[0] for v in self.scopes[-1]][:6]
                if shown:
                    self.line(f'print("{name}", {", ".join(shown)})')
            if ret:
                self.line(f"return {self.expr(ret)}")

        self.block(f"fn {name}({head}){' -> ' + ret if ret else ''} {{", body)
        self.out.append("")
        self.fns.append((name, [(t, m) for _, t, m in params], ret))
        if quiet:
            self.quiet_fns.add(name)
        self.quiet = False

    def recursive(self):
        name = self.name("rec")
        self.scopes = [[("n", INT, False), ("acc", INT, False)]]
        step = self.expr(INT, 2)
        self.out += [f"fn {name}(n: int, acc: int) -> int {{", "  if n <= 0 { return acc }", f"  return {name}(n - 1, acc ^ {step})", "}", ""]
        self.fns.append((name + "_top", [(INT, False)], INT))
        self.out += [f"fn {name}_top(n: int) -> int {{", f"  return {name}(small(n) * 9, n)", "}", ""]

    def task_part(self):
        """Tasks whose results do not depend on which runs first."""
        r = self.r
        fits = [f for f in self.fns if f[0] in self.quiet_fns and f[2] and not any(m for _, m in f[1])]
        self.line("// tasks")
        if fits:
            fname, params, rty = r.choice(fits)
            calls = []
            for _ in range(r.randint(2, 4)):
                calls.append(f"task::spawn(|| {fname}(" + ", ".join(self.expr(t, 1) for t, _ in params) + "))")
            ts = self.name("ts")
            self.line(f"let {ts} = [{', '.join(calls)}]")
            self.line(f'print("joined", task::join_all({ts}))')
        c, src, got, p = self.name("c"), self.name("src"), self.name("got"), self.name("t")
        bound = r.choice(["chan::new()", "chan::bounded(1)", "chan::bounded(3)"])
        self.line(f"let {c}: chan::Chan[int] = {bound}")
        self.line(f"let {src} = {self.expr(LI, 2)} + [1, 2, 3]")
        self.line(f"let {p} = task::spawn(|| feed({c}, {src}))")
        self.line(f"var {got}: list[int] = []")
        self.line(f"while true {{ match chan::recv({c}) {{ some(v) {{ push({got}, v) }} none {{ break }} }} }}")
        self.line(f'print("received", {got}, task::join({p}))')
        if r.random() < 0.6:
            d, ws = self.name("d"), self.name("ws")
            k = r.randint(2, 3)
            self.line(f"let {d}: chan::Chan[int] = chan::new()")
            self.line(f"let {ws} = [" + ", ".join(f"task::spawn(|| feed_only({d}, range({i * 10}, {i * 10 + r.randint(1, 4)})))" for i in range(k)) + "]")
            self.line(f'print("fed", task::join_all({ws}))')
            self.line(f"chan::close({d})")
            self.line(f'print("drained", sorted(chan::drain({d})))')

    def program(self):
        r = self.r
        self.out = [PRELUDE]
        if self.tasks:
            self.out.append(
                "fn feed(c: chan::Chan[int], xs: list[int]) -> int {\n  var n = 0\n  for x in xs {\n    if chan::send(c, x * 2) { n += 1 }\n  }\n  chan::close(c)\n  return n\n}\n\n"
                "fn feed_only(c: chan::Chan[int], xs: list[int]) -> int {\n  for x in xs {\n    let sent = chan::send(c, x)\n  }\n  return len(xs)\n}\n"
            )
        if self.tasks:
            for _ in range(r.randint(1, 3)):
                self.function(quiet=True)
        for _ in range(r.randint(2, 6)):
            self.function()
        if r.random() < 0.5:
            self.recursive()
        self.ind = 0
        self.scopes = [[]]
        self.loops = 0
        self.budget = r.randint(15, 45)

        def body():
            for ty in TYPES:
                name = self.name("g")
                self.line(f"var {name}: {ty} = {self.lit(ty)}")
                self.declare(name, ty, True)
            self.line("grid()")
            top = list(self.scopes[-1])
            self.stmts(self.budget)
            if self.tasks:
                self.task_part()
            for name, _, _ in top:
                self.line(f'print("{name}", {name})')

        self.grid()
        self.block("fn main() {", body)
        return "\n".join(self.out) + "\n"

    def grid(self):
        """Every operator over every pair from a list of numbers of all sizes,
        each summed up: a wrong answer for some values, which the program's
        own few sums would seldom meet, shows here."""
        r = self.r
        def n():
            k = r.randint(0, 5)
            v = [r.randint(0, 9), r.randint(10, 300), r.randint(0, 1 << 20), r.randint(0, 1 << 40), r.randint(1 << 61, (1 << 63) - 1), r.choice([0, 1, 2, 63, 64, 255, 256])][k]
            return str(-v) if r.random() < 0.3 else str(v)
        nums = ", ".join(n() for _ in range(12))
        fl = ", ".join(r.choice(["0.0", "1.0", "-1.0", "0.5", "2.25", "1.0e10", "3.0e-3", "-100.0", "0.1", f"{r.randint(0, 999)}.{r.randint(0, 99)}"]) for _ in range(6))
        ws = ", ".join('"' + r.choice(WORDS) + '"' for _ in range(6))
        ops = ["a + b", "a - b", "a * b", "a / (b | 1)", "a % (b | 1)", "a & b", "a | b", "a ^ b", "a << small(b)", "a >> small(b)", "min(a, b)", "max(a, b)", "abs(a) ^ b",
               "if a < b { 1 } else { 2 }", "if a <= b { 1 } else { 2 }", "if a == b { 1 } else { 2 }", "if a > b { 1 } else { 2 }", "if a >= b { 1 } else { 2 }", "if a != b { 1 } else { 2 }"]
        self.out += ["fn grid() {", f"  let ns = [{nums}]", f"  var sums = [{', '.join('0' for _ in ops)}]", "  for a in ns {", "    for b in ns {"]
        for i, op in enumerate(ops):
            self.out.append(f"      sums[{i}] = sums[{i}] * 31 + ({op})")
        self.out += ["    }", "  }", '  print("ints", sums)', f"  let fs = [{fl}]", "  var shown: list[text] = []", "  for a in fs {", "    for b in fs {",
                     "      push(shown, str(a + b) + \" \" + str(a - b) + \" \" + str(a * b) + \" \" + str(a < b) + str(a == b) + \" \" + str(int(a) + int(b)))", "    }", "  }", '  print("floats", shown)',
                     f"  let ws = [{ws}]", "  var joined: list[text] = []", "  var order = 0", "  for a in ws {", "    for b in ws {",
                     "      push(joined, a + b)", "      order = order * 3 + (if a < b { 1 } else { 0 }) + (if a == b { 2 } else { 0 })", "    }", "  }", '  print("texts", order, len(join(joined, "|")), sorted(ws))', "}", ""]


def main():
    seed = int(sys.argv[1])
    tasks = len(sys.argv) > 2 and sys.argv[2] == "tasks"
    sys.stdout.write(Gen(seed, tasks).program())


if __name__ == "__main__":
    main()
