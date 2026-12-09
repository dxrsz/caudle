use super::{Args, Command, Output, render};
use crate::domain::Depot;
use crate::domain::currency::in_currency;
use crate::domain::customer::customer_code;
use crate::error::Result;
use crate::money::Money;
use crate::table::{Align::*, Table};

pub fn register(cmds: &mut Vec<Command>) {
    cmds.push(Command::query("invoice show", "invoice show ID", show));
    cmds.push(Command::query("invoice list", "invoice list [CUSTOMER]", list));
}

fn show(d: &mut Depot, a: &Args) -> Result<Output> {
    let inv = d.invoice(&a[0])?;
    let cname = d.customers.get(&inv.customer).map(|c| c.name.as_str()).unwrap_or("");
    let mut out = vec![
        format!("invoice: {}", inv.code()),
        format!("order: {}", d.order_ref(inv.order)),
        format!("customer: {} {}", customer_code(inv.customer), cname),
        format!("date: {}", inv.date),
        format!("due: {}", inv.due),
    ];
    out.extend(render::lines_table(&inv.lines, &inv.totals.currency));
    out.extend(render::closing(&inv.totals));
    let cur = inv.totals.currency.as_str();
    out.push(format!("paid: {}", in_currency(inv.paid, cur)));
    if inv.credited != Money::ZERO {
        out.push(format!("credited: {}", in_currency(inv.credited, cur)));
    }
    out.push(format!("balance: {}", in_currency(inv.balance(), cur)));
    if inv.dunning_level > 0 {
        out.push(format!("dunning level: {}", inv.dunning_level));
    }
    out.extend(d.annotation_lines("invoice", &inv.code()));
    Ok(out)
}

fn list(d: &mut Depot, a: &Args) -> Result<Output> {
    let only = match a.first() {
        Some(c) => Some(d.customer(c)?.id),
        None => None,
    };
    let mut t = Table::new(&[
        ("invoice", Left),
        ("order", Left),
        ("customer", Left),
        ("date", Left),
        ("due", Left),
        ("total", Right),
        ("balance", Right),
        ("status", Left),
    ]);
    for inv in d.invoices.values().filter(|i| only.is_none_or(|c| c == i.customer)) {
        t.row(vec![
            inv.code(),
            d.order_ref(inv.order),
            customer_code(inv.customer),
            inv.date.to_string(),
            inv.due.to_string(),
            in_currency(inv.totals.total, &inv.totals.currency),
            in_currency(inv.balance(), &inv.totals.currency),
            inv.status(d.today).as_str().to_string(),
        ]);
    }
    Ok(t.render())
}
