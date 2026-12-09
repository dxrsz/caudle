//! Records that `find` and `summarize` work over: each kind is a list of
//! named fields with values.

use crate::domain::Depot;
use crate::domain::customer::customer_code;
use crate::error::Result;
use crate::fail;
use crate::script::Value;
use crate::script::expr::{self, Env, Expr};
use crate::script::functions::call_function;
use crate::table::{Align, Align::*};

/// A kind of record.
pub struct Kind {
    pub fields: &'static [(&'static str, Align)],
    pub default: &'static [&'static str],
    pub rows: fn(&Depot) -> Vec<Vec<Value>>,
}

pub fn kind(what: &str) -> Option<Kind> {
    Some(match what {
        "products" => Kind {
            fields: &[
                ("sku", Left),
                ("name", Left),
                ("price", Right),
                ("cost", Right),
                ("category", Left),
                ("unit", Left),
                ("taxclass", Left),
                ("tags", Left),
            ],
            default: &["sku", "name", "price", "category", "unit"],
            rows: product_rows,
        },
        "customers" => Kind {
            fields: &[
                ("id", Left),
                ("name", Left),
                ("city", Left),
                ("tier", Left),
                ("owed", Right),
                ("credit", Right),
                ("limit", Right),
                ("hold", Left),
                ("tags", Left),
            ],
            default: &["id", "name", "city", "tier"],
            rows: customer_rows,
        },
        "orders" => Kind {
            fields: &[
                ("id", Left),
                ("customer", Left),
                ("status", Left),
                ("created", Left),
                ("lines", Right),
                ("total", Right),
                ("tags", Left),
            ],
            default: &["id", "customer", "lines", "total", "status", "created"],
            rows: order_rows,
        },
        "invoices" => Kind {
            fields: &[
                ("id", Left),
                ("order", Left),
                ("customer", Left),
                ("date", Left),
                ("due", Left),
                ("total", Right),
                ("balance", Right),
                ("status", Left),
                ("tags", Left),
            ],
            default: &["id", "order", "customer", "date", "due", "total", "balance", "status"],
            rows: invoice_rows,
        },
        "stock" => Kind {
            fields: &[("wh", Left), ("sku", Left), ("onhand", Right), ("reserved", Right), ("available", Right)],
            default: &["wh", "sku", "onhand", "reserved", "available"],
            rows: stock_rows,
        },
        _ => return None,
    })
}

fn text(s: impl Into<String>) -> Value {
    Value::Text(s.into())
}

fn product_rows(d: &Depot) -> Vec<Vec<Value>> {
    d.products
        .values()
        .map(|p| {
            vec![
                text(&p.sku),
                text(&p.name),
                Value::Money(p.price_on(d.today)),
                Value::Money(d.product_cost(&p.sku)),
                text(p.category.as_deref().unwrap_or("")),
                text(p.unit.as_str()),
                text(p.tax_class.as_deref().unwrap_or("")),
                text(d.tags_of("product", &p.sku)),
            ]
        })
        .collect()
}

fn customer_rows(d: &Depot) -> Vec<Vec<Value>> {
    d.customers
        .values()
        .map(|c| {
            vec![
                text(c.code()),
                text(&c.name),
                text(c.city.as_deref().unwrap_or("")),
                text(c.tier.as_str()),
                Value::Money(d.owed(c.id)),
                Value::Money(d.credit(c.id)),
                Value::Money(c.limit),
                Value::Bool(c.on_hold),
                text(d.tags_of("customer", &c.code())),
            ]
        })
        .collect()
}

fn order_rows(d: &Depot) -> Vec<Vec<Value>> {
    d.orders
        .values()
        .map(|o| {
            vec![
                text(o.code()),
                text(customer_code(o.customer)),
                text(o.status.as_str()),
                Value::Date(o.created),
                Value::Int(o.lines.len() as i64),
                Value::Money(d.order_totals(o).total),
                text(d.tags_of("order", &o.code())),
            ]
        })
        .collect()
}

fn invoice_rows(d: &Depot) -> Vec<Vec<Value>> {
    d.invoices
        .values()
        .map(|i| {
            vec![
                text(i.code()),
                text(d.order_ref(i.order)),
                text(customer_code(i.customer)),
                Value::Date(i.date),
                Value::Date(i.due),
                Value::Money(i.totals.total),
                Value::Money(i.balance()),
                text(i.status(d.today).as_str()),
                text(d.tags_of("invoice", &i.code())),
            ]
        })
        .collect()
}

fn stock_rows(d: &Depot) -> Vec<Vec<Value>> {
    d.stock
        .iter()
        .filter(|(_, q)| **q != 0)
        .map(|((wh, sku), q)| {
            let r = d.reserved(wh, sku);
            vec![text(wh), text(sku), Value::Int(*q), Value::Int(r), Value::Int(q - r)]
        })
        .collect()
}

/// A record's fields, for evaluating an expression.
pub struct RecordEnv<'a> {
    fields: &'a [(&'static str, Align)],
    row: &'a [Value],
    depot: &'a Depot,
}

impl Env for RecordEnv<'_> {
    fn var(&self, name: &str) -> Result<Value> {
        match self.fields.iter().position(|(f, _)| *f == name) {
            Some(i) => Ok(self.row[i].clone()),
            None => fail!("unknown field {name}"),
        }
    }

    fn call(&self, name: &str, args: &[Value]) -> Result<Value> {
        call_function(self.depot, name, args)
    }
}

impl Kind {
    /// The position of a field, or an error naming it.
    pub fn index(&self, name: &str) -> Result<usize> {
        match self.fields.iter().position(|(f, _)| *f == name) {
            Some(i) => Ok(i),
            None => fail!("unknown field {name}"),
        }
    }

    /// Parses a filter expression, checking the fields it names exist.
    pub fn filter(&self, text: &str) -> Result<Expr> {
        let e = expr::parse(text)?;
        for v in e.var_names() {
            self.index(v)?;
        }
        Ok(e)
    }

    /// The rows, keeping those the filter accepts.
    pub fn select(&self, d: &Depot, filter: Option<&Expr>) -> Result<Vec<Vec<Value>>> {
        let mut rows = Vec::new();
        for row in (self.rows)(d) {
            if let Some(e) = filter {
                let env = RecordEnv { fields: self.fields, row: &row, depot: d };
                if !expr::eval(e, &env)?.as_bool()? {
                    continue;
                }
            }
            rows.push(row);
        }
        Ok(rows)
    }
}
