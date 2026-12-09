use super::{Args, Command, Output, render};
use crate::domain::Depot;
use crate::domain::currency::in_currency;
use crate::domain::customer::customer_code;
use crate::domain::quotes::QuoteStatus;
use crate::error::Result;
use crate::fail;
use crate::table::{Align::*, Table};

pub fn register(cmds: &mut Vec<Command>) {
    cmds.push(Command::change("quote new", "quote new CUSTOMER [DAYS]", new));
    cmds.push(Command::change("quote add", "quote add QUOTE SKU QTY", add));
    cmds.push(Command::change("quote remove", "quote remove QUOTE SKU", remove));
    cmds.push(Command::change("quote discount", "quote discount QUOTE CODE|none", discount));
    cmds.push(Command::query("quote show", "quote show QUOTE", show));
    cmds.push(Command::query("quote list", "quote list", list));
    cmds.push(Command::change("quote accept", "quote accept QUOTE", accept));
    cmds.push(Command::change("quote lose", "quote lose QUOTE REASON", lose));
    cmds.push(Command::query("report quotes", "report quotes", report));
}

fn new(d: &mut Depot, a: &Args) -> Result<Output> {
    d.customer(&a[0])?;
    let days = match a.get(1) {
        None => 14,
        Some(s) => match s.parse::<i64>() {
            Ok(n) if n >= 0 && s.bytes().all(|b| b.is_ascii_digit()) => n,
            _ => fail!("invalid number of days {s}"),
        },
    };
    let id = d.new_quote(&a[0], days)?;
    Ok(vec![format!("added {}", d.quotes[&id].code())])
}

fn add(d: &mut Depot, a: &Args) -> Result<Output> {
    d.quote(&a[0])?;
    d.product(&a[1])?;
    let qty = d.parse_qty(&a[1], &a[2])?;
    let n = d.add_to_quote(&a[0], &a[1], qty)?;
    Ok(vec![format!("{} {} qty {}", a[0], a[1], d.fmt_qty(&a[1], n))])
}

fn remove(d: &mut Depot, a: &Args) -> Result<Output> {
    d.remove_from_quote(&a[0], &a[1])?;
    Ok(vec![format!("removed {} from {}", a[1], a[0])])
}

fn discount(d: &mut Depot, a: &Args) -> Result<Output> {
    let code = if a[1] == "none" { None } else { Some(a[1].as_str()) };
    d.set_quote_discount(&a[0], code)?;
    Ok(vec![format!("{} discount {}", a[0], a[1])])
}

fn show(d: &mut Depot, a: &Args) -> Result<Output> {
    let q = d.quote(&a[0])?;
    let c = &d.customers[&q.doc.customer];
    let mut out = vec![
        format!("quote: {}", q.code()),
        format!("customer: {} {}", c.code(), c.name),
        format!("status: {}", q.status(d.today)),
        format!("created: {}", q.doc.created),
        format!("expires: {}", q.expires),
    ];
    if let Some(r) = &q.lost_reason {
        out.push(format!("lost: {r}"));
    }
    if let Some(o) = q.order {
        out.push(format!("order: {}", d.order_code(o)));
    }
    let mut lines = d.doc_lines(&q.doc);
    for l in &mut lines {
        l.fulfilment = None;
    }
    out.extend(render::lines_table(&lines, &q.doc.currency));
    out.extend(render::closing(&d.order_totals(&q.doc)));
    Ok(out)
}

fn list(d: &mut Depot, _: &Args) -> Result<Output> {
    let mut t =
        Table::new(&[("quote", Left), ("customer", Left), ("expires", Left), ("total", Right), ("status", Left)]);
    for q in d.quotes.values() {
        t.row(vec![
            q.code(),
            customer_code(q.doc.customer),
            q.expires.to_string(),
            in_currency(d.order_totals(&q.doc).total, &q.doc.currency),
            q.status(d.today).to_string(),
        ]);
    }
    Ok(t.render())
}

fn accept(d: &mut Depot, a: &Args) -> Result<Output> {
    let id = d.accept_quote(&a[0])?;
    Ok(vec![format!("{} accepted: order {}", a[0], d.order_code(id))])
}

fn lose(d: &mut Depot, a: &Args) -> Result<Output> {
    d.lose_quote(&a[0], &a[1])?;
    Ok(vec![format!("{} lost", a[0])])
}

fn report(d: &mut Depot, _: &Args) -> Result<Output> {
    let count = |s: QuoteStatus| d.quotes.values().filter(|q| q.status(d.today) == s).count();
    let (acc, lost, exp, open) =
        (count(QuoteStatus::Accepted), count(QuoteStatus::Lost), count(QuoteStatus::Expired), count(QuoteStatus::Open));
    let closed = acc + lost + exp;
    let conversion = if closed == 0 {
        "-".to_string()
    } else {
        let tenths = crate::money::Money(acc as i64 * 1000).scale(1, closed as i64).cents();
        format!("{}.{}%", tenths / 10, tenths % 10)
    };
    Ok(vec![
        format!("accepted: {acc}"),
        format!("lost: {lost}"),
        format!("expired: {exp}"),
        format!("open: {open}"),
        format!("conversion: {conversion}"),
    ])
}
