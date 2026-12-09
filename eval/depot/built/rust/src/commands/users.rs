//! Users, and which commands each role may run.

use super::{Args, Command, Output};
use crate::domain::Depot;
use crate::domain::users::{Area, Role};
use crate::error::Result;
use crate::table::{Align::*, Table};

pub fn register(cmds: &mut Vec<Command>) {
    cmds.push(Command::change("user add", "user add NAME ROLE", add));
    cmds.push(Command::query("user list", "user list", list));
}

fn add(d: &mut Depot, a: &Args) -> Result<Output> {
    let role = Role::parse(&a[1])?;
    d.add_user(&a[0], role)?;
    Ok(vec![format!("added {}", a[0])])
}

fn list(d: &mut Depot, _: &Args) -> Result<Output> {
    let mut t = Table::new(&[("name", Left), ("role", Left)]);
    for u in d.all_users() {
        t.row(vec![u.name, u.role.to_string()]);
    }
    Ok(t.render())
}

/// The area of work a command (given its words after the name) belongs to.
pub fn area(cmd: &Command, args: &[String]) -> Area {
    if !cmd.mutates {
        return Area::View;
    }
    let first = cmd.name.split(' ').next().unwrap_or("");
    match cmd.name {
        "order ship" => Area::Warehouse,
        "order approve" | "order reject" => Area::Accounts,
        "customer hold" => Area::Accounts,
        "customer set" if args.get(1).is_some_and(|f| f == "limit") => Area::Accounts,
        _ => match first {
            "customer" | "order" | "discount" | "promo" | "return" | "standing" | "quote" => Area::Sales,
            "stock" | "warehouse" | "po" | "supplier" | "carrier" | "place" | "road" | "count" | "bin" | "transfer"
            | "carton" => Area::Warehouse,
            "payment" | "ledger" | "period" | "currency" | "dunning" | "budget" | "bill" | "year" => Area::Accounts,
            _ => Area::Admin,
        },
    }
}
