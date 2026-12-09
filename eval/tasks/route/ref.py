import heapq, sys, random
def run(data):
    lines = data.split("\n")
    if lines and lines[-1] == "": lines.pop()
    R, C = map(int, lines[0].split())
    g = lines[1:1+R]
    INF = float("inf"); dist = [[INF]*C for _ in range(R)]
    for r in range(R):
        for c in range(C):
            if g[r][c] == "S": s = (r, c)
            if g[r][c] == "E": e = (r, c)
    dist[s[0]][s[1]] = 0; pq = [(0, s[0], s[1])]
    while pq:
        d, r, c = heapq.heappop(pq)
        if d > dist[r][c]: continue
        for dr, dc in ((1,0),(-1,0),(0,1),(0,-1)):
            nr, nc = r+dr, c+dc
            if 0 <= nr < R and 0 <= nc < C and g[nr][nc] != "#":
                nd = d + (int(g[nr][nc]) if g[nr][nc].isdigit() else 0)
                if nd < dist[nr][nc]: dist[nr][nc] = nd; heapq.heappush(pq, (nd, nr, nc))
    out = ["NO PATH" if dist[e[0]][e[1]] == INF else f"COST {dist[e[0]][e[1]]}",
           f"REACHABLE {sum(1 for row in dist for d in row if d != INF)}"]
    for k, line in enumerate(lines[1+R:], 2+R):
        f = line.split(" "); f = [x for x in f if x != ""]
        if not f: continue
        ok = len(f) == 2 and all(x.isascii() and x.isdigit() and 1 <= len(x) <= 4 for x in f)
        if ok:
            r, c = int(f[0]), int(f[1]); ok = r < R and c < C
        if not ok: out.append(f"BAD {k}")
        elif dist[r][c] == INF: out.append(f"UNREACHABLE {r} {c}")
        else: out.append(f"DIST {r} {c} {dist[r][c]}")
    return "\n".join(out) + "\n"
def gen(seed, R, C, wall, nq):
    r = random.Random(seed)
    g = [[("#" if r.random() < wall else str(r.randint(1, 9))) for _ in range(C)] for _ in range(R)]
    cells = [(a, b) for a in range(R) for b in range(C)]; s, e = r.sample(cells, 2)
    g[s[0]][s[1]] = "S"; g[e[0]][e[1]] = "E"
    out = [f"{R} {C}"] + ["".join(row) for row in g]
    for _ in range(nq):
        x = r.random()
        if x < 0.1: out.append(r.choice(["", "  ", "1", "1 2 3", "a b", "-1 2", "1 -2", f"{R} 0", f"0 {C}", "00001 1", "1.0 2", "3,4", "9999 9999"]))
        else:
            a, b = r.randrange(R), r.randrange(C)
            out.append(f"{' ' if r.random()<0.1 else ''}{a:0{r.choice([0,0,0,3])}d}{'  ' if r.random()<0.1 else ' '}{b}{' ' if r.random()<0.1 else ''}")
    return "\n".join(out) + "\n"
if __name__ == "__main__":
    if len(sys.argv) > 1 and sys.argv[1] == "gen":
        d = sys.argv[2]
        cases = {"t1_sample": "3 5\nS1#9E\n92#1#\n11111\n0 1\n2 4\n0 2\n1 4\n7 7\nx 1\n\n 02  3\n",
                 "t2_tiny": "1 2\nSE\n0 0\n0 1\n0 2\n1 0\n", "t3_blocked": "3 3\nS#E\n1#1\n1#1\n0 2\n2 0\n1 1\n0000 0\n00000 0\n",
                 "t4_small": gen(4, 6, 9, 0.2, 20), "t5_open": gen(5, 30, 30, 0.0, 60), "t6_maze": gen(6, 40, 50, 0.3, 80),
                 "t7_big": gen(7, 50, 50, 0.15, 200), "t8_dense": gen(8, 50, 50, 0.42, 200)}
        for k, v in cases.items():
            open(f"{d}/{k}.in", "w").write(v); open(f"{d}/{k}.out", "w").write(run(v))
    else:
        sys.stdout.write(run(sys.stdin.read()))
