# The starting program for the `amend` task, in Python.
import sys


def okint(s):
    return s.isascii() and s.isdigit() and 1 <= len(s) <= 9 and int(s) > 0


def run(lines):
    out = []
    bids, asks = [], []  # each: [id, price, qty], in acceptance order
    used = set()
    trades = volume = notional = 0
    for n, line in enumerate(lines, 1):
        f = [x for x in line.split(" ") if x]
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
        elif cmd == "CANCEL" and len(f) == 2:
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


if __name__ == "__main__":
    data = sys.stdin.read().split("\n")
    if data and data[-1] == "":
        data.pop()
    print("\n".join(run(data)))
