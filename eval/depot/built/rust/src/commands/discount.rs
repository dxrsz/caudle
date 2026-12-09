use super::{Args, Command, Output, args};
use crate::domain::Depot;
use crate::domain::discount::{Discount, DiscountKind};
use crate::error::Result;
use crate::fail;
use crate::table::{Align::*, Table};

const ADD_USAGE: &str = "discount add CODE percent|amount VALUE [min MONEY]";

pub fn register(cmds: &mut Vec<Command>) {
    cmds.push(Command::change("discount add", ADD_USAGE, add));
    cmds.push(Command::query("discount list", "discount list", list));
}

fn add(d: &mut Depot, a: &Args) -> Result<Output> {
    let min = match a.get(3).map(String::as_str) {
        None => None,
        Some("min") if a.len() == 5 => Some(args::price(&a[4])?),
        Some(_) => fail!("usage: {ADD_USAGE}"),
    };
    let kind = match a[1].as_str() {
        "percent" => DiscountKind::Percent(args::percent(&a[2])?),
        "amount" => DiscountKind::Amount(args::price(&a[2])?),
        other => fail!("invalid discount kind {other}"),
    };
    d.add_discount(Discount { code: a[0].clone(), kind, min })?;
    Ok(vec![format!("added {}", a[0])])
}

fn list(d: &mut Depot, _: &Args) -> Result<Output> {
    let mut t = Table::new(&[("code", Left), ("kind", Left), ("value", Right), ("min", Right)]);
    for disc in d.discounts.values() {
        let (kind, value) = match disc.kind {
            DiscountKind::Percent(p) => ("percent", format!("{p}%")),
            DiscountKind::Amount(m) => ("amount", m.to_string()),
        };
        let min = disc.min.map_or("-".to_string(), |m| m.to_string());
        t.row(vec![disc.code.clone(), kind.to_string(), value, min]);
    }
    Ok(t.render())
}
