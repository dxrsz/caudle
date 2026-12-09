//! `export csv` and `import csv`.

use std::collections::HashMap;

use super::records::kind;
use super::{Args, Command, Output, args};
use crate::csv;
use crate::domain::pricing::Tier;
use crate::domain::product::Unit;
use crate::domain::{Depot, Product};
use crate::error::Result;
use crate::fail;

pub fn register(cmds: &mut Vec<Command>) {
    cmds.push(Command::query("export csv", "export csv WHAT", export));
    cmds.push(Command::change("import csv", "import csv products|customers [strict]", import).reading_data("."));
}

fn export(d: &mut Depot, a: &Args) -> Result<Output> {
    let what = &a[0];
    let Some(k) = kind(what) else { fail!("cannot export {what}") };
    // Tags are for searching; they are not exported.
    let cols: Vec<usize> = (0..k.fields.len()).filter(|&i| k.fields[i].0 != "tags").collect();
    let mut out = vec![csv::format_line(&cols.iter().map(|&i| k.fields[i].0).collect::<Vec<_>>())];
    for row in (k.rows)(d) {
        out.push(csv::format_line(&cols.iter().map(|&i| row[i].to_string()).collect::<Vec<_>>()));
    }
    Ok(out)
}

/// One CSV row, by column name.
struct Row<'a> {
    cols: &'a HashMap<String, usize>,
    fields: Vec<String>,
}

impl Row<'_> {
    fn get(&self, name: &str) -> Option<&str> {
        self.cols.get(name).and_then(|&i| self.fields.get(i)).map(String::as_str)
    }

    /// A field's value, or None when the column is absent or the cell empty.
    fn opt(&self, name: &str) -> Option<&str> {
        self.get(name).filter(|s| !s.is_empty())
    }
}

/// How one kind of record is imported.
struct Importer {
    required: &'static [&'static str],
    optional: &'static [&'static str],
    add: fn(&mut Depot, &Row) -> Result<()>,
}

fn importer(what: &str) -> Option<Importer> {
    Some(match what {
        "products" => Importer {
            required: &["sku", "name", "price"],
            optional: &["cost", "category", "unit", "taxclass"],
            add: add_product,
        },
        "customers" => Importer {
            required: &["name"],
            // `id`, `owed` and `credit` come from export but are not set by import.
            optional: &["id", "city", "tier", "owed", "credit", "limit", "hold"],
            add: add_customer,
        },
        _ => return None,
    })
}

fn add_product(d: &mut Depot, r: &Row) -> Result<()> {
    let sku = args::sku(r.get("sku").unwrap_or(""))?;
    let name = args::name(r.get("name").unwrap_or(""))?;
    let price = args::price(r.get("price").unwrap_or(""))?;
    let mut p = Product::new(sku, name, price, d.today);
    if let Some(c) = r.opt("cost") {
        p.cost = args::price(c)?;
    }
    if let Some(c) = r.opt("category") {
        d.category(c)?;
        p.category = Some(c.to_string());
    }
    if let Some(u) = r.opt("unit") {
        p.unit = Unit::parse(u)?;
    }
    if let Some(t) = r.opt("taxclass") {
        d.tax_class(t)?;
        p.tax_class = Some(t.to_string());
    }
    d.add_product(p)
}

fn add_customer(d: &mut Depot, r: &Row) -> Result<()> {
    let name = args::name(r.get("name").unwrap_or(""))?;
    let tier = r.opt("tier").map(Tier::parse).transpose()?;
    let limit = r.opt("limit").map(args::non_negative_money).transpose()?;
    let hold = r.opt("hold").map(args::true_false).transpose()?;
    let id = d.add_customer(name, r.opt("city").map(str::to_string));
    let c = d.customers.get_mut(&id).expect("just added");
    if let Some(t) = tier {
        c.tier = t;
    }
    if let Some(l) = limit {
        c.limit = l;
    }
    if let Some(h) = hold {
        c.on_hold = h;
    }
    Ok(())
}

fn import(d: &mut Depot, a: &Args) -> Result<Output> {
    let what = a[0].as_str();
    let strict = match a.get(1).map(String::as_str) {
        None => false,
        Some("strict") => true,
        Some(_) => fail!("usage: import csv products|customers [strict]"),
    };
    let Some(imp) = importer(what) else { fail!("cannot import {what}") };
    let Some(header) = a.data.first() else { fail!("no header line") };
    let header = csv::parse_line(header)?;
    let mut cols = HashMap::new();
    for (i, h) in header.iter().enumerate() {
        let h = h.trim();
        if !imp.required.contains(&h) && !imp.optional.contains(&h) {
            fail!("unknown column {h}");
        }
        cols.insert(h.to_string(), i);
    }
    if let Some(missing) = imp.required.iter().find(|r| !cols.contains_key(**r)) {
        fail!("missing column {missing}");
    }

    // Work on a copy, kept only if the import goes ahead.
    let mut work = d.clone();
    let mut out = Vec::new();
    let (mut imported, mut skipped) = (0, 0);
    for (n, line) in a.data[1..].iter().enumerate() {
        let result = csv::parse_line(line).and_then(|fields| (imp.add)(&mut work, &Row { cols: &cols, fields }));
        match result {
            Ok(()) => imported += 1,
            Err(e) => {
                skipped += 1;
                out.push(format!("row {}: {e}", n + 1));
            }
        }
    }
    if strict && skipped > 0 {
        skipped += imported;
        imported = 0;
    } else {
        work.made = None;
        *d = work;
    }
    d.unchanged = imported == 0;
    out.push(format!("imported {imported}, skipped {skipped}"));
    Ok(out)
}
