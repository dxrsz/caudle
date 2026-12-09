use super::{Args, Command, Output, args};
use crate::domain::Depot;
use crate::domain::bills::BillStatus;
use crate::domain::ids;
use crate::error::Result;
use crate::table::{Align::*, Table};

pub fn register(cmds: &mut Vec<Command>) {
    cmds.push(Command::change("bill add", "bill add SUPPLIER PO REF AMOUNT", add));
    cmds.push(Command::change("bill release", "bill release BILL", release));
    cmds.push(Command::change("bill pay", "bill pay BILL", pay));
    cmds.push(Command::query("bill list", "bill list [SUPPLIER]", list));
    cmds.push(Command::query("supplier balance", "supplier balance SUPPLIER", balance));
}

fn add(d: &mut Depot, a: &Args) -> Result<Output> {
    d.supplier(&a[0])?;
    d.purchase_order(&a[1])?;
    let amount = args::positive_money(&a[3])?;
    let id = d.add_bill(&a[0], &a[1], &a[2], amount)?;
    let b = &d.bills[&id];
    Ok(vec![format!("added {}: {} (expected {})", b.code(), b.status, b.expected)])
}

fn release(d: &mut Depot, a: &Args) -> Result<Output> {
    d.release_bill(&a[0])?;
    Ok(vec![format!("{} {}", a[0], BillStatus::Approved)])
}

fn pay(d: &mut Depot, a: &Args) -> Result<Output> {
    let amount = d.pay_bill(&a[0])?;
    Ok(vec![format!("{} paid {amount}", a[0])])
}

fn list(d: &mut Depot, a: &Args) -> Result<Output> {
    let only = a.first().map(|s| d.supplier(s).map(|s| s.id)).transpose()?;
    let mut t = Table::new(&[
        ("bill", Left),
        ("supplier", Left),
        ("po", Left),
        ("ref", Left),
        ("amount", Right),
        ("status", Left),
    ]);
    for b in d.bills.values().filter(|b| only.is_none_or(|s| s == b.supplier)) {
        t.row(vec![
            b.code(),
            ids::SUPPLIER.format(b.supplier),
            ids::PURCHASE_ORDER.format(b.po),
            b.reference.clone(),
            b.amount.to_string(),
            b.status.to_string(),
        ]);
    }
    Ok(t.render())
}

fn balance(d: &mut Depot, a: &Args) -> Result<Output> {
    let s = d.supplier(&a[0])?;
    Ok(vec![format!("supplier: {} {}", s.code(), s.name), format!("owed: {}", d.owed_to(s.id))])
}
