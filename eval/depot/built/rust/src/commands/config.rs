use super::{Args, Command, Output};
use crate::domain::Depot;
use crate::domain::config::{Config, KEYS};
use crate::error::Result;
use crate::table::{Align::*, Table};

pub fn register(cmds: &mut Vec<Command>) {
    cmds.push(Command::change("config set", "config set KEY VALUE", set));
    cmds.push(Command::query("config get", "config get KEY", get));
    cmds.push(Command::query("config list", "config list", list));
}

fn set(d: &mut Depot, a: &Args) -> Result<Output> {
    let old = d.config.get(&a[0])?;
    d.config.set(&a[0], &a[1])?;
    d.apply_settings();
    Ok(vec![format!("{} {old} -> {}", a[0], d.config.get(&a[0])?)])
}

fn get(d: &mut Depot, a: &Args) -> Result<Output> {
    Ok(vec![d.config.get(&a[0])?])
}

fn list(d: &mut Depot, _: &Args) -> Result<Output> {
    let defaults = Config::default();
    let mut t = Table::new(&[("key", Left), ("value", Left), ("default", Left)]);
    for k in KEYS {
        t.row(vec![k.to_string(), d.config.get(k)?, defaults.get(k)?]);
    }
    Ok(t.render())
}
