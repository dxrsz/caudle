use super::{Args, Command, Output, args};
use crate::date::{Date, Month};
use crate::domain::Depot;
use crate::error::Result;
use crate::fail;
use crate::money::Money;
use crate::table::{Align::*, Table};

pub fn register(cmds: &mut Vec<Command>) {
    cmds.push(Command::query("ledger journal", "ledger journal [ACCOUNT]", journal));
    cmds.push(Command::query("ledger trial", "ledger trial", trial));
    cmds.push(Command::change("ledger account", "ledger account add CODE NAME", account));
    cmds.push(Command::change("ledger post", "ledger post DEBIT_ACCOUNT CREDIT_ACCOUNT AMOUNT MEMO [DATE]", post));
    cmds.push(Command::change("period close", "period close YYYY-MM", period_close));
    cmds.push(Command::query("period list", "period list", period_list));
}

fn money_cell(m: Money) -> String {
    if m == Money::ZERO { String::new() } else { m.to_string() }
}

fn journal(d: &mut Depot, a: &Args) -> Result<Output> {
    let only = a.first().map(|c| d.account(c)).transpose()?;
    let mut t = Table::new(&[
        ("entry", Left),
        ("date", Left),
        ("account", Left),
        ("debit", Right),
        ("credit", Right),
        ("memo", Left),
    ]);
    for e in &d.ledger.entries {
        for p in e.postings.iter().filter(|p| only.is_none_or(|o| o == p.account)) {
            t.row(vec![
                e.code(),
                e.date.to_string(),
                p.account.to_string(),
                money_cell(p.debit),
                money_cell(p.credit),
                e.memo.clone(),
            ]);
        }
    }
    Ok(t.render())
}

fn trial(d: &mut Depot, _: &Args) -> Result<Output> {
    let mut t = Table::new(&[("account", Left), ("name", Left), ("debit", Right), ("credit", Right)]);
    let (mut dr, mut cr) = (Money::ZERO, Money::ZERO);
    for code in d.ledger.used_accounts() {
        let b = d.ledger.balance(code);
        let (dc, cc) = if b >= Money::ZERO {
            dr += b;
            (b.to_string(), String::new())
        } else {
            cr += -b;
            (String::new(), (-b).to_string())
        };
        t.row(vec![code.to_string(), d.ledger.accounts[&code].clone(), dc, cc]);
    }
    if t.is_empty() {
        return Ok(t.render());
    }
    t.row(vec!["TOTAL".into(), String::new(), dr.to_string(), cr.to_string()]);
    Ok(t.render())
}

fn account(d: &mut Depot, a: &Args) -> Result<Output> {
    if a[0] != "add" {
        fail!("usage: ledger account add CODE NAME");
    }
    let name = args::name(&a[2])?;
    d.add_account(&a[1], name)?;
    Ok(vec![format!("added {}", a[1])])
}

fn post(d: &mut Depot, a: &Args) -> Result<Output> {
    let dr = d.account(&a[0])?;
    let cr = d.account(&a[1])?;
    let amount = args::positive_money(&a[2])?;
    if dr == cr {
        fail!("debit and credit accounts are the same");
    }
    let date = a.get(4).map(|s| Date::parse(s)).transpose()?;
    let id = d.post_manual(dr, cr, amount, a[3].clone(), date)?;
    Ok(vec![format!("posted {}", crate::domain::ids::JOURNAL.format(id))])
}

fn period_close(d: &mut Depot, a: &Args) -> Result<Output> {
    let m = Month::parse(&a[0])?;
    d.close_period(m)?;
    Ok(vec![format!("closed {m}")])
}

fn period_list(d: &mut Depot, _: &Args) -> Result<Output> {
    let mut t = Table::new(&[("period", Left), ("entries", Right), ("status", Left)]);
    for (m, n) in d.ledger.months() {
        let status = if d.ledger.is_closed(m) { "closed" } else { "open" };
        t.row(vec![m.to_string(), n.to_string(), status.to_string()]);
    }
    Ok(t.render())
}
