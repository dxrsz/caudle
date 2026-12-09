import re, sys, random
class Syn(Exception): pass
class Ev(Exception): pass
TOK = re.compile(r"\s*(?:(\d+)|([A-Za-z_][A-Za-z0-9_]*)|([-+*/%()=]))")
def lex(s):
    out, i = [], 0
    s = s.rstrip(" ")
    while i < len(s):
        m = TOK.match(s, i)
        if not m: raise Syn()
        if m.group(1) is not None:
            if len(m.group(1)) > 9: raise Syn()
            out.append(("n", int(m.group(1))))
        elif m.group(2) is not None: out.append(("v", m.group(2)))
        else: out.append(("o", m.group(3)))
        i = m.end()
    return out
def parse(t):
    p = [0]
    def peek(): return t[p[0]] if p[0] < len(t) else ("e", None)
    def expr():
        l = term()
        while peek() in (("o", "+"), ("o", "-")):
            op = peek()[1]; p[0] += 1; l = (op, l, term())
        return l
    def term():
        l = unary()
        while peek() in (("o", "*"), ("o", "/"), ("o", "%")):
            op = peek()[1]; p[0] += 1; l = (op, l, unary())
        return l
    def unary():
        if peek() == ("o", "-"):
            p[0] += 1; return ("neg", unary())
        k, v = peek(); p[0] += 1
        if k == "n": return ("n", v)
        if k == "v": return ("v", v)
        if (k, v) == ("o", "("):
            e = expr()
            if peek() != ("o", ")"): raise Syn()
            p[0] += 1; return e
        raise Syn()
    e = expr()
    if p[0] != len(t): raise Syn()
    return e
def ev(e, env):
    k = e[0]
    if k == "n": return e[1]
    if k == "v":
        if e[1] not in env: raise Ev(f"undefined {e[1]}")
        return env[e[1]]
    if k == "neg": return -ev(e[1], env)
    a = ev(e[1], env); b = ev(e[2], env)
    if k == "+": return a + b
    if k == "-": return a - b
    if k == "*": return a * b
    if b == 0: raise Ev("division by zero")
    q = abs(a) // abs(b); q = q if (a < 0) == (b < 0) else -q
    return q if k == "/" else a - q * b
def run(data):
    lines = data.split("\n")
    if lines and lines[-1] == "": lines.pop()
    env, out = {}, []
    for n, line in enumerate(lines, 1):
        if line.strip(" ") == "": continue
        try:
            t = lex(line)
            if len(t) >= 3 and t[0] == ("v", "let") and t[1][0] == "v" and t[2] == ("o", "="):
                e = parse(t[3:]); env[t[1][1]] = ev(e, env)
            elif t and t[0] == ("v", "print"):
                e = parse(t[1:]); out.append(str(ev(e, env)))
            else: raise Syn()
        except Syn: out.append(f"ERROR {n}: syntax")
        except Ev as x: out.append(f"ERROR {n}: {x}")
    return "\n".join(out) + ("\n" if out else "")
def gen(seed, n):
    r = random.Random(seed); names = ["a", "b", "total", "x1", "_t", "let", "print", "n"]
    def ex(d):
        x = r.random()
        if d <= 0 or x < 0.3: return str(r.randint(0, 30)) if r.random() < 0.6 else r.choice(names)
        if x < 0.4: return "-" + ex(d - 1)
        if x < 0.55: return "(" + ex(d - 1) + ")"
        sp = r.choice(["", " ", " ", "  "])
        return ex(d - 1) + sp + r.choice("+-*/%++--*") + sp + ex(d - 1)
    out = []
    for _ in range(n):
        x = r.random()
        if x < 0.06: out.append(r.choice(["", "  ", "let", "print", "let x", "let x =", "let 3 = 4", "print 1 +", "print (1", "print 1)", "print 1 2",
                                           "x = 3", "print 1234567890", "let a = 1 $ 2", "PRINT 1", "print a b", "let a == 1", "print ()", "printx", "letx = 1", "print 3 * * 2", "print -", "print 2(3)"]))
        elif x < 0.5: out.append(f"{' ' if r.random()<0.1 else ''}let {r.choice(names)}{r.choice([' = ', '=', ' =', '= '])}{ex(r.randint(0, 3))}")
        else: out.append(f"print {ex(r.randint(0, 4))}{' ' if r.random()<0.1 else ''}")
    return "\n".join(out) + "\n"
if __name__ == "__main__":
    if len(sys.argv) > 1 and sys.argv[1] == "gen":
        d = sys.argv[2]
        sample = "let x = 4 + 2 * 3\nprint x\nprint (x - 1) / -3\nlet y = x % 4 - z\n\nprint y\nprint 10 / (x - 10) + q\nlet x = x *\nprint x * - -2\nprint 1 2\n"
        edges = "print -7 / 2\nprint -7 % 2\nprint 7 / -2\nprint 7 % -2\nprint --3\nprint 2-3-4\nprint 2*3%4\nprint 100/7/2\nlet let = 5\nlet print = let * 2\nprint print\nprint let+print\nprint(1+2)*3\nprint-4\nlet a=1\nlet a = a / 0\nprint a\nprint b / 0\nprint 0 / 0 + b\nprint 1 / 0 +\nprint 999999999 * 999999999\nprint 0000000012\nprint 000000012\nprint 2 - -2\nprint 2--2\nprint ((((3))))\nprint 3 % (2 - 2)\nlet _ = 7\nprint _ * _\nprint a1\nlet a1 = a\nprint a1\n"
        cases = {"t1_sample": sample, "t2_edges": edges, "t3_small": gen(3, 40), "t4_medium": gen(4, 300), "t5_large": gen(5, 1500), "t6_large": gen(6, 1500)}
        for k, v in cases.items():
            open(f"{d}/{k}.in", "w").write(v); open(f"{d}/{k}.out", "w").write(run(v))
    else:
        sys.stdout.write(run(sys.stdin.read()))
