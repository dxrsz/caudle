use super::{Args, Command, Output};
use crate::domain::Depot;
use crate::domain::aging::BUCKETS;
use crate::domain::currency::in_currency;
use crate::domain::customer::customer_code;
use crate::domain::dunning::Dun;
use crate::error::Result;
use crate::money::Money;
use crate::table::{Align::*, Table};

pub fn register(cmds: &mut Vec<Command>) {
    cmds.push(Command::query("report credit", "report credit", credit));
    cmds.push(Command::query("report backorders", "report backorders", backorders));
    cmds.push(Command::query("report valuation", "report valuation", valuation));
    cmds.push(Command::query("report approvals", "report approvals", approvals));
    cmds.push(Command::change("dunning run", "dunning run", dunning_run));
    cmds.push(Command::query("report dunning", "report dunning", dunning));
    cmds.push(Command::query("report aging", "report aging [CUSTOMER]", aging));
}

fn aging(d: &mut Depot, a: &Args) -> Result<Output> {
    if let Some(code) = a.first() {
        let c = d.customer(code)?;
        let mut t = Table::new(&[("invoice", Left), ("due", Left), ("days late", Right), ("balance", Right)]);
        for id in d.unpaid_invoices(c.id) {
            let inv = &d.invoices[&id];
            let late = d.today.days_since(inv.due).max(0);
            t.row(vec![inv.code(), inv.due.to_string(), late.to_string(), inv.balance().to_string()]);
        }
        return Ok(t.render());
    }
    let mut cols = vec![("customer", Left), ("name", Left)];
    cols.extend(BUCKETS.iter().map(|b| (*b, Right)));
    cols.push(("total", Right));
    let mut t = Table::new(&cols);
    let mut sums = [Money::ZERO; 5];
    for c in d.customers.values() {
        let b = d.aging(c.id);
        let total: Money = b.iter().copied().sum();
        if total == Money::ZERO {
            continue;
        }
        let mut row = vec![c.code(), c.name.clone()];
        for (i, m) in b.iter().enumerate() {
            sums[i] += *m;
            row.push(m.to_string());
        }
        row.push(total.to_string());
        t.row(row);
    }
    if t.is_empty() {
        return Ok(t.render());
    }
    let mut row = vec!["TOTAL".to_string(), String::new()];
    row.extend(sums.iter().map(Money::to_string));
    row.push(sums.iter().copied().sum::<Money>().to_string());
    t.row(row);
    Ok(t.render())
}

fn credit(d: &mut Depot, _: &Args) -> Result<Output> {
    let mut t = Table::new(&[
        ("customer", Left),
        ("name", Left),
        ("limit", Right),
        ("owed", Right),
        ("on order", Right),
        ("headroom", Right),
        ("hold", Left),
    ]);
    for c in d.customers.values().filter(|c| c.limit > Money::ZERO || c.on_hold) {
        let (limit, headroom) = if c.limit > Money::ZERO {
            (c.limit.to_string(), (c.limit - d.exposure(c.id)).to_string())
        } else {
            ("-".to_string(), "-".to_string())
        };
        t.row(vec![
            c.code(),
            c.name.clone(),
            limit,
            d.owed(c.id).to_string(),
            d.on_order(c.id, None).to_string(),
            headroom,
            if c.on_hold { "on" } else { "off" }.to_string(),
        ]);
    }
    Ok(t.render())
}

fn backorders(d: &mut Depot, _: &Args) -> Result<Output> {
    let mut t = Table::new(&[("order", Left), ("customer", Left), ("wh", Left), ("sku", Left), ("waiting", Right)]);
    for o in d.orders.values().filter(|o| o.holds_reservation()) {
        for l in o.lines.iter().filter(|l| l.backorder() > 0) {
            t.row(vec![
                o.code(),
                customer_code(o.customer),
                o.warehouse.clone().unwrap_or_default(),
                l.sku.clone(),
                d.fmt_qty(&l.sku, l.backorder()),
            ]);
        }
    }
    Ok(t.render())
}

fn valuation(d: &mut Depot, _: &Args) -> Result<Output> {
    let mut t = Table::new(&[("wh", Left), ("sku", Left), ("on hand", Right), ("cost", Right), ("value", Right)]);
    let mut total = Money::ZERO;
    for ((wh, sku), q) in d.stock.iter().filter(|(_, q)| **q != 0) {
        let cost = d.products.get(sku).map_or(Money::ZERO, |p| p.cost);
        let value = cost * *q;
        total += value;
        t.row(vec![wh.clone(), sku.clone(), d.fmt_qty(sku, *q), cost.to_string(), value.to_string()]);
    }
    for (sku, q) in d.in_transit() {
        let cost = d.product_cost(&sku);
        let value = cost * q;
        total += value;
        t.row(vec!["(transit)".into(), sku.clone(), d.fmt_qty(&sku, q), cost.to_string(), value.to_string()]);
    }
    if t.is_empty() {
        return Ok(t.render());
    }
    t.row(vec!["TOTAL".into(), String::new(), String::new(), String::new(), total.to_string()]);
    Ok(t.render())
}

fn approvals(d: &mut Depot, _: &Args) -> Result<Output> {
    let mut t =
        Table::new(&[("order", Left), ("customer", Left), ("total", Right), ("submitted by", Left), ("date", Left)]);
    for o in d.orders.values().filter(|o| o.status == crate::domain::order::Status::Pending) {
        let (date, by) = o.submitted.clone().unwrap_or((o.created, String::new()));
        let total = crate::domain::currency::in_currency(d.order_totals(o).total, &o.currency);
        t.row(vec![o.code(), customer_code(o.customer), total, by, date.to_string()]);
    }
    Ok(t.render())
}

fn dunning_run(d: &mut Depot, _: &Args) -> Result<Output> {
    let done = d.run_dunning();
    if done.is_empty() {
        d.unchanged = true;
        return Ok(vec!["nothing to do".to_string()]);
    }
    Ok(done
        .iter()
        .map(|x| match x {
            Dun::FirstReminder { invoice } => {
                let inv = &d.invoices[invoice];
                format!("{} first reminder to {}", inv.code(), customer_code(inv.customer))
            }
            Dun::SecondReminder { invoice, fee_invoice } => {
                let inv = &d.invoices[invoice];
                let fee_inv = &d.invoices[fee_invoice];
                format!(
                    "{} second reminder to {}, late fee {} {}",
                    inv.code(),
                    customer_code(inv.customer),
                    fee_inv.code(),
                    in_currency(fee_inv.totals.total, &fee_inv.totals.currency)
                )
            }
            Dun::Hold { invoice } => {
                let inv = &d.invoices[invoice];
                format!("{}: {} put on hold", inv.code(), customer_code(inv.customer))
            }
        })
        .collect())
}

fn dunning(d: &mut Depot, _: &Args) -> Result<Output> {
    let mut t =
        Table::new(&[("invoice", Left), ("customer", Left), ("days", Right), ("level", Right), ("balance", Right)]);
    for inv in d.invoices.values() {
        let days = d.days_overdue(inv);
        if inv.balance() <= Money::ZERO || days <= 0 {
            continue;
        }
        t.row(vec![
            inv.code(),
            customer_code(inv.customer),
            days.to_string(),
            inv.dunning_level.to_string(),
            in_currency(inv.balance(), &inv.totals.currency),
        ]);
    }
    Ok(t.render())
}
