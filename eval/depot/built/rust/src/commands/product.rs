use super::{Args, Command, Output, args};
use crate::domain::product::Unit;
use crate::domain::{Depot, Product};
use crate::error::Result;
use crate::fail;
use crate::table::{Align::*, Table};

const SET_USAGE: &str = "product set SKU name|category|unit|taxclass|pack|weight|reorder|leadtime|supplier VALUE | product set SKU size LENGTH WIDTH HEIGHT";

pub fn register(cmds: &mut Vec<Command>) {
    cmds.push(Command::change("product add", "product add SKU NAME PRICE", add));
    cmds.push(Command::query("product show", "product show SKU", show));
    cmds.push(Command::change("product price", "product price SKU PRICE [from DATE]", price));
    cmds.push(Command::change("product set", SET_USAGE, set));
    cmds.push(Command::change("product rename", "product rename OLD NEW", rename));
    cmds.push(Command::change("product remove", "product remove SKU", remove));
    cmds.push(Command::query("product list", "product list [CATEGORY]", list));
}

fn dash(s: &Option<String>) -> &str {
    s.as_deref().unwrap_or("-")
}

fn add(d: &mut Depot, a: &Args) -> Result<Output> {
    let sku = args::sku(&a[0])?;
    let name = args::name(&a[1])?;
    let price = args::price(&a[2])?;
    d.add_product(Product::new(sku.clone(), name, price, d.today))?;
    Ok(vec![format!("added {sku}")])
}

fn show(d: &mut Depot, a: &Args) -> Result<Output> {
    let p = d.product(&a[0])?;
    Ok(vec![
        format!("sku: {}", p.sku),
        format!("name: {}", p.name),
        format!("price: {}", p.price_on(d.today)),
        format!("cost: {}", d.product_cost(&p.sku)),
        format!("category: {}", dash(&p.category)),
        format!("unit: {}", p.unit),
        format!("taxclass: {}", p.tax_class.as_deref().unwrap_or("none")),
        format!("pack: {}", p.pack),
        format!("weight: {}", p.weight),
        format!("reorder: {}", p.reorder),
        format!("size: {} {} {}", p.size[0], p.size[1], p.size[2]),
        format!("leadtime: {}", p.lead_time),
        format!("supplier: {}", p.supplier.map_or_else(|| "-".to_string(), |s| crate::domain::ids::SUPPLIER.format(s))),
    ]
    .into_iter()
    .chain(d.annotation_lines("product", &p.sku))
    .collect())
}

fn price(d: &mut Depot, a: &Args) -> Result<Output> {
    d.product(&a[0])?;
    let new = args::price(&a[1])?;
    let from = args::from_date(d, &a[2..], "product price SKU PRICE [from DATE]")?;
    let old = d.set_base_price(&a[0], new, from.unwrap_or(d.today))?;
    match from {
        Some(f) => Ok(vec![format!("{} price {old} -> {new} from {f}", a[0])]),
        None => Ok(vec![format!("{} price {old} -> {new}", a[0])]),
    }
}

fn set(d: &mut Depot, a: &Args) -> Result<Output> {
    d.product(&a[0])?;
    if a[1] == "size" {
        return set_size(d, a);
    }
    if a.len() != 3 {
        fail!("usage: {SET_USAGE}");
    }
    let (field, value) = (a[1].as_str(), a[2].as_str());
    let (old, new) = match field {
        "name" => {
            let new = args::name(value)?;
            let p = d.product_mut(&a[0])?;
            (std::mem::replace(&mut p.name, new.clone()), new)
        }
        "category" => {
            let new = if value == "-" {
                None
            } else {
                d.category(value)?;
                Some(value.to_string())
            };
            let p = d.product_mut(&a[0])?;
            let old = std::mem::replace(&mut p.category, new.clone());
            (dash(&old).to_string(), dash(&new).to_string())
        }
        "unit" => {
            let new = Unit::parse(value)?;
            let p = d.product_mut(&a[0])?;
            (std::mem::replace(&mut p.unit, new).to_string(), new.to_string())
        }
        "taxclass" => {
            let new = if value == "none" {
                None
            } else {
                d.tax_class(value)?;
                Some(value.to_string())
            };
            let p = d.product_mut(&a[0])?;
            let old = std::mem::replace(&mut p.tax_class, new.clone());
            let show = |t: &Option<String>| t.clone().unwrap_or_else(|| "none".to_string());
            (show(&old), show(&new))
        }
        "pack" => {
            let new = match value.parse::<i64>() {
                Ok(n) if n >= 1 && value.bytes().all(|b| b.is_ascii_digit()) => n,
                _ => fail!("invalid pack {value}"),
            };
            let p = d.product_mut(&a[0])?;
            (std::mem::replace(&mut p.pack, new).to_string(), new.to_string())
        }
        "weight" => {
            let new = match value.parse::<i64>() {
                Ok(n) if value.bytes().all(|b| b.is_ascii_digit()) => n,
                _ => fail!("invalid weight {value}"),
            };
            let p = d.product_mut(&a[0])?;
            (std::mem::replace(&mut p.weight, new).to_string(), new.to_string())
        }
        "reorder" => {
            let new = match value.parse::<i64>() {
                Ok(n) if value.bytes().all(|b| b.is_ascii_digit()) => n,
                _ => fail!("invalid reorder point {value}"),
            };
            let p = d.product_mut(&a[0])?;
            (std::mem::replace(&mut p.reorder, new).to_string(), new.to_string())
        }
        "leadtime" => {
            let new = match value.parse::<i64>() {
                Ok(n) if value.bytes().all(|b| b.is_ascii_digit()) => n,
                _ => fail!("invalid number of days {value}"),
            };
            let p = d.product_mut(&a[0])?;
            (std::mem::replace(&mut p.lead_time, new).to_string(), new.to_string())
        }
        "supplier" => {
            let new = d.supplier(value)?.id;
            let p = d.product_mut(&a[0])?;
            let old = p.supplier.replace(new);
            (old.map_or_else(|| "-".to_string(), |s| crate::domain::ids::SUPPLIER.format(s)), value.to_string())
        }
        _ => fail!("unknown field {field}"),
    };
    Ok(vec![format!("{} {field} {old} -> {new}", a[0])])
}

fn remove(d: &mut Depot, a: &Args) -> Result<Output> {
    let p = d.remove_product(&a[0])?;
    Ok(vec![format!("removed {}", p.sku)])
}

fn list(d: &mut Depot, a: &Args) -> Result<Output> {
    let mut t = Table::new(&[("sku", Left), ("name", Left), ("price", Right), ("category", Left), ("unit", Left)]);
    for p in d.products_in(a.first().map(String::as_str))? {
        t.row(vec![
            p.sku.clone(),
            p.name.clone(),
            p.price_on(d.today).to_string(),
            dash(&p.category).to_string(),
            p.unit.to_string(),
        ]);
    }
    Ok(t.render())
}

/// `product set SKU size LENGTH WIDTH HEIGHT`
fn set_size(d: &mut Depot, a: &Args) -> Result<Output> {
    if a.len() != 5 {
        fail!("usage: {SET_USAGE}");
    }
    let new = [super::packing::measure(&a[2])?, super::packing::measure(&a[3])?, super::packing::measure(&a[4])?];
    let p = d.product_mut(&a[0])?;
    let old = std::mem::replace(&mut p.size, new);
    let show = |s: [i64; 3]| format!("{} {} {}", s[0], s[1], s[2]);
    Ok(vec![format!("{} size {} -> {}", a[0], show(old), show(new))])
}

fn rename(d: &mut Depot, a: &Args) -> Result<Output> {
    d.product(&a[0])?;
    let new = args::sku(&a[1])?;
    d.rename_product(&a[0], &new)?;
    Ok(vec![format!("renamed {} to {new}", a[0])])
}
