use super::{Args, Command, Output};
use crate::domain::Depot;
use crate::error::Result;
use crate::table::{Align::*, Table};

pub fn register(cmds: &mut Vec<Command>) {
    cmds.push(Command::change("count start", "count start WH", start));
    cmds.push(Command::change("count enter", "count enter WH SKU QTY", enter));
    cmds.push(Command::query("count show", "count show WH", show));
    cmds.push(Command::change("count finish", "count finish WH", finish));
    cmds.push(Command::change("count cancel", "count cancel WH", cancel));
}

/// A difference with its sign: `+2`, `-3`, `0`.
fn signed(n: i64) -> String {
    if n > 0 { format!("+{n}") } else { n.to_string() }
}

fn start(d: &mut Depot, a: &Args) -> Result<Output> {
    let n = d.start_count(&a[0])?;
    Ok(vec![format!("count started at {}: {n} products", a[0])])
}

fn enter(d: &mut Depot, a: &Args) -> Result<Output> {
    d.count(&a[0])?;
    d.product(&a[1])?;
    let qty = match d.parse_qty(&a[1], &a[2]) {
        Ok(n) => n,
        Err(_) if a[2] == "0" => 0,
        Err(e) => return Err(e),
    };
    d.enter_count(&a[0], &a[1], qty)?;
    Ok(vec![format!("{} {} counted {}", a[0], a[1], d.fmt_qty(&a[1], qty))])
}

fn show(d: &mut Depot, a: &Args) -> Result<Output> {
    let c = d.count(&a[0])?;
    let mut t = Table::new(&[("sku", Left), ("expected", Right), ("counted", Right), ("variance", Right)]);
    for sku in c.skus() {
        let exp = c.expected(&sku);
        let (counted, var) = match c.counted.get(&sku) {
            Some(&n) => (d.fmt_qty(&sku, n), signed(n - exp)),
            None => ("-".into(), "-".into()),
        };
        t.row(vec![sku.clone(), d.fmt_qty(&sku, exp), counted, var]);
    }
    Ok(t.render())
}

fn finish(d: &mut Depot, a: &Args) -> Result<Output> {
    let wh = &a[0];
    let mut out: Output = d
        .finish_count(wh)?
        .into_iter()
        .map(|(sku, exp, got)| {
            let (e, g) = (d.fmt_qty(&sku, exp), d.fmt_qty(&sku, got));
            format!("{wh} {sku} variance {} (expected {e}, counted {g})", signed(got - exp))
        })
        .collect();
    out.push(format!("count finished at {wh}"));
    Ok(out)
}

fn cancel(d: &mut Depot, a: &Args) -> Result<Output> {
    d.cancel_count(&a[0])?;
    Ok(vec![format!("count cancelled at {}", a[0])])
}
