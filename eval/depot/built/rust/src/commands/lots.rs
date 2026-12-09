//! Lots: listing, expiry and tracing.

use super::{Args, Command, Output};
use crate::domain::Depot;
use crate::domain::customer::customer_code;
use crate::error::Result;
use crate::fail;
use crate::table::{Align::*, Table};

pub fn register(cmds: &mut Vec<Command>) {
    cmds.push(Command::query("stock lots", "stock lots [WH]", list));
    cmds.push(Command::query("report expiring", "report expiring DAYS", expiring));
    cmds.push(Command::query("lot trace", "lot trace LOT", trace));
}

fn list(d: &mut Depot, a: &Args) -> Result<Output> {
    let only = a.first();
    if let Some(wh) = only {
        d.warehouse(wh)?;
    }
    let mut t = Table::new(&[
        ("wh", Left),
        ("sku", Left),
        ("lot", Left),
        ("expires", Left),
        ("on hand", Right),
        ("reserved", Right),
    ]);
    for (wh, sku) in d.stock.keys() {
        if only.is_some_and(|o| o != wh) {
            continue;
        }
        for b in d.buckets(wh, sku).into_iter().filter(|b| b.qty != 0) {
            t.row(vec![
                wh.clone(),
                sku.clone(),
                b.lot.clone().unwrap_or_else(|| "-".into()),
                b.expires.map_or("-".into(), |e| e.to_string()),
                d.fmt_qty(sku, b.qty),
                d.fmt_qty(sku, b.reserved),
            ]);
        }
    }
    Ok(t.render())
}

fn expiring(d: &mut Depot, a: &Args) -> Result<Output> {
    let days: i64 = match a[0].parse() {
        Ok(n) if n >= 0 && a[0].bytes().all(|b| b.is_ascii_digit()) => n,
        _ => fail!("invalid number of days {}", a[0]),
    };
    let horizon = d.today.add_days(days);
    let mut rows = Vec::new();
    for ((wh, sku), lots) in &d.lots {
        for l in lots.iter().filter(|l| l.qty > 0) {
            if let Some(e) = l.expires.filter(|e| *e <= horizon) {
                rows.push((e, wh, sku, l));
            }
        }
    }
    rows.sort_by_key(|r| r.0);
    let mut t = Table::new(&[
        ("wh", Left),
        ("sku", Left),
        ("lot", Left),
        ("expires", Left),
        ("on hand", Right),
        ("status", Left),
    ]);
    for (e, wh, sku, l) in rows {
        let left = e.days_since(d.today);
        let status = match left {
            ..0 => "expired".to_string(),
            0 => "today".to_string(),
            1 => "1 day".to_string(),
            n => format!("{n} days"),
        };
        t.row(vec![wh.clone(), sku.clone(), l.name.clone(), e.to_string(), d.fmt_qty(sku, l.qty), status]);
    }
    Ok(t.render())
}

fn trace(d: &mut Depot, a: &Args) -> Result<Output> {
    let name = &a[0];
    if !d.lot_known(name) {
        fail!("no lot {name}");
    }
    let mut t = Table::new(&[("order", Left), ("customer", Left), ("qty", Right), ("shipped", Left)]);
    for s in d.lot_shipments.iter().filter(|s| &s.lot == name) {
        let qty = d.fmt_qty(&s.sku, s.qty);
        t.row(vec![d.order_code(s.order), customer_code(s.customer), qty, s.date.to_string()]);
    }
    Ok(t.render())
}
