//! Parsing the comma-separated lines that follow LOAD CSV.

use crate::err;
use crate::error::Result;

/// Splits one line into fields. Fields in double quotes may contain commas
/// and `""` for a quote. `None` stands for an empty field.
pub fn split_line(line: &str) -> Result<Vec<Option<String>>> {
    let mut fields = Vec::new();
    let mut chars = line.chars().peekable();
    loop {
        let mut field = String::new();
        let mut quoted = false;
        if chars.peek() == Some(&'"') {
            quoted = true;
            chars.next();
            loop {
                match chars.next() {
                    Some('"') if chars.peek() == Some(&'"') => {
                        chars.next();
                        field.push('"');
                    }
                    Some('"') => break,
                    Some(c) => field.push(c),
                    None => return err!("unterminated quoted value"),
                }
            }
        }
        while let Some(&c) = chars.peek() {
            if c == ',' {
                break;
            }
            field.push(c);
            chars.next();
        }
        fields.push(if field.is_empty() && !quoted { None } else { Some(field) });
        if chars.next().is_none() {
            break;
        }
    }
    Ok(fields)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quoting() {
        let f = split_line(r#"a,"b, c",,"d ""e""""#).unwrap();
        assert_eq!(f, vec![Some("a".into()), Some("b, c".into()), None, Some("d \"e\"".into())]);
        assert_eq!(split_line("").unwrap(), vec![None]);
    }
}
