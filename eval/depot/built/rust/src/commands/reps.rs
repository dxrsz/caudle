use super::{Args, Command, Output, args};
use crate::date::Month;
use crate::domain::Depot;
use crate::domain::customer::customer_code;
use crate::domain::reps::Plan;
use crate::error::Result;
use crate::fail;
use crate::money::Money;
use crate::table::{Align::*, Table};

pub fn register(cmds: &mut Vec<Command>) {
    cmds.push(Command::change("rep add", "rep add NAME", add));
    cmds.push(Command::change("commission plan", "commission plan UPTO:PERCENT... rest:PERCENT", plan));
    cmds.push(Command::query("report commission", "report commission YYYY-MM [REP]", report));
}

fn add(d: &mut Depot, a: &Args) -> Result<Output> {
    let name = args::name(&a[0])?;
    let id = d.add_rep(name);
    Ok(vec![format!("added {}", d.reps[&id].code())])
}

fn plan(d: &mut Depot, a: &Args) -> Result<Output> {
    let mut p = Plan::default();
    let mut rest = None;
    for spec in a.iter() {
        let Some((upto, pct)) = spec.split_once(':') else { fail!("invalid slice {spec}") };
        let pct = args::percent(pct)?;
        if rest.is_some() {
            fail!("rest must come last");
        }
        if upto == "rest" {
            rest = Some(pct);
            continue;
        }
        let upto = args::positive_money(upto)?;
        if p.slices.last().is_some_and(|(u, _)| upto <= *u) {
            fail!("slices must rise");
        }
        p.slices.push((upto, pct));
    }
    let Some(rest) = rest else { fail!("usage: commission plan UPTO:PERCENT... rest:PERCENT") };
    p.rest = rest;
    let mut parts: Vec<String> = p.slices.iter().map(|(u, pct)| format!("{u}:{pct}%")).collect();
    parts.push(format!("rest:{rest}%"));
    d.commission_plan = p;
    Ok(vec![format!("commission plan: {}", parts.join(" "))])
}

fn report(d: &mut Depot, a: &Args) -> Result<Output> {
    let m = Month::parse(&a[0])?;
    if let Some(code) = a.get(1) {
        let rep = d.rep(code)?.id;
        let docs = d.rep_sales(rep, m);
        let mut t = Table::new(&[("document", Left), ("date", Left), ("customer", Left), ("net", Right)]);
        for doc in &docs {
            t.row(vec![doc.code.clone(), doc.date.to_string(), customer_code(doc.customer), doc.net.to_string()]);
        }
        let sales: Money = docs.iter().map(|x| x.net).sum();
        let mut out = t.render();
        out.push(format!("sales: {sales}"));
        out.push(format!("commission: {}", d.commission_plan.commission(sales)));
        return Ok(out);
    }
    let mut t = Table::new(&[("rep", Left), ("name", Left), ("sales", Right), ("commission", Right)]);
    let (mut total_sales, mut total_comm) = (Money::ZERO, Money::ZERO);
    for r in d.reps.values() {
        let sales: Money = d.rep_sales(r.id, m).iter().map(|x| x.net).sum();
        let comm = d.commission_plan.commission(sales);
        total_sales += sales;
        total_comm += comm;
        t.row(vec![r.code(), r.name.clone(), sales.to_string(), comm.to_string()]);
    }
    if t.is_empty() {
        return Ok(t.render());
    }
    t.row(vec!["TOTAL".into(), String::new(), total_sales.to_string(), total_comm.to_string()]);
    Ok(t.render())
}
