use super::{Args, Command, Output, args};
use crate::date::Date;
use crate::domain::Depot;
use crate::domain::ledger;
use crate::domain::stock::{Warehouse, valid_warehouse_code};
use crate::error::Result;
use crate::fail;
use crate::table::{Align::*, Table};

const RECEIVE_USAGE: &str = "stock receive WH SKU QTY [COST] [lot LOT] [expires DATE]";
const ADJUST_USAGE: &str = "stock adjust WH SKU CHANGE REASON [lot LOT]";

pub fn register(cmds: &mut Vec<Command>) {
    cmds.push(Command::change("warehouse add", "warehouse add CODE NAME", wh_add));
    cmds.push(Command::change("warehouse set", "warehouse set CODE place PLACE", wh_set));
    cmds.push(Command::query("warehouse list", "warehouse list", wh_list));
    cmds.push(Command::change("stock receive", RECEIVE_USAGE, receive));
    cmds.push(Command::change("stock adjust", ADJUST_USAGE, adjust));
    cmds.push(Command::change("stock move", "stock move FROM TO SKU QTY", move_));
    cmds.push(Command::query("stock list", "stock list [WH]", list));
}

fn wh_add(d: &mut Depot, a: &Args) -> Result<Output> {
    if !valid_warehouse_code(&a[0]) {
        fail!("invalid warehouse code {}", a[0]);
    }
    let name = args::name(&a[1])?;
    d.add_warehouse(Warehouse { code: a[0].clone(), name, place: None })?;
    Ok(vec![format!("added {}", a[0])])
}

fn wh_list(d: &mut Depot, _: &Args) -> Result<Output> {
    let mut t = Table::new(&[("code", Left), ("name", Left)]);
    for w in d.warehouses.values() {
        t.row(vec![w.code.clone(), w.name.clone()]);
    }
    Ok(t.render())
}

fn receive(d: &mut Depot, a: &Args) -> Result<Output> {
    let (wh, sku) = (&a[0], &a[1]);
    d.warehouse(wh)?;
    d.product(sku)?;
    let qty = d.parse_qty(sku, &a[2])?;
    let mut rest = &a[3..];
    let cost = match rest.first() {
        Some(c) if c != "lot" => {
            rest = &rest[1..];
            Some(args::price(c)?)
        }
        _ => None,
    };
    let lot = match rest {
        [] => None,
        [kw, name] if kw == "lot" => Some((name.as_str(), None)),
        [kw, name, ex, date] if kw == "lot" && ex == "expires" => Some((name.as_str(), Some(Date::parse(date)?))),
        _ => fail!("usage: {RECEIVE_USAGE}"),
    };
    let memo = format!("receive {wh} {sku}");
    let n = d.receive_stock(wh, sku, qty, cost, lot, ledger::STOCK_ADJUSTMENTS, &memo)?;
    let mut line = format!("{wh} {sku} on hand {}", d.fmt_qty(sku, n));
    if let Some((name, _)) = lot {
        let in_lot = d.lot_qty(wh, sku, &Some(name.to_string()));
        line.push_str(&format!(", lot {name} {}", d.fmt_qty(sku, in_lot)));
    }
    Ok(vec![line])
}

fn adjust(d: &mut Depot, a: &Args) -> Result<Output> {
    let (wh, sku) = (&a[0], &a[1]);
    d.warehouse(wh)?;
    d.product(sku)?;
    let change = d.parse_change(sku, &a[2])?;
    let lot = match &a[4..] {
        [] => None,
        [kw, name] if kw == "lot" => Some(name.as_str()),
        _ => fail!("usage: {ADJUST_USAGE}"),
    };
    let n = d.adjust_stock(wh, sku, change, &a[3], lot)?;
    Ok(vec![format!("{wh} {sku} on hand {}", d.fmt_qty(sku, n))])
}

fn move_(d: &mut Depot, a: &Args) -> Result<Output> {
    let (from, to, sku) = (&a[0], &a[1], &a[2]);
    d.warehouse(from)?;
    d.warehouse(to)?;
    d.product(sku)?;
    let qty = d.parse_qty(sku, &a[3])?;
    let (x, y) = d.move_stock(from, to, sku, qty)?;
    let (x, y) = (d.fmt_qty(sku, x), d.fmt_qty(sku, y));
    Ok(vec![format!("{from} {sku} on hand {x}, {to} {sku} on hand {y}")])
}

fn list(d: &mut Depot, a: &Args) -> Result<Output> {
    let only = a.first();
    if let Some(wh) = only {
        d.warehouse(wh)?;
    }
    let mut t =
        Table::new(&[("wh", Left), ("sku", Left), ("on hand", Right), ("reserved", Right), ("available", Right)]);
    for ((wh, sku), q) in &d.stock {
        if *q == 0 || only.is_some_and(|o| o != wh) {
            continue;
        }
        let r = d.reserved(wh, sku);
        let avail = d.available(wh, sku);
        t.row(vec![wh.clone(), sku.clone(), d.fmt_qty(sku, *q), d.fmt_qty(sku, r), d.fmt_qty(sku, avail)]);
    }
    // Kits hold no stock; show how many their components could make.
    for wh in d.warehouses.keys().filter(|w| only.is_none_or(|o| o == *w)) {
        for p in d.products.values().filter(|p| p.kit.is_some()) {
            let avail = d.available(wh, &p.sku);
            if avail > 0 {
                t.row(vec![wh.clone(), p.sku.clone(), "-".into(), "-".into(), d.fmt_qty(&p.sku, avail)]);
            }
        }
    }
    Ok(t.render())
}

fn wh_set(d: &mut Depot, a: &Args) -> Result<Output> {
    d.warehouse(&a[0])?;
    if a[1] != "place" {
        fail!("unknown field {}", a[1]);
    }
    d.place(&a[2])?;
    let w = d.warehouses.get_mut(&a[0]).expect("checked");
    let old = w.place.replace(a[2].clone());
    Ok(vec![format!("{} place {} -> {}", a[0], old.as_deref().unwrap_or("-"), a[2])])
}
