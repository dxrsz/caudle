use super::{Args, Command, Output};
use crate::date::Date;
use crate::domain::Depot;
use crate::error::Result;
use crate::fail;

pub fn register(cmds: &mut Vec<Command>) {
    cmds.push(Command::query("date", "date", show));
    cmds.push(Command::change("date set", "date set YYYY-MM-DD", set));
    cmds.push(Command::change("date advance", "date advance N [working]", advance));
}

fn line(day: Date) -> Output {
    vec![format!("{day} {}", day.weekday_name())]
}

fn show(d: &mut Depot, _: &Args) -> Result<Output> {
    Ok(line(d.today))
}

fn set(d: &mut Depot, a: &Args) -> Result<Output> {
    let new = Date::parse(&a[0])?;
    d.set_date(new)?;
    Ok(line(new))
}

fn advance(d: &mut Depot, a: &Args) -> Result<Output> {
    let n: i64 = match a[0].parse() {
        Ok(n) if n >= 0 && a[0].bytes().all(|b| b.is_ascii_digit()) => n,
        _ => fail!("invalid number of days {}", a[0]),
    };
    let to = match a.get(1).map(String::as_str) {
        None => d.today.add_days(n),
        Some("working") => d.add_working_days(d.today, n),
        Some(_) => fail!("usage: date advance N [working]"),
    };
    d.set_date(to)?;
    Ok(line(to))
}
