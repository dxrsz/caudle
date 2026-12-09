use super::{Args, Command, Output};
use crate::domain::Depot;
use crate::domain::ids;
use crate::error::Result;
use crate::fail;
use crate::table::{Align::*, Table};

pub fn register(cmds: &mut Vec<Command>) {
    cmds.push(Command::query("report demand", "report demand SKU", demand));
    cmds.push(Command::query("report reorder", "report reorder [create WH]", reorder));
}

fn demand(d: &mut Depot, a: &Args) -> Result<Output> {
    let sku = &a[0];
    d.product(sku)?;
    let mut t = Table::new(&[("month", Left), ("qty", Right)]);
    for (m, q) in d.demand_history(sku) {
        t.row(vec![m.to_string(), d.fmt_qty(sku, q)]);
    }
    let mut out = t.render();
    out.push(format!("forecast per month: {}", d.fmt_qty(sku, d.forecast(sku))));
    Ok(out)
}

fn reorder(d: &mut Depot, a: &Args) -> Result<Output> {
    match a.words {
        [] => {}
        [create, wh] if create == "create" => return create_pos(d, wh),
        _ => fail!("usage: report reorder [create WH]"),
    }
    let mut t = Table::new(&[
        ("sku", Left),
        ("available", Right),
        ("on order", Right),
        ("reorder", Right),
        ("forecast", Right),
        ("suggest", Right),
        ("supplier", Left),
    ]);
    for s in d.reorder_suggestions() {
        let q = |n: i64| d.fmt_qty(&s.sku, n);
        let supplier = s.supplier.map_or_else(|| "-".to_string(), |id| ids::SUPPLIER.format(id));
        t.row(vec![s.sku.clone(), q(s.available), q(s.on_order), q(s.reorder), q(s.forecast), q(s.suggest), supplier]);
    }
    Ok(t.render())
}

/// Raises a draft purchase order per supplier for what is suggested.
fn create_pos(d: &mut Depot, wh: &str) -> Result<Output> {
    d.warehouse(wh)?;
    let mut by_supplier: std::collections::BTreeMap<u32, Vec<(String, i64)>> = Default::default();
    for s in d.reorder_suggestions() {
        if let Some(sup) = s.supplier {
            by_supplier.entry(sup).or_default().push((s.sku, s.suggest));
        }
    }
    if by_supplier.is_empty() {
        return Ok(vec!["nothing to order".to_string()]);
    }
    let mut out = Vec::new();
    for (sup, items) in by_supplier {
        let id = d.new_purchase_order(&ids::SUPPLIER.format(sup), wh)?;
        let code = d.purchase_orders[&id].code();
        for (sku, qty) in items {
            let cost = d.product_cost(&sku);
            d.add_to_po(&code, &sku, qty, cost)?;
        }
        out.push(format!("added {code}"));
    }
    Ok(out)
}
