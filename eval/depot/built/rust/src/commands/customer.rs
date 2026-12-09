use super::{Args, Command, Output, args};
use crate::domain::Depot;
use crate::domain::currency::in_currency;
use crate::domain::pricing::Tier;
use crate::error::Result;
use crate::fail;
use crate::table::{Align::*, Table};

pub fn register(cmds: &mut Vec<Command>) {
    cmds.push(Command::change("customer add", "customer add NAME [CITY]", add));
    cmds.push(Command::query("customer show", "customer show ID", show));
    cmds.push(Command::change(
        "customer set",
        "customer set ID name|city|tier|exempt|terms|limit|zone|place|currency|rep VALUE",
        set,
    ));
    cmds.push(Command::change("customer merge", "customer merge FROM INTO", merge));
    cmds.push(Command::change("customer remove", "customer remove ID", remove));
    cmds.push(Command::query("customer balance", "customer balance ID", balance));
    cmds.push(Command::change("customer hold", "customer hold ID on|off", hold));
    cmds.push(Command::query("customer list", "customer list", list));
}

fn opt_text(s: &str) -> Option<String> {
    if s.trim().is_empty() { None } else { Some(s.to_string()) }
}

fn show_opt(s: &Option<String>) -> &str {
    s.as_deref().unwrap_or("-")
}

fn add(d: &mut Depot, a: &Args) -> Result<Output> {
    let name = args::name(&a[0])?;
    let city = a.get(1).and_then(|c| opt_text(c));
    let id = d.add_customer(name, city);
    Ok(vec![format!("added {}", d.customers[&id].code())])
}

fn show(d: &mut Depot, a: &Args) -> Result<Output> {
    let c = d.customer(&a[0])?;
    Ok(vec![
        format!("id: {}", c.code()),
        format!("name: {}", c.name),
        format!("city: {}", show_opt(&c.city)),
        format!("tier: {}", c.tier),
        format!("exempt: {}", args::show_yes_no(c.exempt)),
        format!("terms: {}", c.terms),
        format!("limit: {}", c.limit),
        format!("hold: {}", if c.on_hold { "on" } else { "off" }),
        format!("zone: {}", c.zone),
        format!("currency: {}", c.currency),
        format!("rep: {}", c.rep.map_or_else(|| "-".to_string(), |r| crate::domain::ids::REP.format(r))),
        format!("since: {}", c.since),
    ]
    .into_iter()
    .chain(d.annotation_lines("customer", &c.code()))
    .collect())
}

fn set(d: &mut Depot, a: &Args) -> Result<Output> {
    d.customer(&a[0])?;
    let (field, value) = (a[1].as_str(), &a[2]);
    let (old, new) = match field {
        "name" => {
            let new = args::name(value)?;
            let c = d.customer_mut(&a[0])?;
            (std::mem::replace(&mut c.name, new.clone()), new)
        }
        "city" => {
            let new = opt_text(value);
            let c = d.customer_mut(&a[0])?;
            let old = std::mem::replace(&mut c.city, new.clone());
            (show_opt(&old).to_string(), show_opt(&new).to_string())
        }
        "tier" => {
            let new = Tier::parse(value)?;
            let c = d.customer_mut(&a[0])?;
            (std::mem::replace(&mut c.tier, new).to_string(), new.to_string())
        }
        "exempt" => {
            let new = args::yes_no(value)?;
            let c = d.customer_mut(&a[0])?;
            (args::show_yes_no(std::mem::replace(&mut c.exempt, new)).to_string(), args::show_yes_no(new).to_string())
        }
        "terms" => {
            let new = args::days(value)?;
            let c = d.customer_mut(&a[0])?;
            (std::mem::replace(&mut c.terms, new).to_string(), new.to_string())
        }
        "limit" => {
            let new = args::non_negative_money(value)?;
            let c = d.customer_mut(&a[0])?;
            (std::mem::replace(&mut c.limit, new).to_string(), new.to_string())
        }
        "zone" => {
            let new = args::name(value)?;
            let c = d.customer_mut(&a[0])?;
            (std::mem::replace(&mut c.zone, new.clone()), new)
        }
        "place" => {
            d.place(value)?;
            let c = d.customer_mut(&a[0])?;
            let old = c.place.replace(value.to_string());
            (old.unwrap_or_else(|| "-".into()), value.to_string())
        }
        "currency" => {
            d.currency(value)?;
            let c = d.customer_mut(&a[0])?;
            (std::mem::replace(&mut c.currency, value.to_string()), value.to_string())
        }
        "rep" => {
            let rep = d.rep(value)?.id;
            let c = d.customer_mut(&a[0])?;
            let old = c.rep.replace(rep);
            (old.map_or_else(|| "-".into(), |r| crate::domain::ids::REP.format(r)), value.to_string())
        }
        _ => fail!("unknown field {field}"),
    };
    let code = d.customer(&a[0])?.code();
    Ok(vec![format!("{code} {field} {old} -> {new}")])
}

fn remove(d: &mut Depot, a: &Args) -> Result<Output> {
    let c = d.remove_customer(&a[0])?;
    Ok(vec![format!("removed {}", c.code())])
}

fn list(d: &mut Depot, _: &Args) -> Result<Output> {
    let mut t = Table::new(&[("id", Left), ("name", Left), ("city", Left), ("tier", Left)]);
    for c in d.customers.values() {
        t.row(vec![c.code(), c.name.clone(), show_opt(&c.city).to_string(), c.tier.to_string()]);
    }
    Ok(t.render())
}

fn balance(d: &mut Depot, a: &Args) -> Result<Output> {
    let c = d.customer(&a[0])?;
    Ok(vec![
        format!("customer: {} {}", c.code(), c.name),
        format!("owed: {}", in_currency(d.owed(c.id), &c.currency)),
        format!("credit: {}", in_currency(d.credit(c.id), &c.currency)),
    ])
}

fn hold(d: &mut Depot, a: &Args) -> Result<Output> {
    d.customer(&a[0])?;
    let on = args::on_off(&a[1])?;
    let c = d.customer_mut(&a[0])?;
    c.on_hold = on;
    Ok(vec![format!("{} hold {}", c.code(), a[1])])
}

fn merge(d: &mut Depot, a: &Args) -> Result<Output> {
    d.merge_customers(&a[0], &a[1])?;
    Ok(vec![format!("merged {} into {}", a[0], a[1])])
}
