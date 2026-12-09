//! `dashboard`: the state of the business at a glance.

use super::{Args, Command, Output};
use crate::date::Month;
use crate::domain::order::Status;
use crate::domain::{Depot, ledger};
use crate::error::Result;
use crate::money::Money;
use crate::table::{Align::*, Table};

pub fn register(cmds: &mut Vec<Command>) {
    cmds.push(Command::query("dashboard", "dashboard", dashboard));
}

const STATUSES: [Status; 7] = [
    Status::Draft,
    Status::Pending,
    Status::Approved,
    Status::Confirmed,
    Status::PartShipped,
    Status::Shipped,
    Status::Cancelled,
];

/// Net sales in a month: invoices dated in it, less credit notes.
fn sales(d: &Depot, m: Month) -> Money {
    let invoiced: Money =
        d.invoices.values().filter(|i| Month::of(i.date) == m).map(|i| i.rate.to_base(i.totals.net)).sum();
    let credited: Money = d
        .returns
        .values()
        .filter(|r| Month::of(r.date) == m)
        .map(|r| d.rate_on(&r.currency, r.date).to_base(r.net))
        .sum();
    invoiced - credited
}

fn dashboard(d: &mut Depot, _: &Args) -> Result<Output> {
    let mut out = vec![format!("date: {} {}", d.today, d.today.weekday_name())];

    let counts: Vec<String> = STATUSES
        .iter()
        .filter_map(|s| {
            let n = d.orders.values().filter(|o| o.status == *s).count();
            (n > 0).then(|| format!("{s} {n}"))
        })
        .collect();
    out.push(format!("orders: {}", if counts.is_empty() { "none".to_string() } else { counts.join(", ") }));

    let this = Month::of(d.today);
    out.push(format!("sales this month: {}", sales(d, this)));
    out.push(format!("sales last month: {}", sales(d, this.minus(1))));

    let owed: Money = d.invoices.values().map(|i| i.rate.to_base(i.balance())).sum();
    let overdue: Money = d
        .invoices
        .values()
        .filter(|i| d.today > i.due && i.balance() > Money::ZERO)
        .map(|i| i.rate.to_base(i.balance()))
        .sum();
    out.push(format!("owed: {owed}"));
    out.push(format!("overdue: {overdue}"));

    let value: Money = d.stock.iter().map(|((_, sku), q)| d.product_cost(sku) * *q).sum();
    out.push(format!("stock value: {value}"));
    out.push(format!("below reorder: {}", d.reorder_suggestions().len()));
    let waiting = d
        .orders
        .values()
        .filter(|o| o.holds_reservation())
        .flat_map(|o| o.lines.iter())
        .filter(|l| l.backorder() > 0)
        .count();
    out.push(format!("backorders waiting: {waiting}"));
    let pending = d.orders.values().filter(|o| o.status == Status::Pending).count();
    out.push(format!("awaiting approval: {pending}"));
    out.push(format!("cash: {}", d.ledger.balance(ledger::CASH)));

    let mut owing: Vec<(Money, u32)> =
        d.customers.values().map(|c| (d.owed(c.id), c.id)).filter(|(m, _)| *m > Money::ZERO).collect();
    owing.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    let mut t = Table::new(&[("customer", Left), ("name", Left), ("owed", Right)]);
    for (m, id) in owing.into_iter().take(5) {
        let c = &d.customers[&id];
        t.row(vec![c.code(), c.name.clone(), crate::domain::currency::in_currency(m, &c.currency)]);
    }
    out.extend(t.render());
    Ok(out)
}
