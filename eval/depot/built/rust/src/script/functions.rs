//! Functions available in expressions.

use super::Vars;
use super::expr::Env;
use super::value::Value;
use crate::domain::Depot;
use crate::error::Result;
use crate::fail;

pub struct ScriptEnv<'a> {
    pub vars: &'a Vars,
    pub depot: &'a Depot,
}

fn arity(name: &str, args: &[Value], n: usize) -> Result<()> {
    if args.len() != n {
        fail!("{name} takes {n} argument{}", if n == 1 { "" } else { "s" });
    }
    Ok(())
}

impl Env for ScriptEnv<'_> {
    fn var(&self, name: &str) -> Result<Value> {
        self.vars.get(name).cloned()
    }

    fn call(&self, name: &str, args: &[Value]) -> Result<Value> {
        call_function(self.depot, name, args)
    }
}

/// Calls a built-in function.
pub fn call_function(d: &Depot, name: &str, args: &[Value]) -> Result<Value> {
    Ok(match name {
        "min" | "max" => {
            arity(name, args, 2)?;
            let ord = args[0].compare(&args[1])?;
            let first = if name == "min" { ord.is_le() } else { ord.is_ge() };
            // Mixed whole numbers and money give money.
            let pick = if first { &args[0] } else { &args[1] };
            match (&args[0], &args[1]) {
                (Value::Int(_), Value::Money(_)) | (Value::Money(_), Value::Int(_)) => {
                    pick.add(&Value::Money(crate::money::Money::ZERO))?
                }
                _ => pick.clone(),
            }
        }
        "abs" => {
            arity(name, args, 1)?;
            match &args[0] {
                Value::Int(n) => Value::Int(n.abs()),
                Value::Money(m) => Value::Money(crate::money::Money(m.cents().abs())),
                v => fail!("cannot take abs of {}", v.type_name()),
            }
        }
        "len" => {
            arity(name, args, 1)?;
            Value::Int(args[0].as_text()?.chars().count() as i64)
        }
        "onhand" | "available" => {
            arity(name, args, 2)?;
            let (wh, sku) = (args[0].as_text()?, args[1].as_text()?);
            d.warehouse(wh)?;
            d.product(sku)?;
            Value::Int(if name == "onhand" { d.on_hand(wh, sku) } else { d.available(wh, sku) })
        }
        "price" => {
            arity(name, args, 1)?;
            Value::Money(d.product(args[0].as_text()?)?.price_on(d.today))
        }
        "owed" => {
            arity(name, args, 1)?;
            Value::Money(d.owed(d.customer(args[0].as_text()?)?.id))
        }
        "total" => {
            arity(name, args, 1)?;
            let o = d.order(args[0].as_text()?)?;
            Value::Money(d.order_totals(o).total)
        }
        "workdays" => {
            arity(name, args, 2)?;
            let from = crate::date::Date::parse(args[0].as_text()?)?;
            let to = crate::date::Date::parse(args[1].as_text()?)?;
            Value::Int(d.working_days_between(from, to))
        }
        "pad" => {
            arity(name, args, 2)?;
            match (&args[0], &args[1]) {
                (Value::Int(n), Value::Int(w)) if *w >= 0 => Value::Text(format!("{n:0w$}", w = *w as usize)),
                (a, b) => fail!("cannot pad {} to {}", a.type_name(), b.type_name()),
            }
        }
        "has" => {
            arity(name, args, 2)?;
            let (list, word) = (args[0].as_text()?, args[1].as_text()?);
            Value::Bool(list.split_whitespace().any(|w| w == word))
        }
        _ => fail!("unknown function {name}"),
    })
}
