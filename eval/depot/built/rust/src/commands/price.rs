use super::{Args, Command, Output, args, render};
use crate::domain::Depot;
use crate::domain::pricing::Tier;
use crate::error::Result;
use crate::fail;
use crate::money::Money;
use crate::table::{Align::*, Table};

const SET_USAGE: &str = "price set SKU TIER PRICE [from DATE]";

pub fn register(cmds: &mut Vec<Command>) {
    cmds.push(Command::change("price set", SET_USAGE, set));
    cmds.push(Command::change("price break", "price break SKU MINQTY PRICE", brk));
    cmds.push(Command::query("price show", "price show SKU", show));
    cmds.push(Command::query("price history", "price history SKU", history));
    cmds.push(Command::change("price clear", "price clear SKU", clear));
    cmds.push(Command::query("report pricechanges", "report pricechanges DAYS", changes));
}

fn set(d: &mut Depot, a: &Args) -> Result<Output> {
    d.product(&a[0])?;
    let tier = Tier::parse(&a[1])?;
    let price = args::price(&a[2])?;
    let from = args::from_date(d, &a[3..], SET_USAGE)?;
    d.set_tier_price(&a[0], tier, price, from.unwrap_or(d.today))?;
    match from {
        Some(f) => Ok(vec![format!("{} {tier} price {price} from {f}", a[0])]),
        None => Ok(vec![format!("{} {tier} price {price}", a[0])]),
    }
}

fn brk(d: &mut Depot, a: &Args) -> Result<Output> {
    d.product(&a[0])?;
    let qty = args::quantity(&a[1])?;
    let price = args::price(&a[2])?;
    d.set_price_break(&a[0], qty, price)?;
    Ok(vec![format!("{} break {qty} price {price}", a[0])])
}

/// What applies today.
fn show(d: &mut Depot, a: &Args) -> Result<Output> {
    let p = d.product(&a[0])?;
    let mut t = Table::new(&[("kind", Left), ("for", Left), ("price", Right)]);
    t.row(vec!["base".into(), "-".into(), p.price_on(d.today).to_string()]);
    if let Some(pl) = d.price_lists.get(&a[0]) {
        for (tier, prices) in &pl.tiers {
            if let Some(price) = prices.at(d.today) {
                t.row(vec!["tier".into(), tier.to_string(), price.to_string()]);
            }
        }
        for (qty, price) in &pl.breaks {
            t.row(vec!["break".into(), qty.to_string(), price.to_string()]);
        }
    }
    Ok(t.render())
}

fn history(d: &mut Depot, a: &Args) -> Result<Output> {
    let p = d.product(&a[0])?;
    let mut t = Table::new(&[("kind", Left), ("for", Left), ("price", Right), ("from", Left), ("to", Left)]);
    let mut add = |kind: &str, who: String, spans: Vec<(crate::date::Date, Option<crate::date::Date>, Money)>| {
        for (from, to, price) in spans {
            let to = to.map_or_else(|| "-".to_string(), |d| d.to_string());
            t.row(vec![kind.to_string(), who.clone(), price.to_string(), from.to_string(), to]);
        }
    };
    add("base", "-".into(), p.prices.spans());
    if let Some(pl) = d.price_lists.get(&a[0]) {
        for (tier, prices) in &pl.tiers {
            add("tier", tier.to_string(), prices.spans());
        }
    }
    Ok(t.render())
}

fn clear(d: &mut Depot, a: &Args) -> Result<Output> {
    d.clear_prices(&a[0])?;
    Ok(vec![format!("cleared prices for {}", a[0])])
}

/// A change as a signed percentage to one decimal place: `+12.0%`.
fn change(old: Money, new: Money) -> String {
    let pct = render::percent_1dp(new - old, old);
    if new > old && pct != "-" { format!("+{pct}") } else { pct }
}

fn changes(d: &mut Depot, a: &Args) -> Result<Output> {
    let days = match a[0].parse::<i64>() {
        Ok(n) if n >= 0 && a[0].bytes().all(|b| b.is_ascii_digit()) => n,
        _ => fail!("invalid number of days {}", a[0]),
    };
    let until = d.today.add_days(days);
    let mut t = Table::new(&[
        ("sku", Left),
        ("kind", Left),
        ("for", Left),
        ("old", Right),
        ("new", Right),
        ("from", Left),
        ("change", Right),
    ]);
    let money = |m: Option<Money>| m.map_or_else(|| "-".to_string(), |m| m.to_string());
    for p in d.products.values() {
        let mut rows = Vec::new();
        for (from, old, new) in p.prices.changes_between(d.today, until) {
            rows.push((from, 0, "base".to_string(), "-".to_string(), old, new));
        }
        if let Some(pl) = d.price_lists.get(&p.sku) {
            for (i, (tier, prices)) in pl.tiers.iter().enumerate() {
                for (from, old, new) in prices.changes_between(d.today, until) {
                    rows.push((from, i + 1, "tier".to_string(), tier.to_string(), old, new));
                }
            }
        }
        rows.sort_by_key(|r| (r.0, r.1));
        for (from, _, kind, who, old, new) in rows {
            let pct = old.map_or_else(|| "-".to_string(), |o| change(o, new));
            t.row(vec![p.sku.clone(), kind, who, money(old), new.to_string(), from.to_string(), pct]);
        }
    }
    Ok(t.render())
}
