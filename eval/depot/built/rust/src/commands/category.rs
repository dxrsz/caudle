use super::{Args, Command, Output, args};
use crate::domain::Depot;
use crate::domain::category::Category;
use crate::error::Result;

pub fn register(cmds: &mut Vec<Command>) {
    cmds.push(Command::change("category add", "category add CODE NAME [PARENT]", add));
    cmds.push(Command::change("category remove", "category remove CODE", remove));
    cmds.push(Command::query("category tree", "category tree", tree));
}

fn add(d: &mut Depot, a: &Args) -> Result<Output> {
    let name = args::name(&a[1])?;
    d.add_category(Category { code: a[0].clone(), name, parent: a.get(2).cloned() })?;
    Ok(vec![format!("added {}", a[0])])
}

fn remove(d: &mut Depot, a: &Args) -> Result<Output> {
    let c = d.remove_category(&a[0])?;
    Ok(vec![format!("removed {}", c.code)])
}

fn tree(d: &mut Depot, _: &Args) -> Result<Output> {
    fn walk(d: &Depot, parent: Option<&str>, depth: usize, out: &mut Output) {
        for c in d.child_categories(parent) {
            out.push(format!("{}{}  {}", "  ".repeat(depth), c.code, c.name));
            walk(d, Some(&c.code), depth + 1, out);
        }
    }
    let mut out = Vec::new();
    walk(d, None, 0, &mut out);
    if out.is_empty() {
        out.push("(none)".to_string());
    }
    Ok(out)
}
