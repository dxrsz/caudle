//! Sequential ids printed as a letter and a zero-padded number (`C001`, `O0001`).

#[derive(Clone, Copy)]
pub struct IdKind {
    pub prefix: &'static str,
    pub width: usize,
}

pub const CUSTOMER: IdKind = IdKind { prefix: "C", width: 3 };
pub const INVOICE: IdKind = IdKind { prefix: "INV-", width: 5 };
pub const PAYMENT: IdKind = IdKind { prefix: "PAY-", width: 4 };
pub const CREDIT_NOTE: IdKind = IdKind { prefix: "CN-", width: 5 };
pub const SUPPLIER: IdKind = IdKind { prefix: "S", width: 3 };
pub const PURCHASE_ORDER: IdKind = IdKind { prefix: "PO", width: 4 };
pub const JOURNAL: IdKind = IdKind { prefix: "J", width: 5 };
pub const STANDING: IdKind = IdKind { prefix: "SO-", width: 3 };
pub const REP: IdKind = IdKind { prefix: "R", width: 2 };
pub const QUOTE: IdKind = IdKind { prefix: "Q", width: 4 };
pub const TRANSFER: IdKind = IdKind { prefix: "T", width: 4 };
pub const BILL: IdKind = IdKind { prefix: "BILL-", width: 4 };
pub const ORDER: IdKind = IdKind { prefix: "O", width: 4 };

/// Digits in order and invoice numbers, whose prefixes are settings.
pub const ORDER_WIDTH: usize = 4;
pub const INVOICE_WIDTH: usize = 5;

/// A prefix and a zero-padded number.
pub fn with_prefix(prefix: &str, n: u32, width: usize) -> String {
    format!("{prefix}{n:0width$}")
}

/// The number at the end of a code (`SO0003` gives 3).
pub fn trailing_number(s: &str) -> Option<u32> {
    let start = s.rfind(|c: char| !c.is_ascii_digit()).map_or(0, |i| i + 1);
    s[start..].parse().ok()
}

impl IdKind {
    pub fn format(self, n: u32) -> String {
        format!("{}{:0w$}", self.prefix, n, w = self.width)
    }

    /// Parses a code of this kind back to its number. Only the exact printed
    /// form is accepted.
    pub fn parse(self, s: &str) -> Option<u32> {
        let digits = s.strip_prefix(self.prefix)?;
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let n: u32 = digits.parse().ok()?;
        (self.format(n) == s).then_some(n)
    }
}
