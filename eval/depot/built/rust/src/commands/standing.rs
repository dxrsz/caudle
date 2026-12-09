use super::{Args, Command, Output};
use crate::domain::Depot;
use crate::domain::customer::customer_code;
use crate::domain::standing::StandingRun;
use crate::error::Result;
use crate::fail;
use crate::table::{Align::*, Table};

const ADD_USAGE: &str = "standing add CUSTOMER WH every N days SKU:QTY...";

pub fn register(cmds: &mut Vec<Command>) {
    cmds.push(Command::change("standing add", ADD_USAGE, add));
    cmds.push(Command::change("standing stop", "standing stop ID", stop));
    cmds.push(Command::query("standing list", "standing list", list));
}

fn add(d: &mut Depot, a: &Args) -> Result<Output> {
    if a[2] != "every" || a[4] != "days" {
        fail!("usage: {ADD_USAGE}");
    }
    d.customer(&a[0])?;
    d.warehouse(&a[1])?;
    let every = match a[3].parse::<i64>() {
        Ok(n) if n > 0 && a[3].bytes().all(|b| b.is_ascii_digit()) => n,
        _ => fail!("invalid number of days {}", a[3]),
    };
    let mut items: Vec<(String, i64)> = Vec::new();
    for spec in &a[5..] {
        let Some((sku, q)) = spec.split_once(':') else { fail!("invalid item {spec}") };
        d.product(sku)?;
        let n = d.parse_qty(sku, q)?;
        match items.iter_mut().find(|(s, _)| s == sku) {
            Some(e) => e.1 += n,
            None => items.push((sku.to_string(), n)),
        }
    }
    let id = d.add_standing(&a[0], &a[1], every, items)?;
    Ok(vec![format!("added {}", d.standing_orders[&id].code())])
}

fn stop(d: &mut Depot, a: &Args) -> Result<Output> {
    let s = d.stop_standing(&a[0])?;
    Ok(vec![format!("stopped {}", s.code())])
}

fn list(d: &mut Depot, _: &Args) -> Result<Output> {
    let mut t =
        Table::new(&[("id", Left), ("customer", Left), ("wh", Left), ("every", Left), ("next", Left), ("items", Left)]);
    for s in d.standing_orders.values() {
        let items: Vec<String> = s.items.iter().map(|(sku, n)| format!("{sku}:{}", d.fmt_qty(sku, *n))).collect();
        t.row(vec![
            s.code(),
            customer_code(s.customer),
            s.warehouse.clone(),
            format!("{} days", s.every),
            s.next_after(d.today).to_string(),
            items.join(" "),
        ]);
    }
    Ok(t.render())
}

/// Runs the standing orders due today and says what happened.
pub fn run_due(d: &mut Depot) -> Output {
    d.run_standing_orders()
        .into_iter()
        .map(|(id, run)| {
            let code = crate::domain::ids::STANDING.format(id);
            match run {
                StandingRun::Shipped { order, invoice } => {
                    format!("standing {code}: shipped {} {}", d.order_code(order), d.invoice_code(invoice))
                }
                StandingRun::Skipped(why) => format!("standing {code}: skipped: {why}"),
            }
        })
        .collect()
}
