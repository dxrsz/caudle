use super::{Args, Command, Output, args, render};
use crate::domain::Depot;
use crate::domain::currency::in_currency;
use crate::domain::customer::customer_code;
use crate::error::Result;
use crate::table::{Align::*, Table};

pub fn register(cmds: &mut Vec<Command>) {
    cmds.push(Command::change("payment receive", "payment receive CUSTOMER AMOUNT [INVOICE]", receive));
    cmds.push(Command::query("payment list", "payment list [CUSTOMER]", list));
}

fn receive(d: &mut Depot, a: &Args) -> Result<Output> {
    d.customer(&a[0])?;
    let amount = args::positive_money(&a[1])?;
    let id = d.receive_payment(&a[0], amount, a.get(2).map(String::as_str))?;
    let p = &d.payments[&id];
    let allocs = render::allocations(d, &p.allocations, &p.currency);
    Ok(vec![format!("{} received {}: {allocs}", p.code(), in_currency(p.amount, &p.currency))])
}

fn list(d: &mut Depot, a: &Args) -> Result<Output> {
    let only = match a.first() {
        Some(c) => Some(d.customer(c)?.id),
        None => None,
    };
    let mut t = Table::new(&[("payment", Left), ("customer", Left), ("date", Left), ("amount", Right)]);
    for p in d.payments.values().filter(|p| only.is_none_or(|c| c == p.customer)) {
        t.row(vec![p.code(), customer_code(p.customer), p.date.to_string(), in_currency(p.amount, &p.currency)]);
    }
    Ok(t.render())
}
