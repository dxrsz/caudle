"""The general ledger: chart of accounts and double-entry journal."""
import re

from ..errors import CommandError

CASH = "1000"
RETAINED_EARNINGS = "3000"
RECEIVABLES = "1100"
INVENTORY = "1200"
PAYABLES = "2000"
TAX_PAYABLE = "2100"
CUSTOMER_CREDIT = "2200"
SALES = "4000"
SALES_RETURNS = "4100"
LATE_FEES = "4300"
COST_OF_SALES = "5000"
STOCK_ADJUSTMENTS = "5100"
PRICE_VARIANCE = "5200"
EXCHANGE = "7000"

STANDARD_CHART = (
    (CASH, "Cash"),
    (RECEIVABLES, "Receivables"),
    (INVENTORY, "Inventory"),
    (PAYABLES, "Payables"),
    (TAX_PAYABLE, "Tax payable"),
    (CUSTOMER_CREDIT, "Customer credit"),
    (RETAINED_EARNINGS, "Retained earnings"),
    (SALES, "Sales"),
    (SALES_RETURNS, "Sales returns"),
    (LATE_FEES, "Late fees"),
    (COST_OF_SALES, "Cost of sales"),
    (STOCK_ADJUSTMENTS, "Stock adjustments"),
    (PRICE_VARIANCE, "Purchase price variance"),
    (EXCHANGE, "Exchange differences"),
)

_CODE = re.compile(r"[1-7]\d{3}\Z")
_PERIOD = re.compile(r"\d{4}-(0[1-9]|1[0-2])\Z")

ASSET = "asset"
LIABILITY = "liability"
EQUITY = "equity"
INCOME = "income"
EXPENSE = "expense"
_KINDS = {"1": ASSET, "2": LIABILITY, "3": EQUITY, "4": INCOME, "5": EXPENSE, "6": EXPENSE, "7": EXPENSE}
# Kinds whose balance is normally a credit.
CREDIT_KINDS = (LIABILITY, EQUITY, INCOME)


def check_code(text):
    if not _CODE.match(text):
        raise CommandError("invalid account code %s" % text)
    return text


def check_period(text):
    if not _PERIOD.match(text):
        raise CommandError("invalid period %s" % text)
    return text


def period_of(date):
    """The month a date falls in, as ``YYYY-MM``."""
    return date.isoformat()[:7]


class Account:
    def __init__(self, code, name):
        self.code = code
        self.name = name
        self.kind = _KINDS[code[0]]

    def balance(self, debits, credits):
        """The balance in this account's normal direction."""
        return credits - debits if self.kind in CREDIT_KINDS else debits - credits


class EntryLine:
    def __init__(self, account, debit, credit):
        self.account = account
        self.debit = debit
        self.credit = credit


class Entry:
    def __init__(self, id, date, memo, lines):
        self.id = id
        self.date = date
        self.memo = memo
        self.lines = lines
        self.closes_year = None  # the year, for a year-end closing entry


class Books:
    def __init__(self):
        self._accounts = {}
        self.entries = []
        self.closed = set()  # periods (YYYY-MM)
        self.budgets = {}  # (account code, period) -> amount
        self.closed_years = {}  # year -> profit for the year
        for code, name in STANDARD_CHART:
            self._accounts[code] = Account(code, name)

    def add_account(self, code, name):
        if code in self._accounts:
            raise CommandError("account %s already exists" % code)
        self._accounts[code] = Account(code, name)

    def account(self, code):
        a = self._accounts.get(code)
        if a is None:
            raise CommandError("no account %s" % code)
        return a

    def accounts(self):
        return [self._accounts[k] for k in sorted(self._accounts)]

    def post(self, date, memo, debits, credits, into_closed=False):
        """Post an entry. ``debits`` and ``credits`` are [(account, amount)];
        zero amounts are dropped and nothing is posted if all are zero.
        Only the year-end close posts ``into_closed`` periods.
        Returns the entry or None."""
        lines = [EntryLine(a, amt, 0) for a, amt in debits if amt] + \
                [EntryLine(a, 0, amt) for a, amt in credits if amt]
        if not lines:
            return None
        if period_of(date) in self.closed and not into_closed:
            raise CommandError("period %s is closed" % period_of(date))
        for l in lines:
            self.account(l.account)
        if sum(l.debit for l in lines) != sum(l.credit for l in lines):
            raise AssertionError("unbalanced entry %r" % memo)
        e = Entry("J%05d" % (len(self.entries) + 1), date, memo, lines)
        self.entries.append(e)
        return e

    def periods(self):
        """Periods with entries or closed, in order."""
        return sorted({period_of(e.date) for e in self.entries} | self.closed)

    def entry_count(self, period):
        return sum(1 for e in self.entries if period_of(e.date) == period)

    def close(self, period, today):
        if period in self.closed:
            raise CommandError("period %s is already closed" % period)
        if period_of(today) <= period:
            raise CommandError("period %s is not over" % period)
        for p in self.periods():
            if p < period and p not in self.closed:
                raise CommandError("period %s is not closed" % p)
        self.closed.add(period)

    def balances(self, start=None, end=None, until=None, before_closing=False):
        """{account code: (debits, credits)} for accounts used in entries
        dated in periods ``start`` to ``end`` inclusive and on or before the
        date ``until`` (None: unbounded). With ``before_closing``, year-end
        closing entries are left out, giving figures as they were."""
        out = {}
        for e in self.entries:
            if before_closing and e.closes_year is not None:
                continue
            p = period_of(e.date)
            if (start is not None and p < start) or (end is not None and p > end):
                continue
            if until is not None and e.date > until:
                continue
            for l in e.lines:
                d, c = out.get(l.account, (0, 0))
                out[l.account] = (d + l.debit, c + l.credit)
        return out

    def close_year(self, year, today):
        """Move the year's income and expense balances to Retained earnings
        in one entry dated 31 December. Every month must be closed."""
        if year in self.closed_years:
            raise CommandError("year %d is already closed" % year)
        for m in range(1, 13):
            if "%04d-%02d" % (year, m) not in self.closed:
                raise CommandError("period %04d-%02d is not closed" % (year, m))
        start, end = "%04d-01" % year, "%04d-12" % year
        balances = self.balances(start, end, before_closing=True)
        debits, credits = [], []
        profit = 0
        for a in self.accounts():
            if a.kind not in (INCOME, EXPENSE) or a.code not in balances:
                continue
            d, c = balances[a.code]
            if d > c:
                credits.append((a.code, d - c))
            elif c > d:
                debits.append((a.code, c - d))
            profit += c - d
        if profit > 0:
            credits.append((RETAINED_EARNINGS, profit))
        elif profit < 0:
            debits.append((RETAINED_EARNINGS, -profit))
        import datetime
        e = self.post(datetime.date(year, 12, 31), "close year %d" % year, debits, credits,
                      into_closed=True)
        if e is not None:
            e.closes_year = year
        self.closed_years[year] = profit
        return profit

    def years(self):
        """Years with entries or closed, in order."""
        return sorted({e.date.year for e in self.entries} | set(self.closed_years))

    def year_profit(self, year):
        if year in self.closed_years:
            return self.closed_years[year]
        b = self.balances("%04d-01" % year, "%04d-12" % year, before_closing=True)
        return sum(a.balance(*b[a.code]) * (1 if a.kind == INCOME else -1)
                   for a in self.accounts() if a.kind in (INCOME, EXPENSE) and a.code in b)
