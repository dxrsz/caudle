//! Kits: defining, showing and listing.

use super::{Args, Command, Output};
use crate::domain::Depot;
use crate::error::Result;
use crate::fail;
use crate::table::{Align::*, Table};

pub fn register(cmds: &mut Vec<Command>) {
    cmds.push(Command::change("kit define", "kit define SKU COMPONENT:QTY...", define));
    cmds.push(Command::query("kit show", "kit show SKU", show));
    cmds.push(Command::query("kit list", "kit list", list));
}

fn define(d: &mut Depot, a: &Args) -> Result<Output> {
    let sku = &a[0];
    d.product(sku)?;
    let mut parts: Vec<(String, i64)> = Vec::new();
    for spec in &a[1..] {
        let Some((c, q)) = spec.split_once(':') else { fail!("invalid component {spec}") };
        d.product(c)?;
        let n = d.parse_qty(c, q)?;
        match parts.iter_mut().find(|(s, _)| s == c) {
            Some(_) => fail!("component {c} given twice"),
            None => parts.push((c.to_string(), n)),
        }
    }
    d.define_kit(sku, parts)?;
    Ok(vec![format!("defined kit {sku}")])
}

fn show(d: &mut Depot, a: &Args) -> Result<Output> {
    let p = d.product(&a[0])?;
    let Some(parts) = &p.kit else { fail!("product {} is not a kit", p.sku) };
    let mut t = Table::new(&[("component", Left), ("name", Left), ("qty", Right), ("available", Right)]);
    for (c, n) in parts {
        let avail: i64 = d.warehouses.keys().map(|wh| d.available(wh, c)).sum();
        t.row(vec![c.clone(), d.product_name(c), d.fmt_qty(c, *n), d.fmt_qty(c, avail)]);
    }
    let mut out = t.render();
    let can: i64 = d.warehouses.keys().map(|wh| d.available(wh, &p.sku)).sum();
    out.push(format!("can make: {can}"));
    Ok(out)
}

fn list(d: &mut Depot, _: &Args) -> Result<Output> {
    let mut t = Table::new(&[("kit", Left), ("name", Left), ("components", Left)]);
    for p in d.products.values() {
        if let Some(parts) = &p.kit {
            let comps: Vec<String> = parts.iter().map(|(c, n)| format!("{c}:{}", d.fmt_qty(c, *n))).collect();
            t.row(vec![p.sku.clone(), p.name.clone(), comps.join(" ")]);
        }
    }
    Ok(t.render())
}
