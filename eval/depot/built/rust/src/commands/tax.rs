use super::{Args, Command, Output, args};
use crate::domain::Depot;
use crate::domain::tax::TaxClass;
use crate::error::Result;
use crate::table::{Align::*, Table};

pub fn register(cmds: &mut Vec<Command>) {
    cmds.push(Command::change("taxclass add", "taxclass add CODE PERCENT", add));
    cmds.push(Command::query("taxclass list", "taxclass list", list));
}

fn add(d: &mut Depot, a: &Args) -> Result<Output> {
    let percent = args::percent(&a[1])?;
    d.add_tax_class(TaxClass { code: a[0].clone(), percent })?;
    Ok(vec![format!("added {}", a[0])])
}

fn list(d: &mut Depot, _: &Args) -> Result<Output> {
    let mut t = Table::new(&[("code", Left), ("percent", Right)]);
    for tc in d.tax_classes.values() {
        t.row(vec![tc.code.clone(), format!("{}%", tc.percent)]);
    }
    Ok(t.render())
}
