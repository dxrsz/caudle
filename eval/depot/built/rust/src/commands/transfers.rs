use super::{Args, Command, Output};
use crate::domain::Depot;
use crate::error::Result;
use crate::fail;
use crate::table::{Align::*, Table};

pub fn register(cmds: &mut Vec<Command>) {
    cmds.push(Command::change("transfer new", "transfer new FROM TO", new));
    cmds.push(Command::change("transfer add", "transfer add TRANSFER SKU QTY", add));
    cmds.push(Command::change("transfer send", "transfer send TRANSFER", send));
    cmds.push(Command::change("transfer receive", "transfer receive TRANSFER [SKU QTY]", receive));
    cmds.push(Command::query("transfer show", "transfer show TRANSFER", show));
    cmds.push(Command::query("transfer list", "transfer list", list));
}

fn new(d: &mut Depot, a: &Args) -> Result<Output> {
    let id = d.new_transfer(&a[0], &a[1])?;
    Ok(vec![format!("added {}", d.transfers[&id].code())])
}

fn add(d: &mut Depot, a: &Args) -> Result<Output> {
    d.transfer(&a[0])?;
    d.product(&a[1])?;
    let qty = d.parse_qty(&a[1], &a[2])?;
    let n = d.add_to_transfer(&a[0], &a[1], qty)?;
    Ok(vec![format!("{} {} qty {}", a[0], a[1], d.fmt_qty(&a[1], n))])
}

fn send(d: &mut Depot, a: &Args) -> Result<Output> {
    d.send_transfer(&a[0])?;
    Ok(vec![format!("{} sent from {}", a[0], d.transfer(&a[0])?.from)])
}

fn receive(d: &mut Depot, a: &Args) -> Result<Output> {
    d.transfer(&a[0])?;
    let part = match &a[1..] {
        [] => None,
        [sku, qty] => {
            d.product(sku)?;
            Some((sku.as_str(), d.parse_qty(sku, qty)?))
        }
        _ => fail!("usage: transfer receive TRANSFER [SKU QTY]"),
    };
    let done = d.receive_transfer(&a[0], part)?;
    let to = d.transfer(&a[0])?.to.clone();
    Ok(done
        .into_iter()
        .map(|(sku, got, sent, on_hand)| {
            let q = |n| d.fmt_qty(&sku, n);
            format!("{} {sku} received {} of {}, {to} on hand {}", a[0], q(got), q(sent), q(on_hand))
        })
        .collect())
}

fn show(d: &mut Depot, a: &Args) -> Result<Output> {
    let t = d.transfer(&a[0])?;
    let mut out = vec![
        format!("transfer: {}", t.code()),
        format!("from: {}", t.from),
        format!("to: {}", t.to),
        format!("status: {}", t.status),
        format!("created: {}", t.created),
    ];
    if let Some(s) = t.sent {
        out.push(format!("sent: {s}"));
    }
    let mut tbl = Table::new(&[("sku", Left), ("qty", Right), ("received", Right)]);
    for l in &t.lines {
        tbl.row(vec![l.sku.clone(), d.fmt_qty(&l.sku, l.qty), d.fmt_qty(&l.sku, l.received)]);
    }
    out.extend(tbl.render());
    Ok(out)
}

fn list(d: &mut Depot, _: &Args) -> Result<Output> {
    let mut t = Table::new(&[("transfer", Left), ("from", Left), ("to", Left), ("status", Left), ("sent", Left)]);
    for x in d.transfers.values() {
        let sent = x.sent.map_or_else(|| "-".to_string(), |s| s.to_string());
        t.row(vec![x.code(), x.from.clone(), x.to.clone(), x.status.to_string(), sent]);
    }
    Ok(t.render())
}
