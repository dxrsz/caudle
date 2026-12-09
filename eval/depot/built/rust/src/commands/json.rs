//! `export json`: records as JSON.

use super::{Args, Command, Output};
use crate::domain::customer::customer_code;
use crate::domain::invoice::{DocLine, Invoice};
use crate::domain::totals::Totals;
use crate::domain::{Customer, Depot, Order, Product};
use crate::error::Result;
use crate::fail;
use crate::json::Json;
use crate::money::Money;

pub fn register(cmds: &mut Vec<Command>) {
    cmds.push(Command::query("export json", "export json KIND [ID]", export));
}

fn money(m: Money) -> Json {
    Json::str(m.to_string())
}

fn product(d: &Depot, p: &Product) -> Json {
    Json::obj([
        ("sku", Json::str(&p.sku)),
        ("name", Json::str(&p.name)),
        ("price", money(p.price_on(d.today))),
        ("cost", money(d.product_cost(&p.sku))),
        ("category", Json::opt_str(p.category.as_ref())),
        ("unit", Json::str(p.unit.as_str())),
        ("taxclass", Json::opt_str(p.tax_class.as_ref())),
    ])
}

fn customer(d: &Depot, c: &Customer) -> Json {
    Json::obj([
        ("id", Json::str(c.code())),
        ("name", Json::str(&c.name)),
        ("city", Json::opt_str(c.city.as_ref())),
        ("tier", Json::str(c.tier.as_str())),
        ("exempt", Json::Bool(c.exempt)),
        ("terms", Json::Num(c.terms)),
        ("limit", money(c.limit)),
        ("hold", Json::Bool(c.on_hold)),
        ("since", Json::str(c.since.to_string())),
        ("owed", money(d.owed(c.id))),
        ("credit", money(d.credit(c.id))),
    ])
}

fn line(l: &DocLine) -> Vec<(String, Json)> {
    vec![
        ("sku".into(), Json::str(&l.sku)),
        ("name".into(), Json::str(&l.name)),
        ("qty".into(), Json::Num(l.qty)),
        ("price".into(), money(l.price)),
        ("discount_percent".into(), Json::Num(l.disc_pct)),
        ("amount".into(), money(l.amount)),
    ]
}

fn totals(t: &Totals, code: Option<&String>) -> Json {
    let taxes = t
        .taxes
        .iter()
        .map(|x| {
            Json::obj([("code", Json::str(&x.class)), ("percent", Json::Num(x.percent)), ("amount", money(x.amount))])
        })
        .collect();
    Json::obj([
        ("subtotal", money(t.subtotal)),
        ("discount_code", Json::opt_str(code)),
        ("discount", money(t.discount)),
        ("net", money(t.net)),
        ("taxes", Json::Arr(taxes)),
        ("total", money(t.total)),
    ])
}

fn order(d: &Depot, o: &Order) -> Json {
    let lines = d
        .doc_lines(o)
        .iter()
        .map(|l| {
            let mut m = line(l);
            let f = l.fulfilment;
            m.push(("reserved".into(), Json::Num(f.map_or(0, |f| f.reserved))));
            m.push(("backorder".into(), Json::Num(f.map_or(0, |f| f.backorder))));
            m.push(("shipped".into(), Json::Num(f.map_or(0, |f| f.shipped))));
            Json::Obj(m)
        })
        .collect();
    let invoices = d.invoices_for_order(o.id).map(|i| Json::str(i.code())).collect::<Vec<_>>();
    Json::obj([
        ("id", Json::str(o.code())),
        ("customer", Json::str(customer_code(o.customer))),
        ("status", Json::str(o.status.as_str())),
        ("warehouse", Json::opt_str(o.warehouse.as_ref())),
        ("created", Json::str(o.created.to_string())),
        ("confirmed", Json::opt_str(o.confirmed)),
        ("shipped", Json::opt_str(o.shipped)),
        ("cancelled", Json::opt_str(o.cancelled)),
        ("lines", Json::Arr(lines)),
        ("totals", totals(&d.order_totals(o), o.discount.as_ref())),
        ("invoices", Json::Arr(invoices)),
    ])
}

fn invoice(d: &Depot, i: &Invoice) -> Json {
    Json::obj([
        ("id", Json::str(i.code())),
        ("order", Json::str(d.order_ref(i.order))),
        ("customer", Json::str(customer_code(i.customer))),
        ("date", Json::str(i.date.to_string())),
        ("due", Json::str(i.due.to_string())),
        ("status", Json::str(i.status(d.today).as_str())),
        ("lines", Json::Arr(i.lines.iter().map(|l| Json::Obj(line(l))).collect())),
        ("totals", totals(&i.totals, i.discount_code.as_ref())),
        ("paid", money(i.paid)),
        ("credited", money(i.credited)),
        ("balance", money(i.balance())),
    ])
}

fn export(d: &mut Depot, a: &Args) -> Result<Output> {
    let id = a.get(1).map(String::as_str);
    let json = match (a[0].as_str(), id) {
        ("product", Some(id)) => product(d, d.product(id)?),
        ("product", None) => Json::Arr(d.products.values().map(|p| product(d, p)).collect()),
        ("customer", Some(id)) => customer(d, d.customer(id)?),
        ("customer", None) => Json::Arr(d.customers.values().map(|c| customer(d, c)).collect()),
        ("order", Some(id)) => order(d, d.order(id)?),
        ("order", None) => Json::Arr(d.orders.values().map(|o| order(d, o)).collect()),
        ("invoice", Some(id)) => invoice(d, d.invoice(id)?),
        ("invoice", None) => Json::Arr(d.invoices.values().map(|i| invoice(d, i)).collect()),
        (other, _) => fail!("cannot export {other}"),
    };
    Ok(json.pretty())
}
