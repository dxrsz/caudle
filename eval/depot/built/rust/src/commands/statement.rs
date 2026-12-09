use super::{Args, Command, Output};
use crate::date::Date;
use crate::domain::Depot;
use crate::domain::currency::in_currency;
use crate::error::Result;
use crate::fail;
use crate::money::Money;
use crate::table::{Align::*, Table};

pub fn register(cmds: &mut Vec<Command>) {
    cmds.push(Command::query("statement", "statement CUSTOMER [FROM TO]", statement));
}

fn statement(d: &mut Depot, a: &Args) -> Result<Output> {
    let c = d.customer(&a[0])?;
    let range = match &a[1..] {
        [] => None,
        [from, to] => Some((Date::parse(from)?, Date::parse(to)?)),
        _ => fail!("usage: statement CUSTOMER [FROM TO]"),
    };
    let cur = c.currency.as_str();
    let m = |x: Money| in_currency(x, cur);
    let mut out = vec![format!("statement: {} {}", c.code(), c.name)];
    let lines = d.statement_lines(c.id);
    let mut balance = Money::ZERO;
    match range {
        None => out.push("period: all".into()),
        Some((from, to)) => {
            out.push(format!("period: {from} to {to}"));
            balance = lines.iter().filter(|l| l.date < from).map(|l| l.change()).sum();
            out.push(format!("opening balance: {}", m(balance)));
        }
    }
    let mut t = Table::new(&[
        ("date", Left),
        ("ref", Left),
        ("detail", Left),
        ("charge", Right),
        ("payment", Right),
        ("balance", Right),
    ]);
    let blank = |x: Money| if x == Money::ZERO { String::new() } else { m(x) };
    for l in lines.iter().filter(|l| range.is_none_or(|(f, t)| l.date >= f && l.date <= t)) {
        balance += l.change();
        t.row(vec![
            l.date.to_string(),
            l.reference.clone(),
            l.detail.clone(),
            blank(l.charge),
            blank(l.payment),
            m(balance),
        ]);
    }
    out.extend(t.render());
    out.push(format!("owed: {}", m(d.owed(c.id))));
    out.push(format!("overdue: {}", m(d.overdue(c.id))));
    out.push(format!("credit: {}", m(d.credit(c.id))));
    Ok(out)
}
