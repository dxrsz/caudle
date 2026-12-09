//! Quantities in cases: `3cs`, `2cs+5`, or plain units.

use super::Depot;
use crate::error::Result;
use crate::fail;

/// Shows a quantity of units for a product sold in cases of `pack`.
pub fn format_qty(n: i64, pack: i64) -> String {
    if pack <= 1 || n.abs() < pack {
        return n.to_string();
    }
    let sign = if n < 0 { "-" } else { "" };
    let (cases, units) = (n.abs() / pack, n.abs() % pack);
    if units == 0 { format!("{sign}{cases}cs") } else { format!("{sign}{cases}cs+{units}") }
}

/// Reads an unsigned quantity: `5`, `3cs` or `2cs+5`. Returns the units, or
/// None if it is not written that way. `cases` reports whether cases were used.
fn parse_units(s: &str, pack: i64) -> Option<(i64, bool)> {
    let digits = |t: &str| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit());
    match s.split_once("cs") {
        None => digits(s).then(|| s.parse().ok()).flatten().map(|n| (n, false)),
        Some((cases, rest)) => {
            if !digits(cases) {
                return None;
            }
            let c: i64 = cases.parse().ok()?;
            let extra: i64 = match rest {
                "" => 0,
                r => {
                    let u = r.strip_prefix('+')?;
                    if !digits(u) {
                        return None;
                    }
                    u.parse().ok()?
                }
            };
            Some((c.checked_mul(pack)?.checked_add(extra)?, true))
        }
    }
}

impl Depot {
    /// How many a case of the product holds (1 if not sold in cases).
    pub fn pack(&self, sku: &str) -> i64 {
        self.products.get(sku).map_or(1, |p| p.pack)
    }

    /// Shows a quantity of a product the way it is sold.
    pub fn fmt_qty(&self, sku: &str, n: i64) -> String {
        format_qty(n, self.pack(sku))
    }

    /// Reads a quantity of a product: greater than zero, in units or cases.
    pub fn parse_qty(&self, sku: &str, s: &str) -> Result<i64> {
        let pack = self.pack(sku);
        match parse_units(s, pack) {
            Some((_, true)) if pack == 1 => fail!("{sku} is not sold in cases"),
            Some((n, _)) if n > 0 => Ok(n),
            _ => fail!("invalid quantity {s}"),
        }
    }

    /// Reads a signed, non-zero change in a product's quantity: `+5`,
    /// `-1cs`, `2cs+3`.
    pub fn parse_change(&self, sku: &str, s: &str) -> Result<i64> {
        let (neg, body) = match s.as_bytes().first() {
            Some(b'-') => (true, &s[1..]),
            Some(b'+') => (false, &s[1..]),
            _ => (false, s),
        };
        let pack = self.pack(sku);
        match parse_units(body, pack) {
            Some((_, true)) if pack == 1 => fail!("{sku} is not sold in cases"),
            Some((n, _)) if n > 0 => Ok(if neg { -n } else { n }),
            _ => fail!("invalid quantity {s}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats() {
        assert_eq!(format_qty(1450, 100), "14cs+50");
        assert_eq!(format_qty(1200, 100), "12cs");
        assert_eq!(format_qty(50, 100), "50");
        assert_eq!(format_qty(5, 1), "5");
    }

    #[test]
    fn parses() {
        assert_eq!(parse_units("2cs+5", 10), Some((25, true)));
        assert_eq!(parse_units("3cs", 10), Some((30, true)));
        assert_eq!(parse_units("7", 10), Some((7, false)));
        assert_eq!(parse_units("cs", 10), None);
        assert_eq!(parse_units("2cs+", 10), None);
    }
}
