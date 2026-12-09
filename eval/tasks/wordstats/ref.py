import re, sys
from collections import Counter
def run(data):
    lines = data.split("\n")
    if lines and lines[-1] == "": lines.pop()
    words = [w.lower() for l in lines for w in re.findall(r"[A-Za-z]+", l)]
    c = Counter(words)
    out = [f"LINES {len(lines)}", f"WORDS {len(words)}", f"UNIQUE {len(c)}", "TOP"]
    for w, n in sorted(c.items(), key=lambda kv: (-kv[1], kv[0]))[:10]: out.append(f"{w} {n}")
    out.append("LONGEST " + (min(c, key=lambda w: (-len(w), w)) if c else "-"))
    out.append("LENGTHS")
    for L, n in sorted(Counter(len(w) for w in words).items()): out.append(f"{L} {n}")
    return "\n".join(out) + "\n"
def gen(seed, nlines, vocab):
    import random
    r = random.Random(seed)
    syl = ["ka","to","mi","re","su","lo","an","ber","xi","qu","e","o","stra","nd","ph"]
    vs = sorted({"".join(r.choice(syl) for _ in range(r.randint(1,4))) for _ in range(vocab)})
    wts = [1.0/(i+1) for i in range(len(vs))]
    seps = [" ", " ", " ", ", ", ". ", "; ", "-", "'", " 12 ", "\t", "!? ", "_", " (", ") "]
    out = []
    for _ in range(nlines):
        if r.random() < 0.08: out.append(r.choice(["", "   ", "123 456", "..."])); continue
        ws = r.choices(vs, wts, k=r.randint(1, 12))
        ws = [w.upper() if r.random()<0.1 else w.capitalize() if r.random()<0.15 else w for w in ws]
        out.append("".join(w + r.choice(seps) for w in ws))
    return "\n".join(out) + "\n"
if __name__ == "__main__":
    if len(sys.argv) > 1 and sys.argv[1] == "gen":
        d = sys.argv[2]
        cases = {"t1_sample": "The cat and the hat.\nA cat's hat -- THE END\n", "t2_empty": "", "t3_nowords": "123\n\n...\n",
                 "t4_ties": "b a c\nB A C\nzz yy xx ww vv uu tt ss rr qq pp oo\nabcdefgh hgfedcba Abcdefgh\n",
                 "t5_small": gen(5, 30, 40), "t6_medium": gen(6, 300, 300), "t7_large": gen(7, 1000, 900), "t8_fewwords": gen(8, 700, 7)}
        for k, v in cases.items():
            open(f"{d}/{k}.in", "w").write(v); open(f"{d}/{k}.out", "w").write(run(v))
    else:
        sys.stdout.write(run(sys.stdin.read()))
