import sys, random, math
def num(s): return s.isascii() and s.isdigit() and 1 <= len(s) <= 300
def run(data):
    lines = data.split("\n")
    if lines and lines[-1] == "": lines.pop()
    out = []
    for k, line in enumerate(lines, 1):
        f = [x for x in line.split(" ") if x]
        if not f: continue
        r = None
        if len(f) == 3 and f[0] in ("ADD", "SUB", "MUL", "CMP") and num(f[1]) and num(f[2]):
            a, b = int(f[1]), int(f[2])
            r = {"ADD": a + b, "SUB": a - b, "MUL": a * b, "CMP": "LT" if a < b else "EQ" if a == b else "GT"}[f[0]]
        elif len(f) == 2 and f[0] == "FACT" and num(f[1]) and int(f[1]) <= 400: r = math.factorial(int(f[1]))
        elif len(f) == 3 and f[0] == "POW" and num(f[1]) and num(f[2]) and len(f[1]) <= 20 and int(f[2]) <= 200: r = int(f[1]) ** int(f[2])
        elif len(f) == 2 and f[0] == "DIGITS" and num(f[1]): r = sum(int(c) for c in f[1])
        out.append(f"ERROR {k}" if r is None else str(r))
    return "\n".join(out) + ("\n" if out else "")
def gen(seed, n, maxd):
    r = random.Random(seed)
    def big(lim=None):
        d = r.choice([1, 1, 2, 5, 18, 19, 20, 40, 100, maxd]); d = min(d, lim or d)
        s = "".join(r.choice("0123456789") for _ in range(r.randint(1, d)))
        if r.random() < 0.15: s = r.choice(["0", "9" * len(s), "1" + "0" * (len(s) - 1), "00" + s[2:] if len(s) > 2 else s])
        return s
    out = []
    for _ in range(n):
        x = r.random(); sp = "  " if r.random() < 0.1 else " "
        if x < 0.07: out.append(r.choice(["", "  ", "ADD", "ADD 1", "ADD 1 2 3", "MUL a 2", "SUB 1 -2", "FACT 401", "FACT 1000000", "POW 2 201", "POW " + "1" * 21 + " 2", "FACT -1", "CMP 1", "DIV 4 2", "add 1 2", "DIGITS", "DIGITS 1 2", "ADD 1.5 2", "POW 2", "FACT 1 2", "ADD " + "9" * 301 + " 1", "FACT 0400", "POW 00000000000000000000 3", "POW 000000000000000000001 3"]))
        elif x < 0.3: out.append(f"ADD{sp}{big()} {big()}")
        elif x < 0.5: out.append(f"SUB {big()}{sp}{big()}")
        elif x < 0.7: out.append(f"{' ' if r.random()<0.1 else ''}MUL {big()} {big()}")
        elif x < 0.8:
            a = big(); out.append(f"CMP {a} {r.choice([a, big(), '0' + a, a[:-1] + '0'])}")
        elif x < 0.87: out.append(f"FACT {r.choice([0, 1, 2, 5, 20, 21, 25, 100, 400, r.randint(0, 400)])}")
        elif x < 0.94: out.append(f"POW {big(20)} {r.choice([0, 1, 2, 3, 10, 64, 200, r.randint(0, 200)])}")
        else: out.append(f"DIGITS {big()} ")
    return "\n".join(out) + "\n"
if __name__ == "__main__":
    if len(sys.argv) > 1 and sys.argv[1] == "gen":
        d = sys.argv[2]
        sample = "ADD 999999999999999999999 1\nSUB 5 0012\nMUL 123456789012345678901234567890 987654321098765432109876543210\nCMP 0100 99\nFACT 25\n\nPOW 2 100\nDIGITS 99999999999999999999\nFACT 401\nADD 1 x\nadd 1 2\nSUB 7 7\n"
        edges = "ADD 0 0\nSUB 0 0\nMUL 0 " + "9" * 300 + "\nMUL " + "9" * 300 + " " + "9" * 300 + "\nSUB 1 " + "1" + "0" * 299 + "\nSUB 1" + "0" * 299 + " 1\nFACT 0\nFACT 1\nFACT 400\nPOW 0 0\nPOW 0 5\nPOW 99999999999999999999 200\nPOW 1 200\nCMP 000 0\nCMP 10 9\nCMP 9 10\nDIGITS 0\nDIGITS " + "9" * 300 + "\nADD " + "9" * 300 + " 1\nADD 00000 00012\nFACT 00400\nFACT 0401\n"
        cases = {"t1_sample": sample, "t2_edges": edges, "t3_small": gen(3, 40, 30), "t4_medium": gen(4, 200, 100), "t5_large": gen(5, 400, 300), "t6_large": gen(6, 400, 300)}
        for k, v in cases.items():
            open(f"{d}/{k}.in", "w").write(v); open(f"{d}/{k}.out", "w").write(run(v))
    else:
        sys.stdout.write(run(sys.stdin.read()))
