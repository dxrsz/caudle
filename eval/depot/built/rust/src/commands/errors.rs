//! Looking up error codes.

use super::{Args, Command, Output};
use crate::domain::Depot;
use crate::error::Result;
use crate::errors::{self, CATALOG};
use crate::fail;
use crate::table::{Align::*, Table};

pub fn register(cmds: &mut Vec<Command>) {
    cmds.push(Command::query("errors list", "errors list [N]", list));
    cmds.push(Command::query("errors explain", "errors explain CODE", explain));
    // `errors count` is answered by the interpreter, which counts them.
    cmds.push(Command::query("errors count", "errors count", |_, _| Ok(Vec::new())));
}

fn list(_: &mut Depot, a: &Args) -> Result<Output> {
    let group = match a.first() {
        None => None,
        Some(g) => match g.parse::<u16>() {
            Ok(n) if (1..=8).contains(&n) && g.len() == 1 => Some(n),
            _ => fail!("invalid number {g}"),
        },
    };
    let mut kinds: Vec<_> = CATALOG.iter().filter(|k| group.is_none_or(|g| k.code / 1000 == g)).collect();
    kinds.sort_by_key(|k| k.code);
    let mut t = Table::new(&[("code", Left), ("message", Left)]);
    for k in kinds {
        t.row(vec![errors::show_code(k.code), k.pattern.to_string()]);
    }
    Ok(t.render())
}

fn explain(_: &mut Depot, a: &Args) -> Result<Output> {
    match errors::parse_code(&a[0]).and_then(errors::kind) {
        Some(k) => Ok(vec![format!("{}: {}", errors::show_code(k.code), k.pattern), k.explain.to_string()]),
        None => fail!("no error code {}", a[0]),
    }
}
