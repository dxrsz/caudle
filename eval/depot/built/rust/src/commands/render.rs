//! Printing shared by orders and invoices.

use super::Output;
use crate::domain::Depot;
use crate::domain::currency::in_currency;
use crate::domain::invoice::DocLine;
use crate::domain::notice::Notice;
use crate::domain::packs::format_qty;
use crate::domain::payment::Allocation;
use crate::domain::totals::Totals;
use crate::money::Money;
use crate::table::{Align::*, Table};

pub fn lines_table(lines: &[DocLine], currency: &str) -> Output {
    let mut cols =
        vec![("sku", Left), ("name", Left), ("qty", Right), ("price", Right), ("disc", Right), ("amount", Right)];
    let fulfilment = lines.iter().any(|l| l.fulfilment.is_some());
    if fulfilment {
        cols.extend([("reserved", Right), ("backorder", Right), ("shipped", Right)]);
    }
    let mut t = Table::new(&cols);
    for l in lines {
        let disc = if l.disc_pct == 0 { "-".to_string() } else { format!("{}%", l.disc_pct) };
        let mut row = vec![
            l.sku.clone(),
            l.name.clone(),
            format_qty(l.qty, l.pack),
            in_currency(l.price, currency),
            disc,
            in_currency(l.amount, currency),
        ];
        if let Some(f) = l.fulfilment {
            row.extend([f.reserved, f.backorder, f.shipped].map(|q| format_qty(q, l.pack)));
        }
        t.row(row);
    }
    t.render()
}

/// The closing lines: subtotal, discount, net, tax by class and total.
pub fn closing(totals: &Totals) -> Output {
    let c = totals.currency.as_str();
    let m = |x: Money| in_currency(x, c);
    let mut out = Vec::new();
    if let Some(d) = &totals.delivery {
        out.push(format!("delivery ({}): {}", d.carrier, m(d.price)));
    }
    for p in totals.line_promos.iter().flatten() {
        out.push(format!("promo {}: {} {} off", p.name, p.sku, m(p.saving)));
    }
    if let Some(name) = &totals.order_promo {
        out.push(format!("promo {name}: order {} off", m(totals.discount)));
    }
    out.push(format!("subtotal: {}", m(totals.subtotal)));
    if let Some(label) = &totals.discount_label {
        out.push(format!("discount: {} ({label})", m(totals.discount)));
    }
    if totals.tax_inclusive {
        out.push(format!("total: {}", m(totals.total)));
        for t in &totals.taxes {
            out.push(format!("includes tax {} {}%: {}", t.class, t.percent, m(t.amount)));
        }
        out.push(format!("net: {}", m(totals.net)));
    } else {
        out.push(format!("net: {}", m(totals.net)));
        for t in &totals.taxes {
            out.push(format!("tax {} {}%: {}", t.class, t.percent, m(t.amount)));
        }
        out.push(format!("total: {}", m(totals.total)));
    }
    out
}

/// Where money went: `INV-00001 25.00, credit 5.00`.
pub fn allocations(d: &Depot, allocs: &[Allocation], currency: &str) -> String {
    let parts: Vec<String> = allocs
        .iter()
        .map(|al| match al {
            Allocation::Invoice(inv, m) => format!("{} {}", d.invoice_code(*inv), in_currency(*m, currency)),
            Allocation::Credit(m) => format!("credit {}", in_currency(*m, currency)),
        })
        .collect();
    parts.join(", ")
}

pub fn notice(d: &Depot, n: &Notice) -> String {
    match n {
        Notice::BackorderFilled { order, sku, qty } => {
            format!("backorder filled: {} {sku} {}", d.order_code(*order), d.fmt_qty(sku, *qty))
        }
    }
}

/// `part` as a percentage of `whole` to one decimal place, halves up:
/// `42.0%`. A zero whole gives `-`.
pub fn percent_1dp(part: Money, whole: Money) -> String {
    if whole == Money::ZERO {
        return "-".to_string();
    }
    let tenths = Money(part.cents() * 1000).scale(1, whole.cents()).cents();
    let sign = if tenths < 0 { "-" } else { "" };
    format!("{sign}{}.{}%", tenths.abs() / 10, tenths.abs() % 10)
}
