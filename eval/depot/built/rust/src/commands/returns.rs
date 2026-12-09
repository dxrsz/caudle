use super::{Args, Command, Output, render};
use crate::domain::Depot;
use crate::domain::currency::in_currency;
use crate::domain::returns::Reason;
use crate::error::Result;
use crate::table::{Align::*, Table};

pub fn register(cmds: &mut Vec<Command>) {
    cmds.push(Command::change("return create", "return create ORDER SKU QTY REASON [WH]", create));
    cmds.push(Command::query("return list", "return list [CUSTOMER]", list));
}

fn create(d: &mut Depot, a: &Args) -> Result<Output> {
    d.order(&a[0])?;
    let qty = d.parse_qty(&a[1], &a[2])?;
    let reason = Reason::parse(&a[3])?;
    let wh = a.get(4).map(String::as_str);
    if let Some(w) = wh {
        d.warehouse(w)?;
    }
    let id = d.create_return(&a[0], &a[1], qty, reason, wh)?;
    let r = &d.returns[&id];
    let allocs = render::allocations(d, &r.allocations, &r.currency);
    Ok(vec![format!("{} credit {}: {allocs}", r.code(), in_currency(r.value, &r.currency))])
}

fn list(d: &mut Depot, a: &Args) -> Result<Output> {
    let only = match a.first() {
        Some(c) => Some(d.customer(c)?.id),
        None => None,
    };
    let mut t = Table::new(&[
        ("return", Left),
        ("order", Left),
        ("sku", Left),
        ("qty", Right),
        ("reason", Left),
        ("date", Left),
        ("value", Right),
    ]);
    for r in d.returns.values().filter(|r| only.is_none_or(|c| c == r.customer)) {
        t.row(vec![
            r.code(),
            d.order_code(r.order),
            r.sku.clone(),
            d.fmt_qty(&r.sku, r.qty),
            r.reason.to_string(),
            r.date.to_string(),
            in_currency(r.value, &r.currency),
        ]);
    }
    Ok(t.render())
}
