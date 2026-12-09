"""Free-text search over products and customers."""
import re

EXACT, START, NEAR = 3, 2, 1
NEAR_MIN = 5  # typed words this long may match with one letter different


def words(text):
    """Lower-case words, punctuation ignored."""
    return re.sub(r"[^a-z0-9]+", " ", text.lower()).split()


def one_edit(a, b):
    """True if ``a`` and ``b`` differ by one letter added, removed or changed."""
    if a == b or abs(len(a) - len(b)) > 1:
        return False
    if len(a) == len(b):
        return sum(x != y for x, y in zip(a, b)) == 1
    if len(a) > len(b):
        a, b = b, a
    for i in range(len(b)):
        if b[:i] + b[i + 1:] == a:
            return True
    return False


def word_score(typed, record_words):
    best = 0
    for w in record_words:
        if w == typed:
            return EXACT
        if w.startswith(typed):
            best = max(best, START)
        elif len(typed) >= NEAR_MIN and one_edit(typed, w):
            best = max(best, NEAR)
    return best


def score(query_words, record_words):
    """The record's score, or 0 if some typed word does not match."""
    total = 0
    for q in query_words:
        s = word_score(q, record_words)
        if not s:
            return 0
        total += s
    return total


def search(st, text):
    """[(kind, id, name, score)] best first, products before customers."""
    query = words(text)
    if not query:
        return []
    found = []
    for p in st.catalogue.all():
        cat = st.categories.get(p.category).name if p.category else ""
        s = score(query, words(" ".join([p.sku, p.name, cat])))
        if s:
            found.append((0, "product", p.sku, p.name, s))
    for c in st.customers.all():
        s = score(query, words(" ".join([c.id, c.name, c.city or ""])))
        if s:
            found.append((1, "customer", c.id, c.name, s))
    found.sort(key=lambda f: (-f[4], f[0], f[2]))
    return [f[1:] for f in found]
