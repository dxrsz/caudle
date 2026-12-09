use super::{Args, Command, Output};
use crate::domain::Depot;
use crate::domain::jobs::{Job, Schedule};
use crate::error::Result;
use crate::fail;
use crate::lexer::split_words_full;
use crate::table::{Align::*, Table};

const ADD_USAGE: &str = "job add NAME every N days COMMAND... | job add NAME monthly DAY COMMAND...";

pub fn register(cmds: &mut Vec<Command>) {
    cmds.push(Command::change("job add", ADD_USAGE, add));
    cmds.push(Command::change("job remove", "job remove NAME", remove));
    cmds.push(Command::query("job list", "job list", list));
}

fn add(d: &mut Depot, a: &Args) -> Result<Output> {
    let words = split_words_full(a.raw)?;
    let num = |s: &str| s.parse::<i64>().ok().filter(|n| *n > 0 && s.bytes().all(|b| b.is_ascii_digit()));
    let (schedule, rest) = match a.words {
        [_, every, n, days, ..] if every == "every" && days == "days" && words.len() > 4 => match num(n) {
            Some(n) => (Schedule::Every(n), 4),
            None => fail!("invalid number of days {n}"),
        },
        [_, monthly, day, ..] if monthly == "monthly" && words.len() > 3 => match num(day) {
            Some(n) if n <= 31 => (Schedule::Monthly(n as u32), 3),
            _ => fail!("invalid day {day}"),
        },
        _ => fail!("usage: {ADD_USAGE}"),
    };
    let command = a.raw[words[rest].start..].trim().to_string();
    let job = Job { name: a[0].clone(), schedule, added: d.today, command, user: d.actor.clone() };
    d.add_job(job)?;
    Ok(vec![format!("added {}", a[0])])
}

fn remove(d: &mut Depot, a: &Args) -> Result<Output> {
    let j = d.remove_job(&a[0])?;
    Ok(vec![format!("removed {}", j.name)])
}

fn list(d: &mut Depot, _: &Args) -> Result<Output> {
    let mut t = Table::new(&[("name", Left), ("schedule", Left), ("next", Left), ("command", Left)]);
    for j in &d.jobs {
        t.row(vec![j.name.clone(), j.schedule.to_string(), j.next_after(d.today).to_string(), j.command.clone()]);
    }
    Ok(t.render())
}
