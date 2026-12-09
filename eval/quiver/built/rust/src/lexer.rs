//! Turns a statement's text into tokens.

use crate::err_at;
use crate::error::Result;

#[derive(Debug, Clone, PartialEq)]
pub enum Tok {
    Int(i64),
    Float(f64),
    Str(String),
    /// A plain identifier or keyword (keywords are recognised by the parser).
    Ident(String),
    /// An identifier written in backticks; never a keyword.
    Quoted(String),
    /// `$name`
    Param(String),
    /// Punctuation and operators, as written.
    Sym(&'static str),
    /// Text that is not a valid token (such as `1abc`); the parser rejects it.
    Invalid(String),
    Eof,
}

#[derive(Debug, Clone)]
pub struct Token {
    pub tok: Tok,
    pub start: usize,
    pub end: usize,
}

const SYMBOLS: &[&str] = &[
    "<>", "<=", ">=", "=~", "=>", "..", "+=", "!=", "(", ")", "[", "]", "{", "}", ",", ".", ":", ";", "+", "-", "*",
    "/", "%", "^", "=", "<", ">", "|",
];

pub fn tokenize(src: &str) -> Result<Vec<Token>> {
    let bytes = src.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i];
        if c.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if c == b'/' && bytes.get(i + 1) == Some(&b'/') {
            break;
        }
        let start = i;
        if c.is_ascii_digit() || (c == b'.' && bytes.get(i + 1).is_some_and(|b| b.is_ascii_digit())) {
            let (tok, end) = number(src, i)?;
            out.push(Token { tok, start, end });
            i = end;
            continue;
        }
        if c == b'"' || c == b'\'' {
            let (s, end) = string(src, i)?;
            out.push(Token { tok: Tok::Str(s), start, end });
            i = end;
            continue;
        }
        if c == b'`' {
            let rest = &src[i + 1..];
            let Some(close) = rest.find('`') else {
                return err_at!(i, "unterminated identifier");
            };
            let end = i + 1 + close + 1;
            out.push(Token { tok: Tok::Quoted(rest[..close].to_string()), start, end });
            i = end;
            continue;
        }
        if c == b'$' {
            let mut j = i + 1;
            while j < bytes.len() && is_ident_char(bytes[j]) {
                j += 1;
            }
            if j == i + 1 {
                return err_at!(i, "unexpected $");
            }
            out.push(Token { tok: Tok::Param(src[i + 1..j].to_string()), start, end: j });
            i = j;
            continue;
        }
        if is_ident_start(c) {
            let mut j = i;
            while j < bytes.len() && is_ident_char(bytes[j]) {
                j += 1;
            }
            out.push(Token { tok: Tok::Ident(src[i..j].to_string()), start, end: j });
            i = j;
            continue;
        }
        if let Some(sym) = SYMBOLS.iter().find(|s| src[i..].starts_with(**s)) {
            // Arrows are not tokens: the parser reads `<`, `-` and `>` in patterns.
            out.push(Token { tok: Tok::Sym(sym), start, end: i + sym.len() });
            i += sym.len();
            continue;
        }
        let ch = src[i..].chars().next().unwrap();
        return err_at!(i, "unexpected {}", ch);
    }
    out.push(Token { tok: Tok::Eof, start: src.len(), end: src.len() });
    Ok(out)
}

fn is_ident_start(c: u8) -> bool {
    c.is_ascii_alphabetic() || c == b'_' || c >= 0x80
}

fn is_ident_char(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_' || c >= 0x80
}

fn number(src: &str, start: usize) -> Result<(Tok, usize)> {
    let b = src.as_bytes();
    let mut i = start;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    let mut float = false;
    // A `.` followed by a digit continues the number; `1..3` is a range.
    if i < b.len() && b[i] == b'.' && b.get(i + 1).is_some_and(|c| c.is_ascii_digit()) {
        float = true;
        i += 1;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
    }
    if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
        let mut j = i + 1;
        if j < b.len() && (b[j] == b'+' || b[j] == b'-') {
            j += 1;
        }
        if j < b.len() && b[j].is_ascii_digit() {
            float = true;
            while j < b.len() && b[j].is_ascii_digit() {
                j += 1;
            }
            i = j;
        }
    }
    if i < b.len() && is_ident_char(b[i]) {
        let mut j = i;
        while j < b.len() && is_ident_char(b[j]) {
            j += 1;
        }
        return Ok((Tok::Invalid(src[start..j].to_string()), j));
    }
    let text = &src[start..i];
    if float {
        match text.parse::<f64>() {
            Ok(f) => Ok((Tok::Float(f), i)),
            Err(_) => err_at!(start, "invalid number {}", text),
        }
    } else {
        match text.parse::<i64>() {
            Ok(n) => Ok((Tok::Int(n), i)),
            Err(_) => err_at!(start, "integer too large: {}", text),
        }
    }
}

fn string(src: &str, start: usize) -> Result<(String, usize)> {
    let quote = src.as_bytes()[start] as char;
    let mut out = String::new();
    let mut chars = src[start + 1..].char_indices();
    while let Some((off, c)) = chars.next() {
        if c == quote {
            return Ok((out, start + 1 + off + 1));
        }
        if c == '\\' {
            match chars.next() {
                Some((_, 'n')) => out.push('\n'),
                Some((_, 't')) => out.push('\t'),
                Some((_, 'r')) => out.push('\r'),
                Some((_, '\\')) => out.push('\\'),
                Some((_, '\'')) => out.push('\''),
                Some((_, '"')) => out.push('"'),
                Some((off, other)) => return err_at!(start + 1 + off - 1, "invalid escape \\{}", other),
                None => break,
            }
        } else {
            out.push(c);
        }
    }
    err_at!(start, "unterminated string")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn toks(s: &str) -> Vec<Tok> {
        tokenize(s).unwrap().into_iter().map(|t| t.tok).collect()
    }

    #[test]
    fn numbers_and_ranges() {
        assert_eq!(toks("1..3"), vec![Tok::Int(1), Tok::Sym(".."), Tok::Int(3), Tok::Eof]);
        assert_eq!(toks("2.50"), vec![Tok::Float(2.5), Tok::Eof]);
    }

    #[test]
    fn strings() {
        assert_eq!(toks(r#"'a\'b' "c\td""#), vec![Tok::Str("a'b".into()), Tok::Str("c\td".into()), Tok::Eof]);
    }
}
