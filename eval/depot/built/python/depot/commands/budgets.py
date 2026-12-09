"""budget ... and report budget."""
from .. import table
from ..domain import books as gl
from ..domain.books import check_period
from ..errors import CommandError
from ..money import HALF_UP, format_money, parse_money, round_div
from ..registry import command, query


def _months(start, end):
    """Periods from ``start`` to ``end`` inclusive."""
    y, m = int(start[:4]), int(start[5:])
    out = []
    while "%04d-%02d" % (y, m) <= end:
        out.append("%04d-%02d" % (y, m))
        y, m = (y + 1, 1) if m == 12 else (y, m + 1)
    return out


@command("budget set ACCOUNT YYYY-MM AMOUNT")
def budget_set(app, args):
    books = app.state.books
    acct = books.account(args[0])
    if acct.kind not in (gl.INCOME, gl.EXPENSE):
        raise CommandError("account %s is not income or expense" % acct.code)
    period = check_period(args[1])
    amount = parse_money(args[2])
    books.budgets[(acct.code, period)] = amount
    app.say("budget %s %s %s" % (acct.code, period, format_money(amount)))


@command("budget copy FROM TO")
def budget_copy(app, args):
    books = app.state.books
    src, dst = check_period(args[0]), check_period(args[1])
    copied = [(code, amt) for (code, p), amt in sorted(books.budgets.items()) if p == src]
    for code, amt in copied:
        books.budgets[(code, dst)] = amt
    app.say("copied %d budget%s from %s to %s" % (len(copied), "" if len(copied) == 1 else "s",
                                                  src, dst))


def _pct(actual, budget):
    if not budget:
        return "-"
    return "%d%%" % round_div(actual * 100, budget, HALF_UP)


@query("report budget FROM [TO]")
def report_budget(app, args):
    books = app.state.books
    start = check_period(args[0])
    end = check_period(args[1]) if len(args) > 1 else start
    if start > end:
        raise CommandError("period %s is after %s" % (start, end))
    months = set(_months(start, end))
    balances = books.balances(start, end)
    rows = []
    for kind, label in ((gl.INCOME, "income"), (gl.EXPENSE, "expenses")):
        tb = ta = 0
        for acct in books.accounts():
            if acct.kind != kind:
                continue
            budget = sum(a for (c, p), a in books.budgets.items() if c == acct.code and p in months)
            has_budget = any(c == acct.code and p in months for (c, p) in books.budgets)
            if not has_budget and acct.code not in balances:
                continue
            actual = acct.balance(*balances.get(acct.code, (0, 0)))
            variance = actual - budget if kind == gl.INCOME else budget - actual
            tb += budget
            ta += actual
            rows.append((acct.code, acct.name, format_money(budget) if has_budget else "-",
                         format_money(actual), format_money(variance),
                         _pct(actual, budget) if has_budget else "-"))
        tv = ta - tb if kind == gl.INCOME else tb - ta
        rows.append(("TOTAL", label, format_money(tb), format_money(ta), format_money(tv),
                     _pct(ta, tb)))
    app.table([table.text("account"), table.text("name"), table.number("budget"),
               table.number("actual"), table.number("variance"), table.number("pct")], rows)
