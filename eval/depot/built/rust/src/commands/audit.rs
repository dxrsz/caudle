use super::{Args, Command, Output};
use crate::domain::Depot;
use crate::error::Result;
use crate::fail;
use crate::table::{Align::*, Table};

const LIST_USAGE: &str = "audit list [last N] [match TEXT]";

pub fn register(cmds: &mut Vec<Command>) {
    cmds.push(Command::query("audit list", LIST_USAGE, list));
    cmds.push(Command::query("audit count", "audit count", count));
}

fn list(d: &mut Depot, a: &Args) -> Result<Output> {
    let mut last: Option<usize> = None;
    let mut pattern: Option<&str> = None;
    if !a.len().is_multiple_of(2) {
        fail!("usage: {LIST_USAGE}");
    }
    for pair in a.chunks(2) {
        match pair[0].as_str() {
            "last" => match pair[1].parse::<usize>() {
                Ok(n) if pair[1].bytes().all(|b| b.is_ascii_digit()) => last = Some(n),
                _ => fail!("invalid number {}", pair[1]),
            },
            "match" => pattern = Some(&pair[1]),
            _ => fail!("usage: {LIST_USAGE}"),
        }
    }
    let matching: Vec<_> = d.audit.entries.iter().filter(|e| pattern.is_none_or(|p| e.command.contains(p))).collect();
    let skip = last.map_or(0, |n| matching.len().saturating_sub(n));
    let mut t = Table::new(&[("seq", Right), ("date", Left), ("user", Left), ("command", Left)]);
    for e in &matching[skip..] {
        t.row(vec![e.seq.to_string(), e.date.to_string(), e.user.clone(), e.command.clone()]);
    }
    Ok(t.render())
}

fn count(d: &mut Depot, _: &Args) -> Result<Output> {
    Ok(vec![d.audit.entries.len().to_string()])
}
