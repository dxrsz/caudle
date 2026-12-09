use super::{Args, Command, Output};
use crate::domain::Depot;
use crate::error::Result;
use crate::table::{Align::*, Table};

pub fn register(cmds: &mut Vec<Command>) {
    cmds.push(Command::change("snapshot save", "snapshot save NAME", save));
    cmds.push(Command::query("snapshot list", "snapshot list", list));
    cmds.push(Command::change("snapshot restore", "snapshot restore NAME", restore));
    cmds.push(Command::query("snapshot diff", "snapshot diff NAME", diff));
    cmds.push(Command::change("snapshot drop", "snapshot drop NAME", drop));
}

fn save(d: &mut Depot, a: &Args) -> Result<Output> {
    d.save_snapshot(&a[0])?;
    Ok(vec![format!("saved {}", a[0])])
}

fn list(d: &mut Depot, _: &Args) -> Result<Output> {
    let mut t = Table::new(&[("name", Left), ("date", Left), ("records", Right)]);
    for (name, s) in &d.snapshots {
        t.row(vec![name.clone(), s.date.to_string(), s.state.record_count().to_string()]);
    }
    Ok(t.render())
}

fn restore(d: &mut Depot, a: &Args) -> Result<Output> {
    d.restore_snapshot(&a[0])?;
    Ok(vec![format!("restored {}: {} {}", a[0], d.today, d.today.weekday_name())])
}

fn diff(d: &mut Depot, a: &Args) -> Result<Output> {
    let diffs: Vec<_> = d.diff_snapshot(&a[0])?.into_iter().filter(|k| k.added + k.removed + k.changed > 0).collect();
    if diffs.is_empty() {
        return Ok(vec!["no differences".to_string()]);
    }
    let mut t = Table::new(&[("kind", Left), ("added", Right), ("removed", Right), ("changed", Right)]);
    for k in diffs {
        t.row(vec![k.kind.to_string(), k.added.to_string(), k.removed.to_string(), k.changed.to_string()]);
    }
    Ok(t.render())
}

fn drop(d: &mut Depot, a: &Args) -> Result<Output> {
    d.drop_snapshot(&a[0])?;
    Ok(vec![format!("dropped {}", a[0])])
}
