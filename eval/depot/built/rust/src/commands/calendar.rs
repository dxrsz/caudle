use super::{Args, Command, Output, args};
use crate::date::{Date, Month};
use crate::domain::Depot;
use crate::error::Result;
use crate::table::{Align::*, Table};

pub fn register(cmds: &mut Vec<Command>) {
    cmds.push(Command::change("holiday add", "holiday add DATE NAME", add));
    cmds.push(Command::query("holiday list", "holiday list", list));
    cmds.push(Command::query("calendar", "calendar YYYY-MM", calendar));
}

fn add(d: &mut Depot, a: &Args) -> Result<Output> {
    let date = Date::parse(&a[0])?;
    let name = args::name(&a[1])?;
    d.add_holiday(date, name.clone())?;
    Ok(vec![format!("added holiday {date} {} {name}", date.weekday_name())])
}

fn list(d: &mut Depot, _: &Args) -> Result<Output> {
    let mut t = Table::new(&[("date", Left), ("day", Left), ("name", Left)]);
    for (date, name) in &d.holidays {
        t.row(vec![date.to_string(), date.weekday_name().into(), name.clone()]);
    }
    Ok(t.render())
}

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

fn calendar(d: &mut Depot, a: &Args) -> Result<Output> {
    let m = Month::parse(&a[0])?;
    let mut out = vec![format!("{} {}", MONTHS[m.month as usize - 1], m.year), "Mo Tu We Th Fr Sa Su".to_string()];
    let first = m.first_day();
    let mut line = "   ".repeat(first.weekday() as usize);
    let mut day = first;
    while day <= m.last_day() {
        let mark = if d.is_working_day(day) { ' ' } else { '*' };
        line.push_str(&format!("{:>2}{mark}", day.ymd().2));
        if day.weekday() == 6 {
            out.push(line.trim_end().to_string());
            line = String::new();
        }
        day = day.add_days(1);
    }
    if !line.is_empty() {
        out.push(line.trim_end().to_string());
    }
    Ok(out)
}
