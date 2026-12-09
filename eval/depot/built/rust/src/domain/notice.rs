//! Things that happen as a side effect of a command, reported after its own
//! output.

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    BackorderFilled { order: u32, sku: String, qty: i64 },
}
