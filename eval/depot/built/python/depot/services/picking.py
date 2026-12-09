"""Pick lists: where to fetch an order's reserved stock from."""
from ..domain.bins import walk_key


def picks(st, order, wh=None):
    """[(wh, bin or None, sku, qty)] for what is reserved on ``order`` (at
    ``wh``, or everywhere), warehouse by warehouse in the order a picker
    walks; stock in no bin comes last."""
    need = {}
    order_of = []
    for line in order.lines:
        for w, sku, lot, q in line.allocs:
            if wh is not None and w != wh:
                continue
            if (w, sku) not in need:
                order_of.append((w, sku))
            need[(w, sku)] = need.get((w, sku), 0) + q
    out = []
    for w in sorted({w for w, _ in order_of}, key=lambda x: order.warehouses.index(x)
                    if x in order.warehouses else 0):
        binned, loose = [], []
        for ww, sku in order_of:
            if ww != w:
                continue
            left = need[(w, sku)]
            held = st.bins.contents(w, sku, st.stock.on_hand(w, sku))
            for b in sorted(held, key=walk_key):
                if not left:
                    break
                q = min(left, held[b])
                binned.append((w, b, sku, q))
                left -= q
            if left:
                loose.append((w, None, sku, left))
        binned.sort(key=lambda p: walk_key(p[1]))
        out += binned + loose
    return out


def take(st, pick_list):
    """Take picked stock out of its bins (the stock itself has shipped)."""
    for w, b, sku, q in pick_list:
        if b is not None:
            st.bins.take(w, sku, b, q)
