use super::{Args, Command, Output};
use crate::domain::Depot;
use crate::error::Result;
use crate::fail;
use crate::table::{Align::*, Table};

pub fn register(cmds: &mut Vec<Command>) {
    cmds.push(Command::change("bin add", "bin add WH BIN", add));
    cmds.push(Command::change("stock put", "stock put WH SKU BIN QTY", put));
    cmds.push(Command::query("stock bins", "stock bins WH", list));
    cmds.push(Command::query("picklist", "picklist ORDER", picklist));
}

fn add(d: &mut Depot, a: &Args) -> Result<Output> {
    d.add_bin(&a[0], &a[1])?;
    Ok(vec![format!("added bin {} at {}", a[1], a[0])])
}

fn put(d: &mut Depot, a: &Args) -> Result<Output> {
    let (wh, sku, bin) = (&a[0], &a[1], &a[2]);
    d.warehouse(wh)?;
    d.product(sku)?;
    let qty = d.parse_qty(sku, &a[3])?;
    let now = d.put_away(wh, sku, bin, qty)?;
    Ok(vec![format!("{wh} {sku} in {bin}: {}", d.fmt_qty(sku, now))])
}

fn list(d: &mut Depot, a: &Args) -> Result<Output> {
    let wh = &a[0];
    d.warehouse(wh)?;
    let mut t = Table::new(&[("bin", Left), ("sku", Left), ("qty", Right)]);
    for ((bin, sku), q) in d.bin_contents(wh) {
        t.row(vec![bin, sku.clone(), d.fmt_qty(&sku, q)]);
    }
    for ((w, sku), q) in &d.stock {
        let loose = q - d.binned(w, sku);
        if w == wh && loose > 0 {
            t.row(vec!["-".into(), sku.clone(), d.fmt_qty(sku, loose)]);
        }
    }
    Ok(t.render())
}

fn picklist(d: &mut Depot, a: &Args) -> Result<Output> {
    let o = d.order(&a[0])?;
    if !o.holds_reservation() {
        fail!("order {} is {}", a[0], o.status);
    }
    let mut t = Table::new(&[("bin", Left), ("sku", Left), ("name", Left), ("qty", Right)]);
    for (bin, sku, qty) in d.pick_list(o) {
        t.row(vec![bin.unwrap_or_else(|| "-".into()), sku.clone(), d.product_name(&sku), d.fmt_qty(&sku, qty)]);
    }
    Ok(t.render())
}
