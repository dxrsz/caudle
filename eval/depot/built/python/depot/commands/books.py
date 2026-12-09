"""ledger ... commands: the general ledger."""
from .. import table, validate
from ..domain.books import check_code, check_period
from ..domain import books as gl
from ..domain.calendar import format_date, parse_date
from ..errors import CommandError
from ..money import format_money
from ..registry import command, query
from ..services import posting


def _money_or_blank(cents):
    return format_money(cents) if cents else ""


@command("ledger account add CODE NAME")
def ledger_account_add(app, args):
    code = check_code(args[0])
    app.state.books.add_account(code, validate.name(args[1]))
    app.made(code)


@command("ledger post DEBIT_ACCOUNT CREDIT_ACCOUNT AMOUNT MEMO [DATE]")
def ledger_post(app, args):
    books = app.state.books
    debit = books.account(args[0]).code
    credit = books.account(args[1]).code
    if debit == credit:
        raise CommandError("debit and credit accounts are the same")
    amount = validate.positive_money(args[2])
    memo = validate.name(args[3], "memo")
    date = parse_date(args[4]) if len(args) > 4 else None
    e = posting.manual(app.state, debit, credit, amount, memo, date)
    app.say("posted %s" % e.id)
    app.set_last(e.id)


@query("ledger journal [ACCOUNT]")
def ledger_journal(app, args):
    books = app.state.books
    only = books.account(args[0]).code if args else None
    rows = []
    for e in books.entries:
        for l in e.lines:
            if only is None or l.account == only:
                rows.append((e.id, format_date(e.date), l.account,
                             _money_or_blank(l.debit), _money_or_blank(l.credit), e.memo))
    app.table([table.text("entry"), table.text("date"), table.text("account"),
               table.number("debit"), table.number("credit"), table.text("memo")], rows)


@query("ledger trial")
def ledger_trial(app, args):
    books = app.state.books
    balances = books.balances()
    rows = []
    total_dr = total_cr = 0
    for a in books.accounts():
        if a.code not in balances:
            continue
        d, c = balances[a.code]
        bal = d - c
        if bal >= 0:
            total_dr += bal
            rows.append((a.code, a.name, format_money(bal), ""))
        else:
            total_cr -= bal
            rows.append((a.code, a.name, "", format_money(-bal)))
    if rows:
        rows.append(("TOTAL", "", format_money(total_dr), format_money(total_cr)))
    app.table([table.text("account"), table.text("name"), table.number("debit"),
               table.number("credit")], rows)


@command("period close YYYY-MM")
def period_close(app, args):
    period = check_period(args[0])
    app.state.books.close(period, app.state.clock.today)
    app.say("closed %s" % period)


@query("period list")
def period_list(app, args):
    books = app.state.books
    app.table([table.text("period"), table.number("entries"), table.text("status")],
              [(p, books.entry_count(p), "closed" if p in books.closed else "open")
               for p in books.periods()])


def _statement(app, sections):
    """A table of ACCOUNT, NAME, AMOUNT. ``sections`` is a list of
    ([(account, amount)], label for its total or None) and ("label", amount)."""
    rows = []
    for item in sections:
        if isinstance(item[0], str):
            rows.append(("", item[0], format_money(item[1])))
            continue
        for a, amount in item[0]:
            rows.append((a.code, a.name, format_money(amount)))
    app.table([table.text("account"), table.text("name"), table.number("amount")], rows)


def _accounts_of(books, balances, kinds):
    return [(a, a.balance(*balances[a.code])) for a in books.accounts()
            if a.kind in kinds and a.code in balances]


@query("report pnl [FROM TO]")
def report_pnl(app, args):
    books = app.state.books
    start = end = None
    if args:
        start, end = check_period(args[0]), check_period(args[1])
        if start > end:
            raise CommandError("period %s is after %s" % (start, end))
    balances = books.balances(start, end, before_closing=True)
    income = _accounts_of(books, balances, (gl.INCOME,))
    expenses = _accounts_of(books, balances, (gl.EXPENSE,))
    total_income = sum(v for _, v in income)
    total_expenses = sum(v for _, v in expenses)
    _statement(app, [(income,), ("total income", total_income),
                     (expenses,), ("total expenses", total_expenses),
                     ("profit", total_income - total_expenses)])


def profit(books, balances):
    income = sum(v for _, v in _accounts_of(books, balances, (gl.INCOME,)))
    expenses = sum(v for _, v in _accounts_of(books, balances, (gl.EXPENSE,)))
    return income - expenses


@query("report balance")
def report_balance(app, args):
    books = app.state.books
    balances = books.balances(until=app.state.clock.today)
    assets = _accounts_of(books, balances, (gl.ASSET,))
    liabilities = _accounts_of(books, balances, (gl.LIABILITY,))
    equity = _accounts_of(books, balances, (gl.EQUITY,))
    this_year = profit(books, balances)
    total_assets = sum(v for _, v in assets)
    total_liabilities = sum(v for _, v in liabilities)
    total_equity = sum(v for _, v in equity) + this_year
    _statement(app, [(assets,), ("total assets", total_assets),
                     (liabilities,), ("total liabilities", total_liabilities),
                     (equity,), ("profit this year", this_year),
                     ("total equity", total_equity),
                     ("total liabilities and equity", total_liabilities + total_equity)])


@command("year close YYYY")
def year_close(app, args):
    if not (args[0].isdigit() and len(args[0]) == 4):
        raise CommandError("invalid year %s" % args[0])
    year = int(args[0])
    profit_ = app.state.books.close_year(year, app.state.clock.today)
    app.say("closed %d: profit %s to retained earnings" % (year, format_money(profit_)))


@query("year list")
def year_list(app, args):
    books = app.state.books
    app.table([table.text("year"), table.text("status"), table.number("profit")],
              [(str(y), "closed" if y in books.closed_years else "open",
                format_money(books.year_profit(y))) for y in books.years()])
