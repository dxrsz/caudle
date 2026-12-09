import re, sys, random
E = re.compile(r"[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}")
N = re.compile(r"[0-9]{3,}")
def run(data):
    lines = data.split("\n")
    if lines and lines[-1] == "": lines.pop()
    out = []; e = n = k = 0
    for l in lines:
        l2, a = E.subn("<email>", l); l3, b = N.subn("#", l2)
        e += a; n += b; k += 1 if a + b else 0; out.append(l3)
    out.append(f"EMAILS {e} NUMBERS {n} LINES {k}")
    return "\n".join(out) + "\n"
def gen(seed, n):
    r = random.Random(seed)
    words = ["call", "ship", "to", "ref", "id", "the", "at", "x", "user", "No."]
    def tok():
        x = r.random()
        if x < 0.15: return f"{r.choice(['bob','a.b','x_y','k+tag','9zz','A%B'])}@{r.choice(['ex.com','mail.co.uk','a-b.org','x.y','h.io','sub.dom.net1'])}"
        if x < 0.4: return str(r.randint(0, 10 ** r.randint(1, 7)))
        if x < 0.45: return r.choice(["@", "a@b", "12@34.com", "x@y.zz99", "1.2.3", "(555)1234", "a1b22c333", "007", "..@..com"])
        return r.choice(words)
    return "\n".join(r.choice([" ", " ", ", ", ""]).join(tok() for _ in range(r.randint(0, 9))) for _ in range(n)) + "\n"
if __name__ == "__main__":
    if len(sys.argv) > 1 and sys.argv[1] == "gen":
        d = sys.argv[2]
        cases = {"t1_sample": "Mail bob@example.com or call 5551234.\nOrder 12 shipped to a.b+c@mail.co.uk, ref 000123456\nnothing here\nx@y.z and 99 and 100\n",
                 "t2_empty": "", "t3_edges": "\n123\n12\na@b.cd\na@b.c\n1234@5678.com 999\nx@y.zz99 77\n@@@ 1000 1000 1000\nA@B.CD,C@D.EF;1 22 333 4444\n",
                 "t4_small": gen(4, 30), "t5_medium": gen(5, 300), "t6_large": gen(6, 2000)}
        for k, v in cases.items():
            open(f"{d}/{k}.in", "w").write(v); open(f"{d}/{k}.out", "w").write(run(v))
    else:
        sys.stdout.write(run(sys.stdin.read()))
