import random
import sys


def run(lines):
    out = []
    bids, asks = [], []  # each: [id, price, qty], in acceptance order
    used = set()
    trades = volume = notional = 0

    def okint(s):
        return s.isascii() and s.isdigit() and 1 <= len(s) <= 9 and int(s) > 0

    for n, line in enumerate(lines, 1):
        f = line.split()
        if not f:
            continue
        cmd = f[0]
        if cmd in ("BUY", "SELL"):
            if len(f) != 4 or not okint(f[2]) or not okint(f[3]) or f[1] in used:
                out.append(f"REJECT {n}")
                continue
            oid, price, qty = f[1], int(f[2]), int(f[3])
            used.add(oid)
            book = asks if cmd == "BUY" else bids
            while qty > 0:
                best = None
                for o in book:
                    ok = o[1] <= price if cmd == "BUY" else o[1] >= price
                    if not ok:
                        continue
                    if best is None or (o[1] < best[1] if cmd == "BUY" else o[1] > best[1]):
                        best = o
                if best is None:
                    break
                t = min(qty, best[2])
                b, s = (oid, best[0]) if cmd == "BUY" else (best[0], oid)
                out.append(f"TRADE {b} {s} {best[1]} {t}")
                trades += 1
                volume += t
                notional += t * best[1]
                qty -= t
                best[2] -= t
                if best[2] == 0:
                    book.remove(best)
            if qty > 0:
                (bids if cmd == "BUY" else asks).append([oid, price, qty])
        elif cmd == "CANCEL":
            if len(f) != 2:
                out.append(f"REJECT {n}")
                continue
            for book in (bids, asks):
                hit = [o for o in book if o[0] == f[1]]
                if hit:
                    book.remove(hit[0])
                    out.append(f"CANCELLED {f[1]} {hit[0][2]}")
                    break
            else:
                out.append(f"NOTFOUND {f[1]}")
        elif cmd == "BOOK" and len(f) == 1:
            for name, book, rev in (("BIDS", bids, True), ("ASKS", asks, False)):
                out.append(name)
                for p in sorted({o[1] for o in book}, reverse=rev):
                    lvl = [o for o in book if o[1] == p]
                    out.append(f"{p} {sum(o[2] for o in lvl)} {len(lvl)}")
        elif cmd == "TOP" and len(f) == 1:
            b = max((o[1] for o in bids), default="-")
            a = min((o[1] for o in asks), default="-")
            out.append(f"TOP {b} {a}")
        else:
            out.append(f"REJECT {n}")
    out.append(f"SUMMARY trades={trades} volume={volume} notional={notional} resting={len(bids) + len(asks)}")
    return out


def gen(seed, n, mid=1000, spread=12, junk=0.04):
    r = random.Random(seed)
    lines, ids = [], []
    for i in range(n):
        x = r.random()
        if x < junk:
            lines.append(r.choice([
                "", "   ", "HOLD x 1 1", "buy q 10 10", "BUY", "BUY z9 10", "SELL z8 10 10 10",
                "BUY z7 -5 3", "SELL z6 12x 3", "BUY z5 10 0", "SELL z4 000 5", "CANCEL",
                "CANCEL a b", "BOOK now", "TOP 1", "BUY z3 1234567890 1", "SELL z2 5 1.5",
                f"BUY {r.choice(ids) if ids else 'z1'} 10 10",
            ]))
        elif x < junk + 0.10 and ids:
            lines.append(f"CANCEL {r.choice(ids + ['nope'])}")
        elif x < junk + 0.14:
            lines.append("BOOK")
        elif x < junk + 0.18:
            lines.append("TOP")
        else:
            side = r.choice(["BUY", "SELL"])
            oid = f"o{i}"
            ids.append(oid)
            price = mid + r.randint(-spread, spread)
            pad = "  " if r.random() < 0.1 else " "
            lead = " " if r.random() < 0.05 else ""
            lines.append(f"{lead}{side}{pad}{oid} {price:0{r.choice([0, 0, 0, 6])}d}{pad}{r.randint(1, 60)}")
    return lines


if __name__ == "__main__":
    if sys.argv[1] == "gen":
        d = sys.argv[2]
        cases = {
            "t1_sample": None,
            "t2_edges": [
                "TOP", "BOOK", "CANCEL x", "", "  BUY  a  10   5  ", "BUY a 11 5", "SELL b 10 2", "SELL c 10 2",
                "SELL d 10 2", "TOP", "BUY e 0010 1", "BUY f 10 1", "SELL g 9 10", "BOOK", "CANCEL g", "CANCEL g",
                "SELL a 5 5", "sell h 5 5", "SELL h 5 x", "SELL h 5 -1", "SELL h 5", "BOOK 1", "   ", "SELL h 20 3",
                "SELL i 19 3", "SELL j 20 4", "BUY k 20 8", "BOOK", "TOP", "BUY l 999999999 999999999", "TOP",
                "SELL m 1 999999999", "SELL n 1 1", "BOOK",
            ],
            "t3_small": gen(3, 60),
            "t4_medium": gen(4, 400),
            "t5_tight": gen(5, 800, spread=3),
            "t6_wide": gen(6, 800, spread=60, junk=0.1),
            "t7_large": gen(7, 3000),
            "t8_deep": gen(8, 3000, spread=200, junk=0.0),
        }
        cases["t1_sample"] = ["BUY a 100 5", "SELL b 101 3", "TOP", "SELL c 99 7", "BOOK", "CANCEL b", "CANCEL a",
                              "BUY d 0 4", "", "BUY c 105 1"]
        for name, lines in cases.items():
            open(f"{d}/{name}.in", "w").write("\n".join(lines) + "\n")
            open(f"{d}/{name}.out", "w").write("\n".join(run(lines)) + "\n")
    else:
        print("\n".join(run(sys.stdin.read().split("\n")[:-1] if True else [])))
