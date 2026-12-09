//! Double-entry books, kept automatically as things happen.

use std::collections::{BTreeMap, BTreeSet};

use super::{Depot, ids};
use crate::date::{Date, Month};
use crate::error::Result;
use crate::fail;
use crate::money::Money;

/// An account code: four digits.
pub type AccountCode = u16;

pub const CASH: AccountCode = 1000;
pub const RETAINED_EARNINGS: AccountCode = 3000;
pub const RECEIVABLES: AccountCode = 1100;
pub const INVENTORY: AccountCode = 1200;
pub const PAYABLES: AccountCode = 2000;
pub const TAX_PAYABLE: AccountCode = 2100;
pub const CUSTOMER_CREDIT: AccountCode = 2200;
pub const SALES: AccountCode = 4000;
pub const SALES_RETURNS: AccountCode = 4100;
pub const LATE_FEES: AccountCode = 4300;
pub const COST_OF_SALES: AccountCode = 5000;
pub const STOCK_ADJUSTMENTS: AccountCode = 5100;
pub const PRICE_VARIANCE: AccountCode = 5200;
pub const EXCHANGE: AccountCode = 7000;

/// The chart of accounts a fresh system starts with.
pub fn default_chart() -> BTreeMap<AccountCode, String> {
    [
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
    ]
    .into_iter()
    .map(|(c, n)| (c, n.to_string()))
    .collect()
}

pub fn parse_account_code(s: &str) -> Option<AccountCode> {
    if s.len() == 4 && s.bytes().all(|b| b.is_ascii_digit()) { s.parse().ok() } else { None }
}

#[derive(Debug, Clone)]
pub struct Posting {
    pub account: AccountCode,
    pub debit: Money,
    pub credit: Money,
}

#[derive(Debug, Clone)]
pub struct JournalEntry {
    pub id: u32,
    pub date: Date,
    pub memo: String,
    pub postings: Vec<Posting>,
    /// A year-end entry, moving profit to retained earnings; left out of
    /// profit and loss.
    pub closing: bool,
}

impl JournalEntry {
    pub fn code(&self) -> String {
        ids::JOURNAL.format(self.id)
    }
}

/// What an account is, by the first digit of its code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountKind {
    Asset,
    Liability,
    Equity,
    Income,
    Expense,
    Other,
}

pub fn account_kind(code: AccountCode) -> AccountKind {
    match code / 1000 {
        1 => AccountKind::Asset,
        2 => AccountKind::Liability,
        3 => AccountKind::Equity,
        4 => AccountKind::Income,
        5 | 6 => AccountKind::Expense,
        _ => AccountKind::Other,
    }
}

#[derive(Debug, Clone)]
pub struct Ledger {
    pub accounts: BTreeMap<AccountCode, String>,
    pub entries: Vec<JournalEntry>,
    pub closed: BTreeSet<Month>,
    /// Financial years closed.
    pub closed_years: BTreeSet<i64>,
}

impl Default for Ledger {
    fn default() -> Self {
        Ledger {
            accounts: default_chart(),
            entries: Vec::new(),
            closed: BTreeSet::new(),
            closed_years: BTreeSet::new(),
        }
    }
}

impl Ledger {
    /// Balance of an account: debits less credits.
    pub fn balance(&self, account: AccountCode) -> Money {
        self.balance_between(account, None, None)
    }

    /// Balance of an account from entries dated within the range (inclusive).
    pub fn balance_between(&self, account: AccountCode, from: Option<Date>, to: Option<Date>) -> Money {
        self.entries_between(from, to)
            .flat_map(|e| &e.postings)
            .filter(|p| p.account == account)
            .map(|p| p.debit - p.credit)
            .sum()
    }

    pub fn entries_between(&self, from: Option<Date>, to: Option<Date>) -> impl Iterator<Item = &JournalEntry> {
        self.entries.iter().filter(move |e| from.is_none_or(|f| e.date >= f) && to.is_none_or(|t| e.date <= t))
    }

    /// Accounts that have postings, in code order.
    pub fn used_accounts(&self) -> Vec<AccountCode> {
        self.used_accounts_between(None, None)
    }

    pub fn used_accounts_between(&self, from: Option<Date>, to: Option<Date>) -> Vec<AccountCode> {
        let v: BTreeSet<AccountCode> =
            self.entries_between(from, to).flat_map(|e| e.postings.iter().map(|p| p.account)).collect();
        v.into_iter().collect()
    }

    /// Months that have entries or are closed, with how many entries.
    pub fn months(&self) -> BTreeMap<Month, usize> {
        let mut m: BTreeMap<Month, usize> = self.closed.iter().map(|c| (*c, 0)).collect();
        for e in &self.entries {
            *m.entry(Month::of(e.date)).or_insert(0) += 1;
        }
        m
    }

    /// Balance of an account over a range, leaving out year-end entries:
    /// what profit and loss reports.
    pub fn trading_balance_between(&self, account: AccountCode, from: Option<Date>, to: Option<Date>) -> Money {
        self.entries_between(from, to)
            .filter(|e| !e.closing)
            .flat_map(|e| &e.postings)
            .filter(|p| p.account == account)
            .map(|p| p.debit - p.credit)
            .sum()
    }

    pub fn is_closed(&self, m: Month) -> bool {
        self.closed.contains(&m)
    }
}

impl Depot {
    pub fn account(&self, code: &str) -> Result<AccountCode> {
        match parse_account_code(code).filter(|c| self.ledger.accounts.contains_key(c)) {
            Some(c) => Ok(c),
            None => fail!("no account {code}"),
        }
    }

    pub fn add_account(&mut self, code: &str, name: String) -> Result<AccountCode> {
        let Some(c) = parse_account_code(code) else {
            fail!("invalid account code {code}");
        };
        if self.ledger.accounts.contains_key(&c) {
            fail!("account {code} already exists");
        }
        self.made(code.to_string());
        self.ledger.accounts.insert(c, name);
        Ok(c)
    }

    /// Posts a balanced entry: debits first, then credits, in the order
    /// given. Zero amounts are left out; an entry with nothing in it is not
    /// posted. Returns the entry id, if one was posted.
    pub fn post(
        &mut self,
        memo: impl Into<String>,
        debits: &[(AccountCode, Money)],
        credits: &[(AccountCode, Money)],
    ) -> Option<u32> {
        let dr: Money = debits.iter().map(|d| d.1).sum();
        let cr: Money = credits.iter().map(|c| c.1).sum();
        debug_assert_eq!(dr, cr, "unbalanced journal entry");
        let mut postings = Vec::new();
        for &(account, m) in debits.iter().filter(|d| d.1 != Money::ZERO) {
            postings.push(Posting { account, debit: m, credit: Money::ZERO });
        }
        for &(account, m) in credits.iter().filter(|c| c.1 != Money::ZERO) {
            postings.push(Posting { account, debit: Money::ZERO, credit: m });
        }
        if postings.is_empty() {
            return None;
        }
        let id = self.ledger.entries.len() as u32 + 1;
        self.ledger.entries.push(JournalEntry { id, date: self.today, memo: memo.into(), postings, closing: false });
        Some(id)
    }

    /// Posts an entry whose sides may differ only because amounts were
    /// converted at different rates: the difference goes to Exchange
    /// differences, after the other lines on its side.
    pub fn post_fx(
        &mut self,
        memo: impl Into<String>,
        debits: &[(AccountCode, Money)],
        credits: &[(AccountCode, Money)],
    ) -> Option<u32> {
        let diff: Money = debits.iter().map(|d| d.1).sum::<Money>() - credits.iter().map(|c| c.1).sum::<Money>();
        let (mut dr, mut cr) = (debits.to_vec(), credits.to_vec());
        if diff > Money::ZERO {
            cr.push((EXCHANGE, diff));
        } else if diff < Money::ZERO {
            dr.push((EXCHANGE, -diff));
        }
        self.post(memo, &dr, &cr)
    }

    /// Posts by hand, optionally into another month that is not closed.
    pub fn post_manual(
        &mut self,
        debit: AccountCode,
        credit: AccountCode,
        amount: Money,
        memo: String,
        date: Option<Date>,
    ) -> Result<u32> {
        let date = date.unwrap_or(self.today);
        let m = Month::of(date);
        if self.ledger.is_closed(m) {
            fail!("period {m} is closed");
        }
        let id = self.post(memo, &[(debit, amount)], &[(credit, amount)]).expect("non-zero amount");
        self.ledger.entries.last_mut().expect("just posted").date = date;
        self.made(ids::JOURNAL.format(id));
        Ok(id)
    }

    /// Closes a month: it must be over, and every earlier month with
    /// entries must already be closed.
    pub fn close_period(&mut self, m: Month) -> Result<()> {
        if self.ledger.is_closed(m) {
            fail!("period {m} is already closed");
        }
        if self.today <= m.last_day() {
            fail!("period {m} is not over");
        }
        if let Some(open) = self.ledger.months().keys().find(|&&e| e < m && !self.ledger.is_closed(e)) {
            fail!("period {open} is not closed");
        }
        self.ledger.closed.insert(m);
        Ok(())
    }
}

impl Depot {
    /// Income less expenses for a range, leaving out year-end entries.
    pub fn trading_profit(&self, from: Option<Date>, to: Option<Date>) -> Money {
        self.ledger
            .used_accounts_between(from, to)
            .into_iter()
            .filter(|a| matches!(account_kind(*a), AccountKind::Income | AccountKind::Expense))
            .map(|a| -self.ledger.trading_balance_between(a, from, to))
            .sum()
    }

    /// Closes a financial year: every month must be closed. One entry dated
    /// 31 December moves each income and expense account's balance for the
    /// year to retained earnings. Returns the year's profit.
    pub fn close_year(&mut self, year: i64) -> Result<Money> {
        if self.ledger.closed_years.contains(&year) {
            fail!("year {year} is already closed");
        }
        for month in 1..=12 {
            let m = Month { year, month };
            if !self.ledger.is_closed(m) {
                fail!("period {m} is not closed");
            }
        }
        let (from, to) = (Month { year, month: 1 }.first_day(), Month { year, month: 12 }.last_day());
        let (mut debits, mut credits) = (Vec::new(), Vec::new());
        let mut profit = Money::ZERO;
        for a in self.ledger.used_accounts_between(Some(from), Some(to)) {
            if !matches!(account_kind(a), AccountKind::Income | AccountKind::Expense) {
                continue;
            }
            let b = self.ledger.trading_balance_between(a, Some(from), Some(to));
            profit -= b;
            if b > Money::ZERO {
                credits.push((a, b));
            } else if b < Money::ZERO {
                debits.push((a, -b));
            }
        }
        if profit > Money::ZERO {
            credits.push((RETAINED_EARNINGS, profit));
        } else if profit < Money::ZERO {
            debits.push((RETAINED_EARNINGS, -profit));
        }
        if let Some(id) = self.post(format!("year close {year}"), &debits, &credits) {
            let e = self.ledger.entries.iter_mut().find(|e| e.id == id).expect("just posted");
            e.date = to;
            e.closing = true;
        }
        self.ledger.closed_years.insert(year);
        Ok(profit)
    }
}
