//! Scripting: variables, `$NAME` substitution and expressions.

pub mod block;
pub mod expr;
pub mod functions;
pub mod macros;
pub mod value;

use std::collections::HashMap;

use crate::domain::Depot;
use crate::error::Result;
use crate::fail;
pub use value::Value;

#[derive(Debug, Default, Clone)]
pub struct Vars {
    vars: HashMap<String, Value>,
}

impl Vars {
    pub fn get(&self, name: &str) -> Result<&Value> {
        match self.vars.get(name) {
            Some(v) => Ok(v),
            None => fail!("unknown variable {name}"),
        }
    }

    pub fn set(&mut self, name: &str, v: Value) {
        self.vars.insert(name.to_string(), v);
    }

    pub fn remove(&mut self, name: &str) {
        self.vars.remove(name);
    }

    /// Replaces each `$NAME` and `${NAME}` in a line with the variable's value.
    pub fn substitute(&self, line: &str) -> Result<String> {
        if !line.contains('$') {
            return Ok(line.to_string());
        }
        let chars: Vec<char> = line.chars().collect();
        let mut out = String::with_capacity(line.len());
        let mut i = 0;
        while i < chars.len() {
            if chars[i] != '$' {
                out.push(chars[i]);
                i += 1;
                continue;
            }
            let (name, next) = if chars.get(i + 1) == Some(&'{') {
                match chars[i + 2..].iter().position(|&c| c == '}') {
                    Some(len) => (chars[i + 2..i + 2 + len].iter().collect::<String>(), i + 3 + len),
                    None => fail!("unterminated ${{"),
                }
            } else {
                let len = chars[i + 1..].iter().take_while(|c| c.is_alphanumeric() || **c == '_').count();
                (chars[i + 1..i + 1 + len].iter().collect::<String>(), i + 1 + len)
            };
            if name.is_empty() {
                out.push('$');
                i += 1;
                continue;
            }
            out.push_str(&self.get(&name)?.to_string());
            i = next;
        }
        Ok(out)
    }
}

/// A valid variable name: a letter or `_`, then letters, digits or `_`.
pub fn valid_name(s: &str) -> bool {
    let mut c = s.chars();
    c.next().is_some_and(|f| f.is_alphabetic() || f == '_') && c.all(|ch| ch.is_alphanumeric() || ch == '_')
}

/// Evaluates an expression against the variables and the business state.
pub fn evaluate(text: &str, vars: &Vars, depot: &Depot) -> Result<Value> {
    let e = expr::parse(text)?;
    expr::eval(&e, &functions::ScriptEnv { vars, depot })
}
