//! Built-in (non-aggregate) functions.
//!
//! Each function is listed in `FUNCTIONS` with its canonical name and the
//! number of arguments it takes. Unless marked `null_ok`, a function given a
//! `null` argument returns `null` without being called.

use std::collections::BTreeMap;

use crate::err;
use crate::error::Result;
use crate::eval::Ctx;
use crate::temporal::{Date, Duration};
use crate::value::{Remote, Value, format_float};

/// Calls the function `name` (lower-cased) on already-evaluated arguments.
pub fn call(ctx: &Ctx, name: &str, args: Vec<Value>) -> Result<Value> {
    let Some(f) = lookup(name) else {
        return err!("unknown function {}", name);
    };
    if args.len() < f.min_args || args.len() > f.max_args {
        let plural = |n: usize| if n == 1 { "" } else { "s" };
        return if f.min_args == f.max_args {
            err!("{} takes {} argument{}", f.name, f.min_args, plural(f.min_args))
        } else {
            err!("{} takes {} to {} arguments", f.name, f.min_args, f.max_args)
        };
    }
    if !f.null_ok && args.iter().any(Value::is_null) {
        return Ok(Value::Null);
    }
    // A function given something from another graph runs against that graph.
    if let Some(r) = args.iter().find_map(|a| match a {
        Value::Remote(r) => Some(r.clone()),
        _ => None,
    }) {
        let local: Vec<Value> = args.into_iter().map(|a| Remote::unwrap_for(a, &r.graph)).collect();
        let there = Ctx { graph: &r.graph, session: ctx.session };
        let result = (f.run)(&Call { ctx: &there, name: f.name }, local)?;
        return Ok(Remote::wrap(result, &r.graph, &r.name));
    }
    (f.run)(&Call { ctx, name: f.name }, args)
}

/// The canonical names of every function.
pub fn names() -> impl Iterator<Item = &'static str> {
    FUNCTIONS.iter().map(|f| f.name)
}

pub fn exists(name: &str) -> bool {
    lookup(name).is_some()
}

/// What a function implementation can see besides its arguments.
pub struct Call<'c, 'a> {
    pub ctx: &'c Ctx<'a>,
    pub name: &'static str,
}

impl Call<'_, '_> {
    fn expected<T>(&self, what: &str, got: &Value) -> Result<T> {
        err!("{} expected {}, not {}", self.name, what, got.type_name())
    }

    fn string(&self, v: Value) -> Result<String> {
        match v {
            Value::Str(s) => Ok(s),
            other => self.expected("String", &other),
        }
    }

    fn int(&self, v: Value) -> Result<i64> {
        match v {
            Value::Int(i) => Ok(i),
            other => self.expected("Integer", &other),
        }
    }

    fn number(&self, v: Value) -> Result<f64> {
        match v {
            Value::Int(i) => Ok(i as f64),
            Value::Float(f) => Ok(f),
            other => self.expected("a number", &other),
        }
    }

    fn count(&self, v: Value) -> Result<usize> {
        let n = self.int(v)?;
        if n < 0 {
            return err!("{} expected a non-negative Integer, not {}", self.name, n);
        }
        Ok(n as usize)
    }
}

type Run = fn(&Call, Vec<Value>) -> Result<Value>;

struct Function {
    name: &'static str,
    min_args: usize,
    max_args: usize,
    null_ok: bool,
    run: Run,
}

const fn f(name: &'static str, min_args: usize, max_args: usize, run: Run) -> Function {
    Function { name, min_args, max_args, null_ok: false, run }
}

const fn f_null(name: &'static str, min_args: usize, max_args: usize, run: Run) -> Function {
    Function { name, min_args, max_args, null_ok: true, run }
}

fn lookup(name: &str) -> Option<&'static Function> {
    FUNCTIONS.iter().find(|f| f.name.eq_ignore_ascii_case(name))
}

const FUNCTIONS: &[Function] = &[
    // lists
    f("size", 1, 1, size),
    f("head", 1, 1, head),
    f("last", 1, 1, last),
    f("tail", 1, 1, tail),
    f("reverse", 1, 1, reverse),
    f("range", 2, 3, range),
    f("keys", 1, 1, keys),
    // text
    f("toUpper", 1, 1, |c, a| Ok(Value::Str(c.string(arg(a))?.to_uppercase()))),
    f("toLower", 1, 1, |c, a| Ok(Value::Str(c.string(arg(a))?.to_lowercase()))),
    f("trim", 1, 1, |c, a| Ok(Value::Str(c.string(arg(a))?.trim().to_string()))),
    f("lTrim", 1, 1, |c, a| Ok(Value::Str(c.string(arg(a))?.trim_start().to_string()))),
    f("rTrim", 1, 1, |c, a| Ok(Value::Str(c.string(arg(a))?.trim_end().to_string()))),
    f("substring", 2, 3, substring),
    f("left", 2, 2, left),
    f("right", 2, 2, right),
    f("replace", 3, 3, replace),
    f("split", 2, 2, split),
    f("toString", 1, 1, to_string),
    // numbers
    f("abs", 1, 1, abs),
    f("sign", 1, 1, sign),
    f("toInteger", 1, 1, to_integer),
    f("toFloat", 1, 1, to_float),
    f("round", 1, 1, |c, a| Ok(Value::Float((c.number(arg(a))? + 0.5).floor()))),
    f("floor", 1, 1, |c, a| Ok(Value::Float(c.number(arg(a))?.floor()))),
    f("ceil", 1, 1, |c, a| Ok(Value::Float(c.number(arg(a))?.ceil()))),
    // general
    f("rand", 1, 1, |c, a| match arg(a) {
        Value::Int(n) if n > 0 => Ok(Value::Int(c.ctx.session.rand(n as u64) as i64)),
        other => c.expected("a positive Integer", &other),
    }),
    f_null("coalesce", 1, usize::MAX, |_, a| Ok(a.into_iter().find(|v| !v.is_null()).unwrap_or(Value::Null))),
    // dates
    f_null("date", 0, 1, date),
    f("duration", 1, 1, duration),
    f("duration.between", 2, 2, |c, a| {
        let (x, y) = two_dates(c, a)?;
        let d = Duration::between(x, y);
        let mut m = BTreeMap::new();
        m.insert("years".to_string(), Value::Int(d.months / 12));
        m.insert("months".to_string(), Value::Int(d.months % 12));
        m.insert("days".to_string(), Value::Int(d.days));
        Ok(Value::Map(m))
    }),
    f("duration.inDays", 2, 2, |c, a| {
        let (x, y) = two_dates(c, a)?;
        Ok(Value::Int(y.days() - x.days()))
    }),
    // graph
    f("length", 1, 1, length),
    f("nodes", 1, 1, |c, a| match arg(a) {
        Value::Path(p) => Ok(Value::List(p.nodes.into_iter().map(Value::Node).collect())),
        other => c.expected("Path", &other),
    }),
    f("relationships", 1, 1, |c, a| match arg(a) {
        Value::Path(p) => Ok(Value::List(p.rels.into_iter().map(Value::Rel).collect())),
        other => c.expected("Path", &other),
    }),
    f("id", 1, 1, id),
    f("labels", 1, 1, labels),
    f("type", 1, 1, typ),
    f("properties", 1, 1, properties),
    f("startNode", 1, 1, |c, a| end_node(c, a, true)),
    f("endNode", 1, 1, |c, a| end_node(c, a, false)),
];

/// The first argument.
fn arg(args: Vec<Value>) -> Value {
    args.into_iter().next().unwrap_or(Value::Null)
}

fn chars(s: &str) -> Vec<char> {
    s.chars().collect()
}

// ---- lists ------------------------------------------------------------

fn size(c: &Call, a: Vec<Value>) -> Result<Value> {
    match arg(a) {
        Value::List(l) => Ok(Value::Int(l.len() as i64)),
        Value::Str(s) => Ok(Value::Int(s.chars().count() as i64)),
        other => c.expected("List or String", &other),
    }
}

fn head(c: &Call, a: Vec<Value>) -> Result<Value> {
    match arg(a) {
        Value::List(l) => Ok(l.into_iter().next().unwrap_or(Value::Null)),
        other => c.expected("List", &other),
    }
}

fn last(c: &Call, a: Vec<Value>) -> Result<Value> {
    match arg(a) {
        Value::List(l) => Ok(l.into_iter().last().unwrap_or(Value::Null)),
        other => c.expected("List", &other),
    }
}

fn tail(c: &Call, a: Vec<Value>) -> Result<Value> {
    match arg(a) {
        Value::List(l) => Ok(Value::List(l.into_iter().skip(1).collect())),
        other => c.expected("List", &other),
    }
}

fn reverse(c: &Call, a: Vec<Value>) -> Result<Value> {
    match arg(a) {
        Value::List(mut l) => {
            l.reverse();
            Ok(Value::List(l))
        }
        Value::Str(s) => Ok(Value::Str(s.chars().rev().collect())),
        other => c.expected("List or String", &other),
    }
}

fn range(c: &Call, a: Vec<Value>) -> Result<Value> {
    let ints = a.into_iter().map(|v| c.int(v)).collect::<Result<Vec<_>>>()?;
    let (start, end) = (ints[0], ints[1]);
    let step = ints.get(2).copied().unwrap_or(1);
    if step == 0 {
        return err!("range step cannot be zero");
    }
    let mut out = Vec::new();
    let mut i = start;
    while (step > 0 && i <= end) || (step < 0 && i >= end) {
        out.push(Value::Int(i));
        match i.checked_add(step) {
            Some(n) => i = n,
            None => break,
        }
    }
    Ok(Value::List(out))
}

fn keys(c: &Call, a: Vec<Value>) -> Result<Value> {
    let g = c.ctx.graph;
    let keys: Vec<String> = match arg(a) {
        Value::Map(m) => m.keys().cloned().collect(),
        Value::Node(id) => g.node(id).map(|n| n.props.keys().cloned().collect()).unwrap_or_default(),
        Value::Rel(id) => g.rel(id).map(|r| r.props.keys().cloned().collect()).unwrap_or_default(),
        other => return c.expected("Map, Node or Relationship", &other),
    };
    Ok(Value::List(keys.into_iter().map(Value::Str).collect()))
}

// ---- text -------------------------------------------------------------

fn substring(c: &Call, a: Vec<Value>) -> Result<Value> {
    let mut a = a.into_iter();
    let s = chars(&c.string(a.next().unwrap())?);
    let start = c.count(a.next().unwrap())?.min(s.len());
    let len = match a.next() {
        Some(v) => c.count(v)?,
        None => usize::MAX,
    };
    let end = start.saturating_add(len).min(s.len());
    Ok(Value::Str(s[start..end].iter().collect()))
}

fn left(c: &Call, a: Vec<Value>) -> Result<Value> {
    let mut a = a.into_iter();
    let s = chars(&c.string(a.next().unwrap())?);
    let n = c.count(a.next().unwrap())?.min(s.len());
    Ok(Value::Str(s[..n].iter().collect()))
}

fn right(c: &Call, a: Vec<Value>) -> Result<Value> {
    let mut a = a.into_iter();
    let s = chars(&c.string(a.next().unwrap())?);
    let n = c.count(a.next().unwrap())?.min(s.len());
    Ok(Value::Str(s[s.len() - n..].iter().collect()))
}

fn replace(c: &Call, a: Vec<Value>) -> Result<Value> {
    let mut a = a.into_iter();
    let s = c.string(a.next().unwrap())?;
    let from = c.string(a.next().unwrap())?;
    let to = c.string(a.next().unwrap())?;
    Ok(Value::Str(s.replace(&from, &to)))
}

fn split(c: &Call, a: Vec<Value>) -> Result<Value> {
    let mut a = a.into_iter();
    let s = c.string(a.next().unwrap())?;
    let sep = c.string(a.next().unwrap())?;
    let parts: Vec<Value> = if sep.is_empty() {
        s.chars().map(|ch| Value::Str(ch.to_string())).collect()
    } else {
        s.split(sep.as_str()).map(|p| Value::Str(p.to_string())).collect()
    };
    Ok(Value::List(parts))
}

fn to_string(c: &Call, a: Vec<Value>) -> Result<Value> {
    Ok(Value::Str(match arg(a) {
        Value::Str(s) => s,
        Value::Int(i) => i.to_string(),
        Value::Float(f) => format_float(f),
        Value::Bool(b) => b.to_string(),
        other => return c.expected("a String, number or Boolean", &other),
    }))
}

// ---- numbers ----------------------------------------------------------

fn abs(c: &Call, a: Vec<Value>) -> Result<Value> {
    match arg(a) {
        Value::Int(i) => i.checked_abs().map(Value::Int).ok_or_else(|| crate::error::Error::new("integer overflow")),
        Value::Float(f) => Ok(Value::Float(f.abs())),
        other => c.expected("a number", &other),
    }
}

fn sign(c: &Call, a: Vec<Value>) -> Result<Value> {
    let x = c.number(arg(a))?;
    Ok(Value::Int(if x > 0.0 {
        1
    } else if x < 0.0 {
        -1
    } else {
        0
    }))
}

fn to_integer(c: &Call, a: Vec<Value>) -> Result<Value> {
    match arg(a) {
        Value::Int(i) => Ok(Value::Int(i)),
        Value::Float(f) => float_to_int(f),
        Value::Bool(b) => Ok(Value::Int(b as i64)),
        Value::Str(s) => {
            let t = s.trim();
            if let Ok(i) = t.parse::<i64>() {
                return Ok(Value::Int(i));
            }
            match t.parse::<f64>() {
                Ok(f) if f.is_finite() => float_to_int(f),
                _ => Ok(Value::Null),
            }
        }
        other => c.expected("a String, number or Boolean", &other),
    }
}

fn float_to_int(f: f64) -> Result<Value> {
    let t = f.trunc();
    if !t.is_finite() || t < i64::MIN as f64 || t >= i64::MAX as f64 {
        return err!("integer overflow");
    }
    Ok(Value::Int(t as i64))
}

fn to_float(c: &Call, a: Vec<Value>) -> Result<Value> {
    match arg(a) {
        Value::Int(i) => Ok(Value::Float(i as f64)),
        Value::Float(f) => Ok(Value::Float(f)),
        Value::Str(s) => Ok(s.trim().parse::<f64>().map(Value::Float).unwrap_or(Value::Null)),
        other => c.expected("a String or number", &other),
    }
}

// ---- dates ------------------------------------------------------------

fn date(c: &Call, a: Vec<Value>) -> Result<Value> {
    match a.into_iter().next() {
        None => Ok(Value::Date(c.ctx.session.today)),
        Some(Value::Null) => Ok(Value::Null),
        Some(Value::Str(s)) => Ok(Value::Date(Date::parse(&s)?)),
        Some(Value::Date(d)) => Ok(Value::Date(d)),
        Some(Value::Map(m)) => {
            let part = |k: &str, default: i64| -> Result<i64> {
                match m.get(k) {
                    None => Ok(default),
                    Some(Value::Int(i)) => Ok(*i),
                    Some(other) => c.expected("Integer", other),
                }
            };
            let (y, mo, d) = (part("year", 1)?, part("month", 1)?, part("day", 1)?);
            match (u32::try_from(mo), u32::try_from(d)) {
                (Ok(mo), Ok(d)) => match Date::from_ymd(y, mo, d) {
                    Some(date) => Ok(Value::Date(date)),
                    None => err!("invalid date {:04}-{:02}-{:02}", y, mo, d),
                },
                _ => err!("invalid date"),
            }
        }
        Some(other) => c.expected("String", &other),
    }
}

fn duration(c: &Call, a: Vec<Value>) -> Result<Value> {
    let m = match arg(a) {
        Value::Map(m) => m,
        other => return c.expected("Map", &other),
    };
    let mut d = Duration::default();
    for (k, v) in m {
        let Value::Int(n) = v else { return c.expected("Integer", &v) };
        match k.as_str() {
            "years" => d.months += n * 12,
            "months" => d.months += n,
            "weeks" => d.days += n * 7,
            "days" => d.days += n,
            _ => return err!("duration has no unit {}", k),
        }
    }
    Ok(Value::Duration(d))
}

fn two_dates(c: &Call, a: Vec<Value>) -> Result<(Date, Date)> {
    let mut it = a.into_iter();
    let mut next = || match it.next().unwrap() {
        Value::Date(d) => Ok(d),
        other => c.expected("Date", &other),
    };
    Ok((next()?, next()?))
}

// ---- graph ------------------------------------------------------------

fn length(c: &Call, a: Vec<Value>) -> Result<Value> {
    match arg(a) {
        Value::Path(p) => Ok(Value::Int(p.rels.len() as i64)),
        other => c.expected("Path", &other),
    }
}

fn id(c: &Call, a: Vec<Value>) -> Result<Value> {
    match arg(a) {
        Value::Node(id) => Ok(Value::Str(format!("n{}", id))),
        Value::Rel(id) => Ok(Value::Str(format!("e{}", id))),
        other => c.expected("Node or Relationship", &other),
    }
}

fn labels(c: &Call, a: Vec<Value>) -> Result<Value> {
    match arg(a) {
        Value::Node(id) => {
            let n = c.ctx.graph.node(id);
            Ok(Value::List(n.map(|n| n.labels.iter().cloned().map(Value::Str).collect()).unwrap_or_default()))
        }
        other => c.expected("Node", &other),
    }
}

fn typ(c: &Call, a: Vec<Value>) -> Result<Value> {
    match arg(a) {
        Value::Rel(id) => Ok(c.ctx.graph.rel(id).map(|r| Value::Str(r.typ.clone())).unwrap_or(Value::Null)),
        other => c.expected("Relationship", &other),
    }
}

fn properties(c: &Call, a: Vec<Value>) -> Result<Value> {
    let g = c.ctx.graph;
    let props: BTreeMap<String, Value> = match arg(a) {
        Value::Map(m) => m,
        Value::Node(id) => g.node(id).map(|n| n.props.clone()).unwrap_or_default(),
        Value::Rel(id) => g.rel(id).map(|r| r.props.clone()).unwrap_or_default(),
        other => return c.expected("Map, Node or Relationship", &other),
    };
    Ok(Value::Map(props))
}

fn end_node(c: &Call, a: Vec<Value>, start: bool) -> Result<Value> {
    match arg(a) {
        Value::Rel(id) => {
            Ok(c.ctx.graph.rel(id).map(|r| Value::Node(if start { r.src } else { r.dst })).unwrap_or(Value::Null))
        }
        other => c.expected("Relationship", &other),
    }
}
