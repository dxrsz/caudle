use super::{Args, Command, Output, args};
use crate::domain::Depot;
use crate::error::Result;
use crate::table::{Align::*, Table};

pub fn register(cmds: &mut Vec<Command>) {
    cmds.push(Command::change("supplier add", "supplier add NAME", supplier_add));
    cmds.push(Command::query("supplier list", "supplier list", supplier_list));
    cmds.push(Command::change("po new", "po new SUPPLIER WH", new));
    cmds.push(Command::change("po add", "po add PO SKU QTY COST", add));
    cmds.push(Command::change("po send", "po send PO", send));
    cmds.push(Command::change("po receive", "po receive PO SKU QTY", receive));
    cmds.push(Command::change("po cancel", "po cancel PO", cancel));
    cmds.push(Command::query("po show", "po show PO", show));
    cmds.push(Command::query("po list", "po list", list));
}

fn supplier_add(d: &mut Depot, a: &Args) -> Result<Output> {
    let name = args::name(&a[0])?;
    let id = d.add_supplier(name);
    Ok(vec![format!("added {}", d.suppliers[&id].code())])
}

fn supplier_list(d: &mut Depot, _: &Args) -> Result<Output> {
    let mut t = Table::new(&[("id", Left), ("name", Left)]);
    for s in d.suppliers.values() {
        t.row(vec![s.code(), s.name.clone()]);
    }
    Ok(t.render())
}

fn new(d: &mut Depot, a: &Args) -> Result<Output> {
    let id = d.new_purchase_order(&a[0], &a[1])?;
    Ok(vec![format!("added {}", d.purchase_orders[&id].code())])
}

fn add(d: &mut Depot, a: &Args) -> Result<Output> {
    d.purchase_order(&a[0])?;
    d.product(&a[1])?;
    let qty = d.parse_qty(&a[1], &a[2])?;
    let cost = args::price(&a[3])?;
    let n = d.add_to_po(&a[0], &a[1], qty, cost)?;
    Ok(vec![format!("{} {} qty {}", a[0], a[1], d.fmt_qty(&a[1], n))])
}

fn send(d: &mut Depot, a: &Args) -> Result<Output> {
    d.send_po(&a[0])?;
    Ok(vec![format!("{} sent", a[0])])
}

fn receive(d: &mut Depot, a: &Args) -> Result<Output> {
    d.purchase_order(&a[0])?;
    d.product(&a[1])?;
    let qty = d.parse_qty(&a[1], &a[2])?;
    let (got, ordered, on_hand) = d.receive_po(&a[0], &a[1], qty)?;
    let sku = &a[1];
    let (got, ordered, on_hand) = (d.fmt_qty(sku, got), d.fmt_qty(sku, ordered), d.fmt_qty(sku, on_hand));
    let wh = &d.purchase_order(&a[0])?.warehouse;
    Ok(vec![format!("{} {} received {got} of {ordered}, {wh} on hand {on_hand}", a[0], a[1])])
}

fn cancel(d: &mut Depot, a: &Args) -> Result<Output> {
    d.cancel_po(&a[0])?;
    Ok(vec![format!("{} cancelled", a[0])])
}

fn show(d: &mut Depot, a: &Args) -> Result<Output> {
    let p = d.purchase_order(&a[0])?;
    let s = &d.suppliers[&p.supplier];
    let mut out = vec![
        format!("po: {}", p.code()),
        format!("supplier: {} {}", s.code(), s.name),
        format!("warehouse: {}", p.warehouse),
        format!("status: {}", p.status),
        format!("created: {}", p.created),
    ];
    if let Some(dt) = p.sent {
        out.push(format!("sent: {dt}"));
    }
    let mut t =
        Table::new(&[("sku", Left), ("ordered", Right), ("received", Right), ("cost", Right), ("amount", Right)]);
    for l in &p.lines {
        t.row(vec![
            l.sku.clone(),
            d.fmt_qty(&l.sku, l.ordered),
            d.fmt_qty(&l.sku, l.received),
            l.cost.to_string(),
            l.amount().to_string(),
        ]);
    }
    out.extend(t.render());
    out.push(format!("total: {}", p.total()));
    out.extend(d.annotation_lines("po", &p.code()));
    Ok(out)
}

fn list(d: &mut Depot, _: &Args) -> Result<Output> {
    let mut t = Table::new(&[("po", Left), ("supplier", Left), ("wh", Left), ("status", Left), ("total", Right)]);
    for p in d.purchase_orders.values() {
        t.row(vec![
            p.code(),
            crate::domain::ids::SUPPLIER.format(p.supplier),
            p.warehouse.clone(),
            p.status.to_string(),
            p.total().to_string(),
        ]);
    }
    Ok(t.render())
}
