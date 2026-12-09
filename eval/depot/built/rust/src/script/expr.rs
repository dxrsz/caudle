//! Expressions: tokenising, parsing and evaluation.
//!
//! Precedence, loosest first: `or`, `and`, `not`, comparisons, `+ -`,
//! `* / %`, unary `-`, then literals, variables, calls and brackets.

use super::value::Value;
use crate::error::{Error, Result};
use crate::fail;
use crate::money::Money;

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Int(i64),
    Money(Money),
    Text(String),
    Ident(String),
    Var(String),
    Op(&'static str),
    LParen,
    RParen,
    Comma,
}

const OPS: [&str; 13] = ["==", "!=", "<=", ">=", "<", ">", "+", "-", "*", "/", "%", "=", "!"];

fn tokenize(s: &str) -> Result<Vec<Token>> {
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    let mut out = Vec::new();
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
        } else if c == '(' {
            out.push(Token::LParen);
            i += 1;
        } else if c == ')' {
            out.push(Token::RParen);
            i += 1;
        } else if c == ',' {
            out.push(Token::Comma);
            i += 1;
        } else if c == '"' {
            let start = i + 1;
            let Some(len) = chars[start..].iter().position(|&ch| ch == '"') else {
                fail!("unterminated quote");
            };
            out.push(Token::Text(chars[start..start + len].iter().collect()));
            i = start + len + 1;
        } else if c.is_ascii_digit() {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                i += 1;
            }
            let lit: String = chars[start..i].iter().collect();
            if lit.contains('.') {
                out.push(Token::Money(Money::parse(&lit)?));
            } else {
                out.push(Token::Int(lit.parse().map_err(|_| Error::new(format!("invalid number {lit}")))?));
            }
        } else if c == '$' {
            // `$NAME` or `${NAME}`: a variable.
            let braced = chars.get(i + 1) == Some(&'{');
            let start = if braced { i + 2 } else { i + 1 };
            let mut j = start;
            while j < chars.len() && (chars[j].is_alphanumeric() || chars[j] == '_') {
                j += 1;
            }
            if j == start || (braced && chars.get(j) != Some(&'}')) {
                fail!("unexpected $ in expression");
            }
            out.push(Token::Var(chars[start..j].iter().collect()));
            i = if braced { j + 1 } else { j };
        } else if c.is_alphabetic() || c == '_' {
            let start = i;
            while i < chars.len()
                && (chars[i].is_alphanumeric()
                    || chars[i] == '_'
                    || (chars[i] == '.' && chars.get(i + 1).is_some_and(|c| c.is_alphabetic())))
            {
                i += 1;
            }
            out.push(Token::Ident(chars[start..i].iter().collect()));
        } else {
            let rest: String = chars[i..chars.len().min(i + 2)].iter().collect();
            let Some(op) = OPS.iter().find(|op| rest.starts_with(**op)) else {
                fail!("unexpected {c} in expression");
            };
            if *op == "=" || *op == "!" {
                fail!("unexpected {op} in expression");
            }
            out.push(Token::Op(op));
            i += op.len();
        }
    }
    Ok(out)
}

#[derive(Debug, Clone)]
pub enum Expr {
    Lit(Value),
    Var(String),
    Call(String, Vec<Expr>),
    Unary(&'static str, Box<Expr>),
    Binary(&'static str, Box<Expr>, Box<Expr>),
}

/// Where an expression gets its variables and functions from.
pub trait Env {
    fn var(&self, name: &str) -> Result<Value>;
    fn call(&self, name: &str, args: &[Value]) -> Result<Value>;
}

struct Parser {
    toks: Vec<Token>,
    pos: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Token> {
        self.toks.get(self.pos)
    }

    fn next(&mut self) -> Option<Token> {
        let t = self.toks.get(self.pos).cloned();
        self.pos += 1;
        t
    }

    fn eat_word(&mut self, w: &str) -> bool {
        if matches!(self.peek(), Some(Token::Ident(x)) if x == w) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn eat_op(&mut self, ops: &[&'static str]) -> Option<&'static str> {
        if let Some(Token::Op(op)) = self.peek()
            && ops.contains(op)
        {
            let op = *op;
            self.pos += 1;
            return Some(op);
        }
        None
    }

    fn or(&mut self) -> Result<Expr> {
        let mut e = self.and()?;
        while self.eat_word("or") {
            e = Expr::Binary("or", Box::new(e), Box::new(self.and()?));
        }
        Ok(e)
    }

    fn and(&mut self) -> Result<Expr> {
        let mut e = self.not()?;
        while self.eat_word("and") {
            e = Expr::Binary("and", Box::new(e), Box::new(self.not()?));
        }
        Ok(e)
    }

    fn not(&mut self) -> Result<Expr> {
        if self.eat_word("not") {
            return Ok(Expr::Unary("not", Box::new(self.not()?)));
        }
        self.comparison()
    }

    fn comparison(&mut self) -> Result<Expr> {
        let mut e = self.additive()?;
        while let Some(op) = self.eat_op(&["==", "!=", "<=", ">=", "<", ">"]) {
            e = Expr::Binary(op, Box::new(e), Box::new(self.additive()?));
        }
        Ok(e)
    }

    fn additive(&mut self) -> Result<Expr> {
        let mut e = self.term()?;
        while let Some(op) = self.eat_op(&["+", "-"]) {
            e = Expr::Binary(op, Box::new(e), Box::new(self.term()?));
        }
        Ok(e)
    }

    fn term(&mut self) -> Result<Expr> {
        let mut e = self.unary()?;
        while let Some(op) = self.eat_op(&["*", "/", "%"]) {
            e = Expr::Binary(op, Box::new(e), Box::new(self.unary()?));
        }
        Ok(e)
    }

    fn unary(&mut self) -> Result<Expr> {
        if self.eat_op(&["-"]).is_some() {
            return Ok(Expr::Unary("-", Box::new(self.unary()?)));
        }
        self.primary()
    }

    fn primary(&mut self) -> Result<Expr> {
        match self.next() {
            Some(Token::Int(n)) => Ok(Expr::Lit(Value::Int(n))),
            Some(Token::Money(m)) => Ok(Expr::Lit(Value::Money(m))),
            Some(Token::Text(s)) => Ok(Expr::Lit(Value::Text(s))),
            Some(Token::Var(name)) => Ok(Expr::Var(name)),
            Some(Token::LParen) => {
                let e = self.or()?;
                match self.next() {
                    Some(Token::RParen) => Ok(e),
                    _ => fail!("missing )"),
                }
            }
            Some(Token::Ident(name)) => match name.as_str() {
                "true" => Ok(Expr::Lit(Value::Bool(true))),
                "false" => Ok(Expr::Lit(Value::Bool(false))),
                _ if self.peek() == Some(&Token::LParen) => {
                    self.pos += 1;
                    let mut args = Vec::new();
                    if self.peek() == Some(&Token::RParen) {
                        self.pos += 1;
                    } else {
                        loop {
                            args.push(self.or()?);
                            match self.next() {
                                Some(Token::Comma) => continue,
                                Some(Token::RParen) => break,
                                _ => fail!("missing ) after arguments to {name}"),
                            }
                        }
                    }
                    Ok(Expr::Call(name, args))
                }
                _ => Ok(Expr::Var(name)),
            },
            Some(t) => fail!("unexpected {} in expression", describe(&t)),
            None => fail!("expression ends too soon"),
        }
    }
}

fn describe(t: &Token) -> String {
    match t {
        Token::Op(op) => op.to_string(),
        Token::RParen => ")".into(),
        Token::Comma => ",".into(),
        Token::LParen => "(".into(),
        Token::Int(n) => n.to_string(),
        Token::Money(m) => m.to_string(),
        Token::Text(s) => format!("\"{s}\""),
        Token::Ident(s) => s.clone(),
        Token::Var(s) => format!("${s}"),
    }
}

pub fn parse(s: &str) -> Result<Expr> {
    let toks = tokenize(s)?;
    if toks.is_empty() {
        fail!("missing expression");
    }
    let mut p = Parser { toks, pos: 0 };
    let e = p.or()?;
    if let Some(t) = p.peek() {
        fail!("unexpected {} in expression", describe(t));
    }
    Ok(e)
}

impl Expr {
    /// The names of the variables the expression reads.
    pub fn var_names(&self) -> Vec<&str> {
        let mut v = Vec::new();
        self.collect_vars(&mut v);
        v
    }

    fn collect_vars<'a>(&'a self, v: &mut Vec<&'a str>) {
        match self {
            Expr::Lit(_) => {}
            Expr::Var(n) => v.push(n),
            Expr::Call(_, args) => args.iter().for_each(|a| a.collect_vars(v)),
            Expr::Unary(_, a) => a.collect_vars(v),
            Expr::Binary(_, a, b) => {
                a.collect_vars(v);
                b.collect_vars(v);
            }
        }
    }
}

pub fn eval(e: &Expr, env: &dyn Env) -> Result<Value> {
    Ok(match e {
        Expr::Lit(v) => v.clone(),
        Expr::Var(name) => env.var(name)?,
        Expr::Call(name, args) => {
            let vals = args.iter().map(|a| eval(a, env)).collect::<Result<Vec<_>>>()?;
            env.call(name, &vals)?
        }
        Expr::Unary("not", a) => Value::Bool(!eval(a, env)?.as_bool()?),
        Expr::Unary(_, a) => eval(a, env)?.neg()?,
        Expr::Binary(op, a, b) => {
            let a = eval(a, env)?;
            if *op == "and" || *op == "or" {
                let left = a.as_bool()?;
                if (*op == "and" && !left) || (*op == "or" && left) {
                    return Ok(Value::Bool(left));
                }
                return Ok(Value::Bool(eval(b, env)?.as_bool()?));
            }
            let b = eval(b, env)?;
            match *op {
                "+" => a.add(&b)?,
                "-" => a.sub(&b)?,
                "*" => a.mul(&b)?,
                "/" => a.div(&b)?,
                "%" => a.rem(&b)?,
                "==" => Value::Bool(a.compare(&b)?.is_eq()),
                "!=" => Value::Bool(a.compare(&b)?.is_ne()),
                "<" => Value::Bool(a.compare(&b)?.is_lt()),
                "<=" => Value::Bool(a.compare(&b)?.is_le()),
                ">" => Value::Bool(a.compare(&b)?.is_gt()),
                ">=" => Value::Bool(a.compare(&b)?.is_ge()),
                _ => unreachable!("unknown operator {op}"),
            }
        }
    })
}
