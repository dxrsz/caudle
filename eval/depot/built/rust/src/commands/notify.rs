//! Notification rules, the outbox, and turning events into messages.

use super::documents::{invoice_document, order_document};
use super::{Args, Command, Output};
use crate::domain::Depot;
use crate::domain::customer::customer_code;
use crate::domain::notify::Event;
use crate::error::Result;
use crate::fail;
use crate::lexer::split_words_full;
use crate::script::Value;
use crate::table::{Align::*, Table};
use crate::template::{self, Document};

const ADD_USAGE: &str = "notify add EVENT TO TEXT [when EXPRESSION]";

pub fn register(cmds: &mut Vec<Command>) {
    cmds.push(Command::change("notify add", "notify add EVENT TO TEXT [when EXPRESSION...]", add));
    cmds.push(Command::change("notify remove", "notify remove N", remove));
    cmds.push(Command::query("notify list", "notify list", list));
    cmds.push(Command::query("outbox list", "outbox list", outbox_list));
    cmds.push(Command::query("outbox show", "outbox show N", outbox_show));
    cmds.push(Command::change("outbox clear", "outbox clear", outbox_clear));
}

fn number(s: &str) -> Result<u32> {
    match s.parse::<u32>() {
        Ok(n) if s.bytes().all(|b| b.is_ascii_digit()) => Ok(n),
        _ => fail!("invalid number {s}"),
    }
}

fn add(d: &mut Depot, a: &Args) -> Result<Output> {
    let words = split_words_full(a.raw)?;
    let when = match words.get(3) {
        None => None,
        Some(w) if w.text == "when" && !w.quoted && words.len() > 4 => Some(a.raw[words[4].start..].trim().to_string()),
        Some(_) => fail!("usage: {ADD_USAGE}"),
    };
    let no = d.add_rule(&a[0], &a[1], &a[2], when)?;
    Ok(vec![format!("added rule {no}")])
}

fn remove(d: &mut Depot, a: &Args) -> Result<Output> {
    let no = number(&a[0])?;
    d.remove_rule(no)?;
    Ok(vec![format!("removed rule {no}")])
}

fn list(d: &mut Depot, _: &Args) -> Result<Output> {
    let mut t = Table::new(&[("no", Right), ("event", Left), ("to", Left), ("text", Left), ("when", Left)]);
    for r in &d.rules {
        let when = r.when.clone().unwrap_or_else(|| "-".into());
        t.row(vec![r.no.to_string(), r.event.clone(), r.to.clone(), r.text.clone(), when]);
    }
    Ok(t.render())
}

fn outbox_list(d: &mut Depot, _: &Args) -> Result<Output> {
    let mut t = Table::new(&[("no", Right), ("date", Left), ("to", Left), ("event", Left)]);
    for m in &d.outbox {
        t.row(vec![m.no.to_string(), m.date.to_string(), m.to.clone(), m.event.clone()]);
    }
    Ok(t.render())
}

fn outbox_show(d: &mut Depot, a: &Args) -> Result<Output> {
    let no = number(&a[0])?;
    let Some(m) = d.outbox.iter().find(|m| m.no == no) else { fail!("no message {no}") };
    Ok(vec![
        format!("no: {}", m.no),
        format!("date: {}", m.date),
        format!("to: {}", m.to),
        format!("event: {}", m.event),
        m.text.clone(),
    ])
}

fn outbox_clear(d: &mut Depot, _: &Args) -> Result<Output> {
    let n = d.outbox.len();
    d.outbox.clear();
    Ok(vec![format!("cleared {n}")])
}

/// The fields an event's messages can use.
fn event_document(d: &Depot, e: &Event) -> Option<Document> {
    let text = |s: String| Value::Text(s);
    Some(match e {
        Event::OrderConfirmed(id) | Event::OrderShipped(id) => order_document(d, d.orders.get(id)?),
        Event::InvoiceRaised(id) => invoice_document(d, d.invoices.get(id)?),
        Event::BackorderFilled { order, sku, qty } => {
            let mut doc = order_document(d, d.orders.get(order)?);
            doc.fields.push(("sku", text(sku.clone())));
            doc.fields.push(("qty", Value::Int(*qty)));
            doc
        }
        Event::PaymentReceived(id) => {
            let p = d.payments.get(id)?;
            let c = d.customers.get(&p.customer)?;
            Document {
                fields: vec![
                    ("id", text(p.code())),
                    ("customer.id", text(customer_code(p.customer))),
                    ("customer.name", text(c.name.clone())),
                    ("date", Value::Date(p.date)),
                    ("amount", Value::Money(p.amount)),
                ],
                lines: Vec::new(),
            }
        }
        Event::ReturnCreated(id) => {
            let r = d.returns.get(id)?;
            let c = d.customers.get(&r.customer)?;
            Document {
                fields: vec![
                    ("id", text(r.code())),
                    ("order", text(d.order_code(r.order))),
                    ("customer.id", text(customer_code(r.customer))),
                    ("customer.name", text(c.name.clone())),
                    ("date", Value::Date(r.date)),
                    ("sku", text(r.sku.clone())),
                    ("qty", Value::Int(r.qty)),
                    ("reason", text(r.reason.to_string())),
                    ("value", Value::Money(r.value)),
                ],
                lines: Vec::new(),
            }
        }
        Event::StockLow { wh, sku, available } => Document {
            fields: vec![
                ("wh", text(wh.clone())),
                ("sku", text(sku.clone())),
                ("name", text(d.product_name(sku))),
                ("available", Value::Int(*available)),
                ("reorder", Value::Int(d.products.get(sku).map_or(0, |p| p.reorder))),
            ],
            lines: Vec::new(),
        },
    })
}

/// Turns the events the last command raised into messages, by the rules.
/// A rule whose text or condition cannot be worked out sends nothing.
pub fn dispatch(d: &mut Depot) {
    let events = std::mem::take(&mut d.events);
    for e in &events {
        let Some(doc) = event_document(d, e) else { continue };
        let rules: Vec<_> = d.rules.iter().filter(|r| r.event == e.name()).cloned().collect();
        for r in rules {
            if let Some(w) = &r.when
                && !template::condition(w, &doc).unwrap_or(false)
            {
                continue;
            }
            if let Ok(text) = template::fill_line(&r.text, &doc) {
                d.send(&r.to, &r.event, text);
            }
        }
    }
}
