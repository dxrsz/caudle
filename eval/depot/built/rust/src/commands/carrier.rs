use super::{Args, Command, Output, args};
use crate::domain::Depot;
use crate::error::Result;
use crate::fail;

pub fn register(cmds: &mut Vec<Command>) {
    cmds.push(Command::change("carrier add", "carrier add CODE NAME", add));
    cmds.push(Command::change("carrier rate", "carrier rate CODE ZONE UPTO_GRAMS PRICE", rate));
}

fn add(d: &mut Depot, a: &Args) -> Result<Output> {
    let name = args::name(&a[1])?;
    d.add_carrier(&a[0], name)?;
    Ok(vec![format!("added {}", a[0])])
}

fn rate(d: &mut Depot, a: &Args) -> Result<Output> {
    d.carrier(&a[0])?;
    let zone = args::name(&a[1])?;
    let upto: i64 = match a[2].parse() {
        Ok(n) if n > 0 && a[2].bytes().all(|b| b.is_ascii_digit()) => n,
        _ => fail!("invalid weight {}", a[2]),
    };
    let price = args::price(&a[3])?;
    d.set_rate(&a[0], &zone, upto, price)?;
    Ok(vec![format!("{} {zone} up to {upto}g {price}", a[0])])
}
