use super::{Args, Command, Output, args, render};
use crate::domain::Depot;
use crate::domain::currency::in_currency;
use crate::domain::customer::customer_code;
use crate::domain::fulfilment::Source;
use crate::error::Result;
use crate::fail;
use crate::money::Money;
use crate::table::{Align::*, Table};

const CONFIRM_USAGE: &str = "order confirm ORDER WH [partial] | order confirm ORDER any";

pub fn register(cmds: &mut Vec<Command>) {
    cmds.push(Command::change("order new", "order new CUSTOMER", new));
    cmds.push(Command::change("order add", "order add ORDER SKU QTY", add));
    cmds.push(Command::change("order remove", "order remove ORDER SKU", remove));
    cmds.push(Command::change("order confirm", CONFIRM_USAGE, confirm));
    cmds.push(Command::change("order ship", "order ship ORDER [WH]", ship));
    cmds.push(Command::change("order cancel", "order cancel ORDER", cancel));
    cmds.push(Command::change("order discount", "order discount ORDER CODE|none", discount));
    cmds.push(Command::change("order linediscount", "order linediscount ORDER SKU PERCENT", line_discount));
    cmds.push(Command::query("order margin", "order margin ORDER", margin));
    cmds.push(Command::change("order carrier", "order carrier ORDER CODE|none", carrier));
    cmds.push(Command::query("order quote", "order quote ORDER", quote));
    cmds.push(Command::query("order eta", "order eta ORDER", eta));
    cmds.push(Command::change("order submit", "order submit ORDER", submit));
    cmds.push(Command::change("order approve", "order approve ORDER", approve));
    cmds.push(Command::change("order reject", "order reject ORDER REASON", reject));
    cmds.push(Command::query("order show", "order show ORDER", show));
    cmds.push(Command::query("order list", "order list [CUSTOMER]", list));
}

fn new(d: &mut Depot, a: &Args) -> Result<Output> {
    let id = d.new_order(&a[0])?;
    Ok(vec![format!("added {}", d.orders[&id].code())])
}

fn add(d: &mut Depot, a: &Args) -> Result<Output> {
    d.order(&a[0])?;
    d.product(&a[1])?;
    let qty = d.parse_qty(&a[1], &a[2])?;
    let n = d.add_to_order(&a[0], &a[1], qty)?;
    Ok(vec![format!("{} {} qty {}", a[0], a[1], d.fmt_qty(&a[1], n))])
}

fn remove(d: &mut Depot, a: &Args) -> Result<Output> {
    d.remove_from_order(&a[0], &a[1])?;
    Ok(vec![format!("removed {} from {}", a[1], a[0])])
}

fn show(d: &mut Depot, a: &Args) -> Result<Output> {
    let o = d.order(&a[0])?;
    let c = &d.customers[&o.customer];
    let mut out = vec![format!("order: {}", o.code()), format!("customer: {} {}", c.code(), c.name)];
    out.push(format!("status: {}", o.status));
    if o.warehouse.is_some() {
        out.push(format!("warehouse: {}", o.warehouses().join(", ")));
    }
    out.push(format!("created: {}", o.created));
    if let Some((date, by)) = &o.submitted {
        out.push(format!("submitted: {date} by {by}"));
    }
    if let Some((date, by)) = &o.approved {
        out.push(format!("approved: {date} by {by}"));
    }
    if let Some(reason) = &o.rejected {
        out.push(format!("rejected: {reason}"));
    }
    if let Some(dt) = o.confirmed {
        out.push(format!("confirmed: {dt}"));
    }
    if let Some(dt) = o.shipped {
        out.push(format!("shipped: {dt}"));
    }
    out.extend(render::lines_table(&d.doc_lines(o), &o.currency));
    // An order filled from several warehouses shows each one's part.
    let whs = o.warehouses();
    if whs.len() > 1 {
        let mut t = Table::new(&[("wh", Left), ("sku", Left), ("reserved", Right), ("shipped", Right)]);
        for wh in &whs {
            for l in &o.lines {
                if let Some(p) = l.split.iter().find(|p| &p.wh == wh) {
                    t.row(vec![wh.clone(), l.sku.clone(), d.fmt_qty(&l.sku, p.reserved), d.fmt_qty(&l.sku, p.shipped)]);
                }
            }
        }
        out.extend(t.render());
    }
    out.extend(render::closing(&d.order_totals(o)));
    out.extend(d.annotation_lines("order", &o.code()));
    Ok(out)
}

fn list(d: &mut Depot, a: &Args) -> Result<Output> {
    let only = match a.first() {
        Some(c) => Some(d.customer(c)?.id),
        None => None,
    };
    let mut t = Table::new(&[
        ("order", Left),
        ("customer", Left),
        ("lines", Right),
        ("total", Right),
        ("status", Left),
        ("created", Left),
    ]);
    for o in d.orders.values().filter(|o| only.is_none_or(|c| c == o.customer)) {
        t.row(vec![
            o.code(),
            customer_code(o.customer),
            o.lines.len().to_string(),
            in_currency(d.order_totals(o).total, &o.currency),
            o.status.to_string(),
            o.created.to_string(),
        ]);
    }
    Ok(t.render())
}

fn confirm(d: &mut Depot, a: &Args) -> Result<Output> {
    d.order(&a[0])?;
    if a[1] == "any" {
        if a.len() > 2 {
            fail!("usage: {CONFIRM_USAGE}");
        }
        let used = d.confirm_order(&a[0], Source::Any)?;
        return Ok(vec![format!("{} confirmed from {}", a[0], used.join(", "))]);
    }
    let partial = match a.get(2).map(String::as_str) {
        None => false,
        Some("partial") => true,
        Some(other) => fail!("expected partial, got {other}"),
    };
    d.confirm_order(&a[0], Source::One { wh: &a[1], partial })?;
    Ok(vec![format!("{} confirmed", a[0])])
}

fn ship(d: &mut Depot, a: &Args) -> Result<Output> {
    let several = d.order(&a[0])?.warehouses().len() > 1;
    let only = a.get(1).map(String::as_str);
    if let Some(wh) = only {
        d.warehouse(wh)?;
    }
    let done = d.ship_order(&a[0], only)?;
    Ok(done
        .into_iter()
        .map(|(wh, inv, status)| {
            let from = if several { format!(" from {wh}") } else { String::new() };
            format!("{} {status}, invoice {}{from}", a[0], d.invoice_code(inv))
        })
        .collect())
}

fn cancel(d: &mut Depot, a: &Args) -> Result<Output> {
    d.cancel_order(&a[0])?;
    Ok(vec![format!("{} cancelled", a[0])])
}

fn discount(d: &mut Depot, a: &Args) -> Result<Output> {
    let code = if a[1] == "none" { None } else { Some(a[1].as_str()) };
    d.set_order_discount(&a[0], code)?;
    Ok(vec![format!("{} discount {}", a[0], a[1])])
}

fn line_discount(d: &mut Depot, a: &Args) -> Result<Output> {
    d.order(&a[0])?;
    let pct = args::percent(&a[2])?;
    d.set_line_discount(&a[0], &a[1], pct)?;
    Ok(vec![format!("{} {} discount {}%", a[0], a[1], pct)])
}

fn margin(d: &mut Depot, a: &Args) -> Result<Output> {
    let o = d.order(&a[0])?;
    let mut t = Table::new(&[("sku", Left), ("qty", Right), ("net", Right), ("cost", Right), ("margin", Right)]);
    let (mut net_sum, mut cost_sum) = (Money::ZERO, Money::ZERO);
    for l in o.lines.iter().filter(|l| l.shipped > 0) {
        let (_, net, _) = d.invoiced(o.id, &l.sku);
        net_sum += net;
        cost_sum += l.shipped_cost;
        t.row(vec![
            l.sku.clone(),
            d.fmt_qty(&l.sku, l.shipped),
            net.to_string(),
            l.shipped_cost.to_string(),
            (net - l.shipped_cost).to_string(),
        ]);
    }
    let mut out = t.render();
    if t.is_empty() {
        return Ok(out);
    }
    let m = net_sum - cost_sum;
    out.push(format!("net: {net_sum}"));
    out.push(format!("cost: {cost_sum}"));
    out.push(format!("margin: {m} ({})", render::percent_1dp(m, net_sum)));
    Ok(out)
}

fn carrier(d: &mut Depot, a: &Args) -> Result<Output> {
    let code = if a[1] == "none" { None } else { Some(a[1].as_str()) };
    d.set_order_carrier(&a[0], code)?;
    Ok(vec![format!("{} carrier {}", a[0], a[1])])
}

fn quote(d: &mut Depot, a: &Args) -> Result<Output> {
    let o = d.order(&a[0])?;
    let mut t = Table::new(&[("carrier", Left), ("name", Left), ("weight", Right), ("price", Right)]);
    for (c, grams, price) in d.quotes(o) {
        t.row(vec![c.code.clone(), c.name.clone(), grams.to_string(), price.to_string()]);
    }
    Ok(t.render())
}

fn eta(d: &mut Depot, a: &Args) -> Result<Output> {
    let o = d.order(&a[0])?;
    if !o.holds_reservation() {
        fail!("order {} is {}", a[0], o.status);
    }
    let wh = o.warehouse.as_deref().expect("confirmed order has a warehouse");
    let Some(from) = d.warehouse(wh)?.place.clone() else { fail!("warehouse {wh} has no place") };
    let c = &d.customers[&o.customer];
    let Some(to) = c.place.clone() else { fail!("customer {} has no place", c.code()) };
    let r = d.route(&from, &to)?;
    // A working day for every 400 km or part, from the next working day.
    let days = ((r.km + 399) / 400).max(1);
    let when = d.add_working_days(d.today, days);
    Ok(vec![format!("route: {}", super::routes::show_route(&r)), format!("eta: {when} {}", when.weekday_name())])
}

fn submit(d: &mut Depot, a: &Args) -> Result<Output> {
    d.submit_order(&a[0])?;
    Ok(vec![format!("{} pending", a[0])])
}

fn approve(d: &mut Depot, a: &Args) -> Result<Output> {
    d.approve_order(&a[0])?;
    Ok(vec![format!("{} approved", a[0])])
}

fn reject(d: &mut Depot, a: &Args) -> Result<Output> {
    d.reject_order(&a[0], &a[1])?;
    Ok(vec![format!("{} rejected", a[0])])
}
