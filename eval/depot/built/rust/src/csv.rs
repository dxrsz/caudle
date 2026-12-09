//! Comma-separated values: reading and writing one line at a time.

use crate::error::Result;
use crate::fail;

/// Splits a CSV line into fields. Quoted fields may contain commas, and a
/// doubled quote inside them stands for one quote.
pub fn parse_line(line: &str) -> Result<Vec<String>> {
    let mut fields = Vec::new();
    let mut cur = String::new();
    let mut chars = line.chars().peekable();
    let mut quoted = false;
    let mut at_start = true;
    while let Some(c) = chars.next() {
        if quoted {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    cur.push('"');
                    chars.next();
                } else {
                    quoted = false;
                }
            } else {
                cur.push(c);
            }
        } else if c == '"' && at_start {
            quoted = true;
            at_start = false;
        } else if c == ',' {
            fields.push(std::mem::take(&mut cur));
            at_start = true;
        } else {
            cur.push(c);
            at_start = false;
        }
    }
    if quoted {
        fail!("unterminated quote");
    }
    fields.push(cur);
    Ok(fields)
}

/// Quotes a field if it needs it: it contains a comma or a quote, or starts
/// or ends with a space.
pub fn quote(field: &str) -> String {
    if field.contains(',') || field.contains('"') || field.starts_with(' ') || field.ends_with(' ') {
        format!("\"{}\"", field.replace('"', "\"\""))
    } else {
        field.to_string()
    }
}

pub fn format_line<S: AsRef<str>>(fields: &[S]) -> String {
    fields.iter().map(|f| quote(f.as_ref())).collect::<Vec<_>>().join(",")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let f = parse_line(r#"WID-1,"Blue widget, large",2.50,"12"" saw","#).unwrap();
        assert_eq!(f, vec!["WID-1", "Blue widget, large", "2.50", "12\" saw", ""]);
        assert_eq!(format_line(&f), r#"WID-1,"Blue widget, large",2.50,"12"" saw","#);
    }
}
