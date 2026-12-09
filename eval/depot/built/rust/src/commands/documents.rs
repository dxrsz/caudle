//! Printing orders and invoices through templates.

use super::{Args, Command, Output};
use crate::domain::Order;
use crate::domain::invoice::{DocLine, Invoice};
use crate::domain::totals::Totals;
use crate::domain::{Customer, Depot};
use crate::error::Result;
use crate::fail;
use crate::script::Value;
use crate::template::{self, Document};

pub fn register(cmds: &mut Vec<Command>) {
    cmds.push(Command::change("template define", "template define NAME", define).reading_data("end"));
    cmds.push(Command::query("print invoice", INVOICE_USAGE, print_invoice));
    cmds.push(Command::query("print order", ORDER_USAGE, print_order));
}

const INVOICE_USAGE: &str = "print invoice ID [using NAME]";
const ORDER_USAGE: &str = "print order ID [using NAME]";

const LINES_TABLE: &str = "\
SKU           NAME                       QTY       PRICE      AMOUNT
------------  ------------------------  ----  ----------  ----------
{{#each lines}}
{{sku|left:12}}  {{name|left:24}}  {{qty|pad:4}}  {{price|pad:10}}  {{amount|pad:10}}
{{/each}}
subtotal: {{subtotal}}
{{#if discount > 0}}
discount: {{discount}}
{{/if}}
net: {{net}}
tax: {{tax}}
total: {{total}}";

fn builtin_invoice() -> Vec<String> {
    let head = "\
invoice: {{id}}
order: {{order}}
customer: {{customer.id}} {{customer.name}}
city: {{customer.city}}
date: {{date}}
due: {{due}}";
    let tail = "\
paid: {{paid}}
balance: {{balance}}
status: {{status}}";
    [head, LINES_TABLE, tail].iter().flat_map(|s| s.lines()).map(str::to_string).collect()
}

fn builtin_order() -> Vec<String> {
    let head = "\
order: {{id}}
customer: {{customer.id}} {{customer.name}}
city: {{customer.city}}
date: {{date}}
status: {{status}}";
    [head, LINES_TABLE].iter().flat_map(|s| s.lines()).map(str::to_string).collect()
}

fn define(d: &mut Depot, a: &Args) -> Result<Output> {
    let name = &a[0];
    template::check(a.data)?;
    d.templates.insert(name.clone(), a.data.to_vec());
    Ok(vec![format!("defined {name}")])
}

/// The template to use: a named one, or the built-in.
fn choose(d: &Depot, a: &Args, builtin: fn() -> Vec<String>, usage: &str) -> Result<Vec<String>> {
    match (a.get(1).map(String::as_str), a.get(2)) {
        (None, None) => Ok(builtin()),
        (Some("using"), Some(name)) => match d.templates.get(name) {
            Some(t) => Ok(t.clone()),
            None => fail!("no template {name}"),
        },
        _ => fail!("usage: {usage}"),
    }
}

fn text(s: impl Into<String>) -> Value {
    Value::Text(s.into())
}

fn common(c: Option<&Customer>, code: String, id: String, date: Value, t: &Totals) -> Vec<(&'static str, Value)> {
    vec![
        ("id", text(id)),
        ("customer.id", text(code)),
        ("customer.name", text(c.map_or("", |c| c.name.as_str()))),
        ("customer.city", text(c.and_then(|c| c.city.as_deref()).unwrap_or("-"))),
        ("date", date),
        ("subtotal", Value::Money(t.subtotal)),
        ("discount", Value::Money(t.discount)),
        ("net", Value::Money(t.net)),
        ("tax", Value::Money(t.tax)),
        ("total", Value::Money(t.total)),
    ]
}

fn lines(lines: &[DocLine]) -> Vec<Vec<(&'static str, Value)>> {
    lines
        .iter()
        .map(|l| {
            vec![
                ("sku", text(&l.sku)),
                ("name", text(&l.name)),
                ("qty", Value::Int(l.qty)),
                ("price", Value::Money(l.price)),
                ("amount", Value::Money(l.amount)),
            ]
        })
        .collect()
}

fn print_invoice(d: &mut Depot, a: &Args) -> Result<Output> {
    let inv = d.invoice(&a[0])?;
    let tpl = choose(d, a, builtin_invoice, INVOICE_USAGE)?;
    template::render(&tpl, &invoice_document(d, inv))
}

/// An invoice's fields, for templates and notifications.
pub fn invoice_document(d: &Depot, inv: &Invoice) -> Document {
    let c = d.customers.get(&inv.customer);
    let code = crate::domain::customer::customer_code(inv.customer);
    let mut fields = common(c, code, inv.code(), Value::Date(inv.date), &inv.totals);
    fields.extend([
        ("order", text(d.order_ref(inv.order))),
        ("due", Value::Date(inv.due)),
        ("paid", Value::Money(inv.paid)),
        ("balance", Value::Money(inv.balance())),
        ("status", text(inv.status(d.today).as_str())),
    ]);
    Document { fields, lines: lines(&inv.lines) }
}

fn print_order(d: &mut Depot, a: &Args) -> Result<Output> {
    let o = d.order(&a[0])?;
    let tpl = choose(d, a, builtin_order, ORDER_USAGE)?;
    template::render(&tpl, &order_document(d, o))
}

/// An order's fields, for templates and notifications.
pub fn order_document(d: &Depot, o: &Order) -> Document {
    let c = d.customers.get(&o.customer);
    let totals = d.order_totals(o);
    let code = crate::domain::customer::customer_code(o.customer);
    let mut fields = common(c, code, o.code(), Value::Date(o.created), &totals);
    fields.push(("status", text(o.status.as_str())));
    Document { fields, lines: lines(&d.doc_lines(o)) }
}
