use super::{Args, Command, Output};
use crate::date::Date;
use crate::domain::Depot;
use crate::domain::currency::{BASE, Rate};
use crate::error::Result;
use crate::table::{Align::*, Table};

pub fn register(cmds: &mut Vec<Command>) {
    cmds.push(Command::change("currency add", "currency add CODE", add));
    cmds.push(Command::change("currency rate", "currency rate CODE RATE [DATE]", rate));
    cmds.push(Command::query("currency list", "currency list", list));
}

fn add(d: &mut Depot, a: &Args) -> Result<Output> {
    d.add_currency(&a[0])?;
    Ok(vec![format!("added {}", a[0])])
}

fn rate(d: &mut Depot, a: &Args) -> Result<Output> {
    d.currency(&a[0])?;
    let r = Rate::parse(&a[1])?;
    let from = a.get(2).map(|s| Date::parse(s)).transpose()?.unwrap_or(d.today);
    d.set_rate_from(&a[0], r, from)?;
    Ok(vec![format!("{} rate {r} from {from}", a[0])])
}

fn list(d: &mut Depot, _: &Args) -> Result<Output> {
    let mut rows: Vec<(String, String, String)> = vec![(BASE.into(), Rate::ONE.to_string(), "base".into())];
    for c in d.currencies.values() {
        let (rate, since) = match c.rates.iter().rev().find(|(from, _)| *from <= d.today).or(c.rates.first()) {
            Some((from, r)) => (r.to_string(), from.to_string()),
            None => ("-".into(), "-".into()),
        };
        rows.push((c.code.clone(), rate, since));
    }
    rows.sort();
    let mut t = Table::new(&[("code", Left), ("rate", Right), ("since", Left)]);
    for (c, r, s) in rows {
        t.row(vec![c, r, s]);
    }
    Ok(t.render())
}
