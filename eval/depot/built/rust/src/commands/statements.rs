//! Financial statements: profit and loss, and the balance sheet.

use super::{Args, Command, Output};
use crate::date::{Date, Month};
use crate::domain::Depot;
use crate::domain::ledger::{AccountCode, AccountKind, account_kind};
use crate::error::Result;
use crate::money::Money;
use crate::table::{Align::*, Table};

pub fn register(cmds: &mut Vec<Command>) {
    cmds.push(Command::query("report pnl", "report pnl [FROM TO]", pnl));
    cmds.push(Command::query("report balance", "report balance", balance));
    cmds.push(Command::change("year close", "year close YYYY", year_close));
    cmds.push(Command::query("year list", "year list", year_list));
}

fn statement_table() -> Table {
    Table::new(&[("account", Left), ("name", Left), ("amount", Right)])
}

fn total_row(t: &mut Table, label: &str, m: Money) {
    t.row(vec![String::new(), label.to_string(), m.to_string()]);
}

/// Adds a row per used account of a kind, signed so that the account's
/// natural side is positive; returns their sum.
fn section(
    d: &Depot,
    t: &mut Table,
    kind: AccountKind,
    credit_normal: bool,
    from: Option<Date>,
    to: Option<Date>,
    trading: bool,
) -> Money {
    let mut sum = Money::ZERO;
    let accounts: Vec<AccountCode> =
        d.ledger.used_accounts_between(from, to).into_iter().filter(|&c| account_kind(c) == kind).collect();
    for code in accounts {
        let b = if trading {
            d.ledger.trading_balance_between(code, from, to)
        } else {
            d.ledger.balance_between(code, from, to)
        };
        let amount = if credit_normal { -b } else { b };
        sum += amount;
        t.row(vec![code.to_string(), d.ledger.accounts[&code].clone(), amount.to_string()]);
    }
    sum
}

/// Income less expenses for entries in the range.
pub fn profit(d: &Depot, from: Option<Date>, to: Option<Date>) -> Money {
    let mut p = Money::ZERO;
    for code in d.ledger.used_accounts_between(from, to) {
        let b = d.ledger.balance_between(code, from, to);
        match account_kind(code) {
            AccountKind::Income | AccountKind::Expense => p -= b,
            _ => {}
        }
    }
    p
}

fn pnl(d: &mut Depot, a: &Args) -> Result<Output> {
    let (from, to) = if a.is_empty() {
        (None, None)
    } else {
        (Some(Month::parse(&a[0])?.first_day()), Some(Month::parse(&a[1])?.last_day()))
    };
    let mut t = statement_table();
    let income = section(d, &mut t, AccountKind::Income, true, from, to, true);
    total_row(&mut t, "total income", income);
    let expenses = section(d, &mut t, AccountKind::Expense, false, from, to, true);
    total_row(&mut t, "total expenses", expenses);
    total_row(&mut t, "profit", income - expenses);
    Ok(t.render())
}

fn balance(d: &mut Depot, _: &Args) -> Result<Output> {
    let to = Some(d.today);
    let mut t = statement_table();
    let assets = section(d, &mut t, AccountKind::Asset, false, None, to, false);
    total_row(&mut t, "total assets", assets);
    let liabilities = section(d, &mut t, AccountKind::Liability, true, None, to, false);
    total_row(&mut t, "total liabilities", liabilities);
    let mut equity = section(d, &mut t, AccountKind::Equity, true, None, to, false);
    // Closed years' profit is in retained earnings; what is left in income
    // and expenses is the profit since the last year end.
    let retained = profit(d, None, to);
    total_row(&mut t, "profit this year", retained);
    equity += retained;
    total_row(&mut t, "total equity", equity);
    total_row(&mut t, "total liabilities and equity", liabilities + equity);
    Ok(t.render())
}

fn year_close(d: &mut Depot, a: &Args) -> Result<Output> {
    let year: i64 = match a[0].parse() {
        Ok(y) if a[0].len() == 4 && a[0].bytes().all(|b| b.is_ascii_digit()) => y,
        _ => crate::fail!("invalid year {}", a[0]),
    };
    let profit = d.close_year(year)?;
    Ok(vec![format!("closed {year}: profit {profit} to retained earnings")])
}

fn year_list(d: &mut Depot, _: &Args) -> Result<Output> {
    let mut years: Vec<i64> = d.ledger.entries.iter().map(|e| e.date.ymd().0).collect();
    years.extend(d.ledger.closed_years.iter().copied());
    years.sort();
    years.dedup();
    let mut t = Table::new(&[("year", Left), ("status", Left), ("profit", Right)]);
    for y in years {
        let (from, to) = (Month { year: y, month: 1 }.first_day(), Month { year: y, month: 12 }.last_day());
        let status = if d.ledger.closed_years.contains(&y) { "closed" } else { "open" };
        t.row(vec![y.to_string(), status.to_string(), d.trading_profit(Some(from), Some(to)).to_string()]);
    }
    Ok(t.render())
}
