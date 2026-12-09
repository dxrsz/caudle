use super::Depot;
use crate::error::Result;
use crate::fail;

#[derive(Debug, Clone)]
pub struct Category {
    pub code: String,
    pub name: String,
    pub parent: Option<String>,
}

/// Category codes are lower-case letters.
pub fn valid_category_code(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_lowercase())
}

impl Depot {
    pub fn category(&self, code: &str) -> Result<&Category> {
        match self.categories.get(code) {
            Some(c) => Ok(c),
            None => fail!("no category {code}"),
        }
    }

    pub fn add_category(&mut self, c: Category) -> Result<()> {
        if !valid_category_code(&c.code) {
            fail!("invalid category code {}", c.code);
        }
        if self.categories.contains_key(&c.code) {
            fail!("category {} already exists", c.code);
        }
        if let Some(p) = &c.parent {
            self.category(p)?;
        }
        self.made(c.code.clone());
        self.categories.insert(c.code.clone(), c);
        Ok(())
    }

    pub fn remove_category(&mut self, code: &str) -> Result<Category> {
        self.category(code)?;
        if self.categories.values().any(|c| c.parent.as_deref() == Some(code)) {
            fail!("category {code} has sub-categories");
        }
        if self.products.values().any(|p| p.category.as_deref() == Some(code)) {
            fail!("category {code} has products");
        }
        Ok(self.categories.remove(code).expect("checked"))
    }

    /// The direct children of a category (or the top level), in code order.
    pub fn child_categories(&self, parent: Option<&str>) -> Vec<&Category> {
        self.categories.values().filter(|c| c.parent.as_deref() == parent).collect()
    }

    /// Whether `code` is `ancestor` or lies somewhere inside it.
    pub fn category_within(&self, code: &str, ancestor: &str) -> bool {
        let mut cur = Some(code);
        while let Some(c) = cur {
            if c == ancestor {
                return true;
            }
            cur = self.categories.get(c).and_then(|c| c.parent.as_deref());
        }
        false
    }
}
