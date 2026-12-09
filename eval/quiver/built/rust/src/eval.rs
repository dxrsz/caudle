//! Expression evaluation.

use std::collections::BTreeMap;

use crate::ast::{BinOp, Expr, MapProjItem, Quantifier, UnOp};
use crate::err;
use crate::error::Result;
use crate::functions;
use crate::graph::Graph;
use crate::matcher::Matcher;
use crate::session::Session;
use crate::temporal::Date;
use crate::value::{Value, compare, equals};

/// Variables bound in the current row.
pub type Row = BTreeMap<String, Value>;

/// Everything an expression can see while it is evaluated.
pub struct Ctx<'a> {
    pub graph: &'a Graph,
    pub session: &'a Session,
}

impl<'a> Ctx<'a> {
    /// Evaluates an expression. An error is placed at the innermost
    /// expression that has a place of its own (a function name, an operator,
    /// a variable).
    pub fn eval(&self, e: &Expr, row: &Row) -> Result<Value> {
        match self.eval_inner(e, row) {
            Ok(v) => Ok(v),
            Err(err) => Err(match e.pos() {
                Some(p) => err.at(p),
                None => err,
            }),
        }
    }

    fn eval_inner(&self, e: &Expr, row: &Row) -> Result<Value> {
        match e {
            Expr::Lit(v) => Ok(v.clone()),
            Expr::Var(name, _) => match row.get(name) {
                Some(v) => Ok(v.clone()),
                None => err!("variable {} is not defined", name),
            },
            Expr::Param(name, _) => match self.session.params.get(name) {
                Some(v) => Ok(v.clone()),
                None => err!("parameter ${} is not set", name),
            },
            Expr::List(items) => Ok(Value::List(items.iter().map(|i| self.eval(i, row)).collect::<Result<_>>()?)),
            Expr::Map(entries) => {
                let mut m = BTreeMap::new();
                for (k, v) in entries {
                    m.insert(k.clone(), self.eval(v, row)?);
                }
                Ok(Value::Map(m))
            }
            Expr::Prop(base, key) => {
                let b = self.eval(base, row)?;
                self.property(&b, key)
            }
            Expr::Unary(op, inner, _) => {
                let v = self.eval(inner, row)?;
                unary(*op, v)
            }
            Expr::Binary(op, l, r, _) => self.binary(*op, l, r, row),
            Expr::Call { name, args, .. } => {
                if e.is_aggregate() {
                    return err!("{} is only allowed in RETURN or WITH", name);
                }
                let vals = args.iter().map(|a| self.eval(a, row)).collect::<Result<Vec<_>>>()?;
                functions::call(self, name, vals)
            }
            Expr::CountStar(..) => err!("count(*) is only allowed in RETURN or WITH"),
            Expr::Index(base, idx) => {
                let b = self.eval(base, row)?;
                let i = self.eval(idx, row)?;
                self.index(b, i)
            }
            Expr::Slice(base, from, to) => {
                let b = self.eval(base, row)?;
                let from = from.as_ref().map(|e| self.eval(e, row)).transpose()?;
                let to = to.as_ref().map(|e| self.eval(e, row)).transpose()?;
                slice(b, from, to)
            }
            Expr::Case { subject, branches, otherwise } => {
                let subject = subject.as_ref().map(|s| self.eval(s, row)).transpose()?;
                for (w, t) in branches {
                    let v = self.eval(w, row)?;
                    let hit = match &subject {
                        Some(s) => equals(s, &v) == Some(true),
                        None => truth(v, "WHEN")? == Some(true),
                    };
                    if hit {
                        return self.eval(t, row);
                    }
                }
                match otherwise {
                    Some(e) => self.eval(e, row),
                    None => Ok(Value::Null),
                }
            }
            Expr::PatternPred(p) => {
                let found = Matcher::new(self).match_all(std::slice::from_ref(&**p), row)?;
                Ok(Value::Bool(!found.is_empty()))
            }
            Expr::PatternComp { pattern, cond, map } => {
                let found = Matcher::new(self).match_all(std::slice::from_ref(&**pattern), row)?;
                let mut out = Vec::with_capacity(found.len());
                for r in found {
                    if let Some(c) = cond
                        && truth(self.eval(c, &r)?, "WHERE")? != Some(true)
                    {
                        continue;
                    }
                    out.push(self.eval(map, &r)?);
                }
                Ok(Value::List(out))
            }
            Expr::Quantifier { kind, var, list, cond, .. } => {
                let items = match self.eval(list, row)? {
                    Value::Null => return Ok(Value::Null),
                    Value::List(items) => items,
                    other => return err!("{} expected a List, not {}", kind.name(), other.type_name()),
                };
                let mut inner = row.clone();
                let (mut trues, mut falses, mut nulls) = (0usize, 0usize, 0usize);
                for item in items {
                    inner.insert(var.clone(), item);
                    match truth(self.eval(cond, &inner)?, "WHERE")? {
                        Some(true) => trues += 1,
                        Some(false) => falses += 1,
                        None => nulls += 1,
                    }
                }
                // Each: (decided false/true by a definite answer, else null if unknown).
                let decided = match kind {
                    Quantifier::Any => (trues > 0).then_some(true),
                    Quantifier::All => (falses > 0).then_some(false),
                    Quantifier::None => (trues > 0).then_some(false),
                    Quantifier::Single => (trues > 1).then_some(false),
                };
                Ok(match decided {
                    Some(b) => Value::Bool(b),
                    None if nulls > 0 => Value::Null,
                    None => Value::Bool(match kind {
                        Quantifier::Any => false,
                        Quantifier::All | Quantifier::None => true,
                        Quantifier::Single => trues == 1,
                    }),
                })
            }
            Expr::Reduce { acc, init, var, list, expr, .. } => {
                let mut value = self.eval(init, row)?;
                let items = match self.eval(list, row)? {
                    Value::Null => return Ok(Value::Null),
                    Value::List(items) => items,
                    other => return err!("reduce expected a List, not {}", other.type_name()),
                };
                let mut inner = row.clone();
                for item in items {
                    inner.insert(acc.clone(), value);
                    inner.insert(var.clone(), item);
                    value = self.eval(expr, &inner)?;
                }
                Ok(value)
            }
            Expr::MapProjection { base, items } => {
                let b = self.eval(base, row)?;
                let b = match b {
                    Value::Remote(r) => {
                        let props = match &*r.value {
                            Value::Node(id) => r.graph.node(*id).map(|n| n.props.clone()).unwrap_or_default(),
                            Value::Rel(id) => r.graph.rel(*id).map(|x| x.props.clone()).unwrap_or_default(),
                            other => return err!("cannot project a map from a {}", other.type_name()),
                        };
                        Value::Map(props)
                    }
                    other => other,
                };
                let props = match &b {
                    Value::Null => return Ok(Value::Null),
                    Value::Map(m) => m.clone(),
                    Value::Node(id) => self.graph.node(*id).map(|n| n.props.clone()).unwrap_or_default(),
                    Value::Rel(id) => self.graph.rel(*id).map(|r| r.props.clone()).unwrap_or_default(),
                    other => return err!("cannot project a map from a {}", other.type_name()),
                };
                let mut m = BTreeMap::new();
                for item in items {
                    match item {
                        MapProjItem::AllProps => m.extend(props.iter().map(|(k, v)| (k.clone(), v.clone()))),
                        MapProjItem::Prop(k) => {
                            m.insert(k.clone(), props.get(k).cloned().unwrap_or(Value::Null));
                        }
                        MapProjItem::Entry(k, e) => {
                            m.insert(k.clone(), self.eval(e, row)?);
                        }
                    }
                }
                Ok(Value::Map(m))
            }
            Expr::ListComp { var, list, cond, map } => {
                let items = match self.eval(list, row)? {
                    Value::Null => return Ok(Value::Null),
                    Value::List(items) => items,
                    other => return err!("IN expected a List, not {}", other.type_name()),
                };
                let mut inner = row.clone();
                let mut out = Vec::new();
                for item in items {
                    inner.insert(var.clone(), item.clone());
                    if let Some(c) = cond
                        && truth(self.eval(c, &inner)?, "WHERE")? != Some(true)
                    {
                        continue;
                    }
                    out.push(match map {
                        Some(m) => self.eval(m, &inner)?,
                        None => item,
                    });
                }
                Ok(Value::List(out))
            }
            Expr::IsNull(inner, negated) => {
                let v = self.eval(inner, row)?;
                Ok(Value::Bool(v.is_null() != *negated))
            }
        }
    }

    pub fn property(&self, base: &Value, key: &str) -> Result<Value> {
        match base {
            Value::Null => Ok(Value::Null),
            Value::Node(id) => Ok(self.graph.node(*id).and_then(|n| n.props.get(key).cloned()).unwrap_or(Value::Null)),
            Value::Rel(id) => Ok(self.graph.rel(*id).and_then(|r| r.props.get(key).cloned()).unwrap_or(Value::Null)),
            Value::Map(m) => Ok(m.get(key).cloned().unwrap_or(Value::Null)),
            Value::Date(d) => date_field(*d, key),
            Value::Remote(r) => Ctx { graph: &r.graph, session: self.session }.property(&r.value, key),
            Value::Duration(d) => Ok(match key {
                "years" => Value::Int(d.months / 12),
                "months" => Value::Int(d.months),
                "days" => Value::Int(d.days),
                "weeks" => Value::Int(d.days / 7),
                _ => return err!("a Duration has no field {}", key),
            }),
            other => err!("cannot read property {} of a {}", key, other.type_name()),
        }
    }

    fn index(&self, base: Value, idx: Value) -> Result<Value> {
        match (base, idx) {
            (Value::Null, _) | (_, Value::Null) => Ok(Value::Null),
            (Value::List(items), Value::Int(i)) => {
                let n = items.len() as i64;
                let i = if i < 0 { i + n } else { i };
                Ok(if (0..n).contains(&i) { items[i as usize].clone() } else { Value::Null })
            }
            (Value::List(_), other) => err!("list index must be an Integer, not {}", other.type_name()),
            (b @ (Value::Map(_) | Value::Node(_) | Value::Rel(_) | Value::Remote(_)), Value::Str(k)) => {
                self.property(&b, &k)
            }
            (Value::Map(_) | Value::Node(_) | Value::Rel(_), other) => {
                err!("map key must be a String, not {}", other.type_name())
            }
            (other, _) => err!("cannot index a {}", other.type_name()),
        }
    }

    fn binary(&self, op: BinOp, l: &Expr, r: &Expr, row: &Row) -> Result<Value> {
        match op {
            BinOp::And | BinOp::Or | BinOp::Xor => {
                let a = truth(self.eval(l, row)?, op_symbol(op))?;
                let b = truth(self.eval(r, row)?, op_symbol(op))?;
                Ok(logic(op, a, b))
            }
            _ => {
                let a = self.eval(l, row)?;
                let b = self.eval(r, row)?;
                binary_values(op, a, b)
            }
        }
    }
}

/// `list[from..to]`: negative bounds count from the end; out-of-range
/// bounds are clamped.
fn slice(base: Value, from: Option<Value>, to: Option<Value>) -> Result<Value> {
    let items = match base {
        Value::Null => return Ok(Value::Null),
        Value::List(items) => items,
        other => return err!("cannot slice a {}", other.type_name()),
    };
    let n = items.len() as i64;
    let bound = |v: Option<Value>, default: i64| -> Result<Option<i64>> {
        match v {
            None => Ok(Some(default)),
            Some(Value::Null) => Ok(None),
            Some(Value::Int(i)) => Ok(Some((if i < 0 { i + n } else { i }).clamp(0, n))),
            Some(other) => err!("list index must be an Integer, not {}", other.type_name()),
        }
    };
    let (Some(a), Some(b)) = (bound(from, 0)?, bound(to, n)?) else { return Ok(Value::Null) };
    if a >= b {
        return Ok(Value::List(Vec::new()));
    }
    Ok(Value::List(items[a as usize..b as usize].to_vec()))
}

fn date_field(d: Date, key: &str) -> Result<Value> {
    let v = match key {
        "year" => d.year(),
        "month" => d.month() as i64,
        "day" => d.day() as i64,
        "weekday" | "dayOfWeek" => d.weekday() as i64,
        "week" => d.iso_week().1 as i64,
        "weekYear" => d.iso_week().0,
        "dayOfYear" | "ordinalDay" => d.day_of_year() as i64,
        "quarter" => d.quarter() as i64,
        _ => return err!("a Date has no field {}", key),
    };
    Ok(Value::Int(v))
}

/// Interprets a value as a three-valued truth; `what` names the place
/// that wanted a boolean, for the error message.
pub fn truth(v: Value, what: &str) -> Result<Option<bool>> {
    match v {
        Value::Bool(b) => Ok(Some(b)),
        Value::Null => Ok(None),
        other => err!("{} expected a Boolean, not {}", what, other.type_name()),
    }
}

fn opt_bool(b: Option<bool>) -> Value {
    b.map(Value::Bool).unwrap_or(Value::Null)
}

fn logic(op: BinOp, a: Option<bool>, b: Option<bool>) -> Value {
    let r = match op {
        BinOp::And => match (a, b) {
            (Some(false), _) | (_, Some(false)) => Some(false),
            (Some(true), Some(true)) => Some(true),
            _ => None,
        },
        BinOp::Or => match (a, b) {
            (Some(true), _) | (_, Some(true)) => Some(true),
            (Some(false), Some(false)) => Some(false),
            _ => None,
        },
        BinOp::Xor => match (a, b) {
            (Some(x), Some(y)) => Some(x != y),
            _ => None,
        },
        _ => unreachable!(),
    };
    opt_bool(r)
}

pub fn unary(op: UnOp, v: Value) -> Result<Value> {
    match (op, v) {
        (_, Value::Null) => Ok(Value::Null),
        (UnOp::Not, v) => Ok(opt_bool(truth(v, "NOT")?.map(|b| !b))),
        (UnOp::Neg, Value::Int(i)) => i.checked_neg().map(Value::Int).ok_or_else(overflow),
        (UnOp::Neg, Value::Float(f)) => Ok(Value::Float(-f)),
        (UnOp::Plus, v @ (Value::Int(_) | Value::Float(_))) => Ok(v),
        (_, v) => err!("cannot negate a {}", v.type_name()),
    }
}

fn overflow() -> crate::error::Error {
    crate::error::Error::new("integer overflow")
}

pub fn binary_values(op: BinOp, a: Value, b: Value) -> Result<Value> {
    use Value::*;
    match op {
        BinOp::Eq => return Ok(opt_bool(equals(&a, &b))),
        BinOp::Ne => return Ok(opt_bool(equals(&a, &b).map(|x| !x))),
        BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
            let Some(o) = compare(&a, &b) else { return Ok(Null) };
            let r = match op {
                BinOp::Lt => o.is_lt(),
                BinOp::Le => o.is_le(),
                BinOp::Gt => o.is_gt(),
                _ => o.is_ge(),
            };
            return Ok(Bool(r));
        }
        BinOp::And | BinOp::Or | BinOp::Xor => {
            return Ok(logic(op, truth(a, op_symbol(op))?, truth(b, op_symbol(op))?));
        }
        BinOp::StartsWith | BinOp::EndsWith | BinOp::Contains => {
            return Ok(match (&a, &b) {
                (Str(x), Str(y)) => Bool(match op {
                    BinOp::StartsWith => x.starts_with(y.as_str()),
                    BinOp::EndsWith => x.ends_with(y.as_str()),
                    _ => x.contains(y.as_str()),
                }),
                _ => Null,
            });
        }
        BinOp::In => return in_list(&a, &b),
        _ => {}
    }
    if a.is_null() || b.is_null() {
        return Ok(Null);
    }
    match (op, a, b) {
        (BinOp::Add, Str(x), Str(y)) => Ok(Str(x + &y)),
        (BinOp::Add, List(mut x), List(y)) => {
            x.extend(y);
            Ok(List(x))
        }
        (BinOp::Add, List(mut x), y) => {
            x.push(y);
            Ok(List(x))
        }
        (BinOp::Add, x, List(y)) => {
            let mut v = vec![x];
            v.extend(y);
            Ok(List(v))
        }
        (BinOp::Add, Date(d), Duration(u)) | (BinOp::Add, Duration(u), Date(d)) => date_plus(d, u),
        (BinOp::Sub, Date(d), Duration(u)) => date_plus(d, u.negate()),
        (BinOp::Add, Duration(a), Duration(b)) => {
            Ok(Duration(crate::temporal::Duration { months: a.months + b.months, days: a.days + b.days }))
        }
        (BinOp::Sub, Duration(a), Duration(b)) => {
            Ok(Duration(crate::temporal::Duration { months: a.months - b.months, days: a.days - b.days }))
        }
        (op, Int(x), Int(y)) => int_arith(op, x, y),
        (op, x @ (Int(_) | Float(_)), y @ (Int(_) | Float(_))) => {
            Ok(Float(float_arith(op, x.as_f64().unwrap(), y.as_f64().unwrap())))
        }
        (op, x, y) => err!("cannot apply {} to {} and {}", op_symbol(op), x.type_name(), y.type_name()),
    }
}

/// `x IN list`, with Cypher's null rules.
pub fn in_list(x: &Value, list: &Value) -> Result<Value> {
    let items = match list {
        Value::Null => return Ok(Value::Null),
        Value::List(items) => items,
        other => return err!("IN expected a List, not {}", other.type_name()),
    };
    let mut unknown = false;
    for item in items {
        match equals(x, item) {
            Some(true) => return Ok(Value::Bool(true)),
            None => unknown = true,
            Some(false) => {}
        }
    }
    Ok(if unknown { Value::Null } else { Value::Bool(false) })
}

fn date_plus(d: Date, u: crate::temporal::Duration) -> Result<Value> {
    match d.plus(u) {
        Some(r) => Ok(Value::Date(r)),
        None => err!("date out of range"),
    }
}

fn int_arith(op: BinOp, x: i64, y: i64) -> Result<Value> {
    let r = match op {
        BinOp::Add => x.checked_add(y),
        BinOp::Sub => x.checked_sub(y),
        BinOp::Mul => x.checked_mul(y),
        BinOp::Div => {
            if y == 0 {
                return err!("division by zero");
            }
            x.checked_div(y)
        }
        BinOp::Mod => {
            if y == 0 {
                return err!("division by zero");
            }
            x.checked_rem(y)
        }
        BinOp::Pow => return Ok(Value::Float((x as f64).powf(y as f64))),
        _ => unreachable!(),
    };
    r.map(Value::Int).ok_or_else(overflow)
}

fn float_arith(op: BinOp, x: f64, y: f64) -> f64 {
    match op {
        BinOp::Add => x + y,
        BinOp::Sub => x - y,
        BinOp::Mul => x * y,
        BinOp::Div => x / y,
        BinOp::Mod => x % y,
        BinOp::Pow => x.powf(y),
        _ => unreachable!(),
    }
}

pub fn op_symbol(op: BinOp) -> &'static str {
    match op {
        BinOp::Add => "+",
        BinOp::Sub => "-",
        BinOp::Mul => "*",
        BinOp::Div => "/",
        BinOp::Mod => "%",
        BinOp::Pow => "^",
        BinOp::Eq => "=",
        BinOp::Ne => "<>",
        BinOp::Lt => "<",
        BinOp::Le => "<=",
        BinOp::Gt => ">",
        BinOp::Ge => ">=",
        BinOp::And => "AND",
        BinOp::Or => "OR",
        BinOp::Xor => "XOR",
        BinOp::StartsWith => "STARTS WITH",
        BinOp::EndsWith => "ENDS WITH",
        BinOp::Contains => "CONTAINS",
        BinOp::In => "IN",
    }
}
