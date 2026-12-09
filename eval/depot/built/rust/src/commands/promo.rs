use super::{Args, Command, Output, args};
use crate::date::Date;
use crate::domain::Depot;
use crate::domain::promo::{Promo, PromoKind};
use crate::error::Result;
use crate::fail;
use crate::table::{Align::*, Table};

const ADD_USAGE: &str = "promo add NAME buy SKU N get M free|spend MONEY percent P [from DATE to DATE]";

pub fn register(cmds: &mut Vec<Command>) {
    cmds.push(Command::change("promo add", "promo add NAME KIND [TERMS...]", add));
    cmds.push(Command::change("promo remove", "promo remove NAME", remove));
    cmds.push(Command::query("promo list", "promo list", list));
}

fn add(d: &mut Depot, a: &Args) -> Result<Output> {
    let words: Vec<&str> = a.iter().map(String::as_str).collect();
    let (kind, rest) = match &words[1..] {
        ["buy", sku, n, "get", m, "free", rest @ ..] => {
            d.product(sku)?;
            let n = d.parse_qty(sku, n)?;
            let m = d.parse_qty(sku, m)?;
            (PromoKind::Buy { sku: sku.to_string(), n, m }, rest)
        }
        ["spend", min, "percent", p, rest @ ..] => {
            (PromoKind::Spend { min: args::non_negative_money(min)?, percent: args::percent(p)? }, rest)
        }
        _ => fail!("usage: {ADD_USAGE}"),
    };
    let (from, to) = match rest {
        [] => (None, None),
        ["from", f, "to", t] => {
            let (f, t) = (Date::parse(f)?, Date::parse(t)?);
            if t < f {
                fail!("promotion ends before it starts");
            }
            (Some(f), Some(t))
        }
        _ => fail!("usage: {ADD_USAGE}"),
    };
    d.add_promo(Promo { name: a[0].clone(), kind, from, to })?;
    Ok(vec![format!("added {}", a[0])])
}

fn remove(d: &mut Depot, a: &Args) -> Result<Output> {
    let p = d.remove_promo(&a[0])?;
    Ok(vec![format!("removed {}", p.name)])
}

fn list(d: &mut Depot, _: &Args) -> Result<Output> {
    let mut t = Table::new(&[("name", Left), ("kind", Left), ("details", Left), ("from", Left), ("to", Left)]);
    for p in d.promos.values() {
        let date = |x: Option<Date>| x.map_or("-".to_string(), |d| d.to_string());
        t.row(vec![p.name.clone(), p.kind_name().into(), p.kind.to_string(), date(p.from), date(p.to)]);
    }
    Ok(t.render())
}
