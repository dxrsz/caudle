//! Macros: user-defined commands made of script lines.

use std::collections::HashMap;

#[derive(Debug, Clone)]
pub struct Macro {
    pub name: String,
    pub params: Vec<String>,
    pub body: Vec<String>,
}

impl Macro {
    /// How the macro is called, e.g. `stockup SKU NAME PRICE QTY`.
    pub fn usage(&self) -> String {
        let mut u = self.name.clone();
        for p in &self.params {
            u.push(' ');
            u.push_str(&p.to_uppercase());
        }
        u
    }

    /// The body with each `$PARAMETER` (or `${PARAMETER}`) replaced by the
    /// argument passed. Other `$NAME`s are left for variables.
    pub fn expand(&self, args: &[String]) -> Vec<String> {
        let map: HashMap<&str, &str> =
            self.params.iter().map(String::as_str).zip(args.iter().map(String::as_str)).collect();
        self.body.iter().map(|l| substitute_params(l, &map)).collect()
    }
}

fn substitute_params(line: &str, map: &HashMap<&str, &str>) -> String {
    let chars: Vec<char> = line.chars().collect();
    let mut out = String::with_capacity(line.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '$' {
            let braced = chars.get(i + 1) == Some(&'{');
            let start = if braced { i + 2 } else { i + 1 };
            let mut j = start;
            while j < chars.len() && (chars[j].is_alphanumeric() || chars[j] == '_') {
                j += 1;
            }
            let name: String = chars[start..j].iter().collect();
            let closed = !braced || chars.get(j) == Some(&'}');
            if closed && let Some(v) = map.get(name.as_str()) {
                out.push_str(v);
                i = if braced { j + 1 } else { j };
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}
