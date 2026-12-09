use super::{Args, Command, Output, args};
use crate::domain::Depot;
use crate::domain::routes::Route;
use crate::error::Result;
use crate::fail;
use crate::table::{Align::*, Table};

pub fn register(cmds: &mut Vec<Command>) {
    cmds.push(Command::change("place add", "place add CODE NAME", place_add));
    cmds.push(Command::query("place list", "place list", place_list));
    cmds.push(Command::change("road add", "road add A B KM", road_add));
    cmds.push(Command::query("road list", "road list", road_list));
    cmds.push(Command::query("route", "route FROM TO", route));
}

/// `SHF -> LDS -> YRK (95 km)`
pub fn show_route(r: &Route) -> String {
    format!("{} ({} km)", r.places.join(" -> "), r.km)
}

fn place_add(d: &mut Depot, a: &Args) -> Result<Output> {
    let name = args::name(&a[1])?;
    d.add_place(&a[0], name)?;
    Ok(vec![format!("added {}", a[0])])
}

fn place_list(d: &mut Depot, _: &Args) -> Result<Output> {
    let mut t = Table::new(&[("code", Left), ("name", Left)]);
    for p in d.places.values() {
        t.row(vec![p.code.clone(), p.name.clone()]);
    }
    Ok(t.render())
}

fn road_add(d: &mut Depot, a: &Args) -> Result<Output> {
    d.place(&a[0])?;
    d.place(&a[1])?;
    let km: i64 = match a[2].parse() {
        Ok(n) if n > 0 && a[2].bytes().all(|b| b.is_ascii_digit()) => n,
        _ => fail!("invalid distance {}", a[2]),
    };
    d.add_road(&a[0], &a[1], km)?;
    Ok(vec![format!("road {} {} {km} km", a[0], a[1])])
}

fn road_list(d: &mut Depot, _: &Args) -> Result<Output> {
    let mut t = Table::new(&[("from", Left), ("to", Left), ("km", Right)]);
    for ((a, b), km) in &d.roads {
        t.row(vec![a.clone(), b.clone(), km.to_string()]);
    }
    Ok(t.render())
}

fn route(d: &mut Depot, a: &Args) -> Result<Output> {
    Ok(vec![show_route(&d.route(&a[0], &a[1])?)])
}
