use super::{Args, Command, Output};
use crate::domain::Depot;
use crate::error::Result;

pub fn register(cmds: &mut Vec<Command>) {
    cmds.push(Command::query("echo", "echo [WORDS...]", echo));
    cmds.push(Command::query("version", "version", version));
}

fn echo(_: &mut Depot, args: &Args) -> Result<Output> {
    Ok(vec![args.join(" ")])
}

fn version(_: &mut Depot, _: &Args) -> Result<Output> {
    Ok(vec!["depot 0.1".to_string()])
}
