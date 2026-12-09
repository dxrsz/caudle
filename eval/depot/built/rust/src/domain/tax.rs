//! Tax classes.

use super::Depot;
use crate::error::Result;
use crate::fail;

#[derive(Debug, Clone)]
pub struct TaxClass {
    pub code: String,
    pub percent: i64,
}

/// Tax class codes are lower-case letters; `none` is reserved.
pub fn valid_tax_class_code(s: &str) -> bool {
    !s.is_empty() && s != "none" && s.bytes().all(|b| b.is_ascii_lowercase())
}

impl Depot {
    pub fn tax_class(&self, code: &str) -> Result<&TaxClass> {
        match self.tax_classes.get(code) {
            Some(t) => Ok(t),
            None => fail!("no tax class {code}"),
        }
    }

    pub fn add_tax_class(&mut self, t: TaxClass) -> Result<()> {
        if !valid_tax_class_code(&t.code) {
            fail!("invalid tax class {}", t.code);
        }
        if self.tax_classes.contains_key(&t.code) {
            fail!("tax class {} already exists", t.code);
        }
        self.made(t.code.clone());
        self.tax_classes.insert(t.code.clone(), t);
        Ok(())
    }
}
