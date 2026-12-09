use super::{Args, Command, Output};
use crate::domain::Depot;
use crate::domain::packing::Carton;
use crate::error::Result;
use crate::fail;
use crate::table::{Align::*, Table};

pub fn register(cmds: &mut Vec<Command>) {
    cmds.push(Command::change("carton add", "carton add CODE LENGTH WIDTH HEIGHT MAXGRAMS", add));
    cmds.push(Command::query("carton list", "carton list", list));
    cmds.push(Command::query("order pack", "order pack ORDER", pack));
}

/// A whole number of millimetres or grams, zero or more.
pub fn measure(s: &str) -> Result<i64> {
    match s.parse::<i64>() {
        Ok(n) if n >= 0 && s.bytes().all(|b| b.is_ascii_digit()) => Ok(n),
        _ => fail!("invalid size {s}"),
    }
}

fn add(d: &mut Depot, a: &Args) -> Result<Output> {
    let size = [measure(&a[1])?, measure(&a[2])?, measure(&a[3])?];
    let max_grams = measure(&a[4])?;
    d.add_carton(Carton { code: a[0].clone(), size, max_grams })?;
    Ok(vec![format!("added {}", a[0])])
}

fn list(d: &mut Depot, _: &Args) -> Result<Output> {
    let mut t =
        Table::new(&[("code", Left), ("length", Right), ("width", Right), ("height", Right), ("maxgrams", Right)]);
    for c in d.cartons.values() {
        let [l, w, h] = c.size;
        t.row(vec![c.code.clone(), l.to_string(), w.to_string(), h.to_string(), c.max_grams.to_string()]);
    }
    Ok(t.render())
}

fn pack(d: &mut Depot, a: &Args) -> Result<Output> {
    let o = d.order(&a[0])?;
    if !o.holds_reservation() {
        fail!("order {} is {}", a[0], o.status);
    }
    let packed = d.pack_order(o)?;
    let mut out = Vec::new();
    for (i, p) in packed.iter().enumerate() {
        let contents: Vec<String> = p.contents.iter().map(|(s, n)| format!("{s} {}", d.fmt_qty(s, *n))).collect();
        out.push(format!(
            "carton {} {}: {}; {} g; {}% full",
            i + 1,
            p.carton.code,
            contents.join(", "),
            p.grams,
            p.percent_full()
        ));
    }
    let grams: i64 = packed.iter().map(|p| p.grams).sum();
    let n = packed.len();
    out.push(format!("{n} carton{}, {grams} g", if n == 1 { "" } else { "s" }));
    Ok(out)
}
