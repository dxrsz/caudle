use super::{Args, Command, Output};
use crate::domain::Depot;
use crate::error::Result;

pub fn register(cmds: &mut Vec<Command>) {
    cmds.push(Command::query("check", "check", check));
    cmds.push(Command::change("debug poke", "debug poke WHAT ID FIELD VALUE", poke));
}

fn check(d: &mut Depot, _: &Args) -> Result<Output> {
    let problems = d.integrity_problems();
    if problems.is_empty() {
        return Ok(vec!["ok".to_string()]);
    }
    Ok(problems)
}

fn poke(d: &mut Depot, a: &Args) -> Result<Output> {
    Ok(vec![d.poke(&a[0], &a[1], &a[2], &a[3])?])
}
