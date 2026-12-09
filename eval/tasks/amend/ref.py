import random, sys
def okint(s): return s.isascii() and s.isdigit() and 1 <= len(s) <= 9 and int(s) > 0
def run(lines):
    out = []; bids, asks = [], []; used = set(); owners = set(); pos = {}
    trades = volume = notional = 0
    for n, line in enumerate(lines, 1):
        f = [x for x in line.split(" ") if x]
        if not f: continue
        cmd = f[0]
        if cmd in ("BUY", "SELL"):
            if len(f) not in (4, 5) or not okint(f[2]) or not okint(f[3]) or f[1] in used:
                out.append(f"REJECT {n}"); continue
            oid, price, qty = f[1], int(f[2]), int(f[3]); own = f[4] if len(f) == 5 else "-"
            used.add(oid)
            if own != "-": owners.add(own)
            book = asks if cmd == "BUY" else bids
            while qty > 0:
                best = None
                for o in book:
                    if not (o[1] <= price if cmd == "BUY" else o[1] >= price): continue
                    if own != "-" and o[3] == own: continue
                    if best is None or (o[1] < best[1] if cmd == "BUY" else o[1] > best[1]): best = o
                if best is None: break
                t = min(qty, best[2]); b, s = (oid, best[0]) if cmd == "BUY" else (best[0], oid)
                bo, so = (own, best[3]) if cmd == "BUY" else (best[3], own)
                out.append(f"TRADE {b} {s} {best[1]} {t}")
                pos.setdefault(bo, [0, 0])[0] += t; pos.setdefault(so, [0, 0])[1] += t
                trades += 1; volume += t; notional += t * best[1]; qty -= t; best[2] -= t
                if best[2] == 0: book.remove(best)
            if qty > 0: (bids if cmd == "BUY" else asks).append([oid, price, qty, own])
        elif cmd == "CANCEL" and len(f) == 2:
            for book in (bids, asks):
                hit = [o for o in book if o[0] == f[1]]
                if hit:
                    book.remove(hit[0]); out.append(f"CANCELLED {f[1]} {hit[0][2]}"); break
            else: out.append(f"NOTFOUND {f[1]}")
        elif cmd == "AMEND" and len(f) == 3 and okint(f[2]):
            hit = [o for o in bids + asks if o[0] == f[1]]
            if not hit: out.append(f"NOTFOUND {f[1]}")
            elif int(f[2]) >= hit[0][2]: out.append(f"REJECT {n}")
            else:
                hit[0][2] = int(f[2]); out.append(f"AMENDED {f[1]} {f[2].lstrip('0')}")
        elif cmd == "POSITION" and len(f) == 2:
            p = pos.get(f[1], [0, 0]); out.append(f"POSITION {f[1]} {p[0]} {p[1]}")
        elif cmd == "BOOK" and len(f) == 1:
            for name, book, rev in (("BIDS", bids, True), ("ASKS", asks, False)):
                out.append(name)
                for p in sorted({o[1] for o in book}, reverse=rev):
                    lvl = [o for o in book if o[1] == p]
                    out.append(f"{p} {sum(o[2] for o in lvl)} {len(lvl)} {len({o[3] for o in lvl})}")
        elif cmd == "TOP" and len(f) == 1:
            out.append(f"TOP {max((o[1] for o in bids), default='-')} {min((o[1] for o in asks), default='-')}")
        else: out.append(f"REJECT {n}")
    out.append(f"SUMMARY trades={trades} volume={volume} notional={notional} resting={len(bids) + len(asks)} owners={len(owners)}")
    return out
def gen(seed, n, mid=1000, spread=12, junk=0.04, nown=4):
    r = random.Random(seed); lines, ids = [], []; owns = ["ann", "bob", "carl", "dee", "eve", "-"][:nown] + ["-"]
    for i in range(n):
        x = r.random()
        if x < junk:
            lines.append(r.choice(["", "   ", "HOLD x 1 1", "buy q 10 10", "BUY", "BUY z9 10", "SELL z8 10 10 ann bob", "BUY z7 -5 3", "SELL z6 12x 3 ann",
                "BUY z5 10 0", "CANCEL", "CANCEL a b", "BOOK now", "TOP 1", "AMEND", "AMEND z1", "AMEND z1 0", "AMEND z1 1 2", "AMEND z1 x", "POSITION", "POSITION a b",
                "amend o1 1", f"BUY {r.choice(ids) if ids else 'z1'} 10 10 ann"]))
        elif x < junk + 0.08 and ids: lines.append(f"CANCEL {r.choice(ids + ['nope'])}")
        elif x < junk + 0.16 and ids: lines.append(f"AMEND {r.choice(ids + ['nope'])} {r.choice([1, 1, 2, 5, 10, 30, 70, '007'])}")
        elif x < junk + 0.20: lines.append("BOOK")
        elif x < junk + 0.23: lines.append("TOP")
        elif x < junk + 0.28: lines.append(f"POSITION {r.choice(owns + ['zed'])}")
        else:
            oid = f"o{i}"; ids.append(oid); own = r.choice(owns + [None, None])
            pad = "  " if r.random() < 0.1 else " "
            lines.append(f"{' ' if r.random()<0.05 else ''}{r.choice(['BUY','SELL'])}{pad}{oid} {mid + r.randint(-spread, spread)}{pad}{r.randint(1, 60)}" + (f" {own}" if own else ""))
    return lines
if __name__ == "__main__":
    if len(sys.argv) > 1 and sys.argv[1] == "gen":
        d = sys.argv[2]
        sample = ["BUY a 100 5 ann", "SELL b 101 3 bob", "SELL c 100 2 ann", "SELL d 100 4 bob", "BOOK", "AMEND b 1", "AMEND b 1", "AMEND zz 1",
                  "POSITION ann", "POSITION bob", "POSITION carl", "BUY e 101 9", "BOOK"]
        edges = ["BUY a 10 5 -", "SELL b 10 2 -", "POSITION -", "BUY c 10 5 x", "BUY d 10 5 y", "SELL e 10 7 x", "BOOK", "POSITION x", "POSITION y", "AMEND c 5", "AMEND c 4",
                 "AMEND c 0004", "AMEND d 3", "AMEND e 1", "SELL f 9 1 x", "BOOK", "TOP", "CANCEL c", "CANCEL d", "SELL g 10 1 x", "BUY h 10 1 x", "BOOK", "BUY h 10 1", "BUY i 10 1 a b",
                 "SELL j 5 100 q", "BUY k 20 1 q", "BUY l 20 1 r", "POSITION q", "POSITION r", "", "AMEND j 99", "AMEND j 100", "BOOK"]
        cases = {"t1_sample": sample, "t2_edges": edges, "t3_small": gen(3, 60), "t4_medium": gen(4, 400), "t5_tight": gen(5, 800, spread=3, nown=2),
                 "t6_wide": gen(6, 800, spread=60, junk=0.1), "t7_large": gen(7, 3000), "t8_noowners": gen(8, 2000, nown=0)}
        for name, lines in cases.items():
            open(f"{d}/{name}.in", "w").write("\n".join(lines) + "\n"); open(f"{d}/{name}.out", "w").write("\n".join(run(lines)) + "\n")
    else:
        print("\n".join(run(sys.stdin.read().split("\n")[:-1])))
