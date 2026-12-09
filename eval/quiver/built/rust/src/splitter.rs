//! Splits the input lines into statements.
//!
//! A statement ends at the end of a line unless the line ends with a
//! backslash, or inside brackets or quoted text, in which case the next line
//! continues it. A `;` outside brackets and quotes also ends a statement, so
//! several may share a line. `//` outside quotes starts a comment. So that an
//! unclosed bracket or quote does not swallow the rest of a script, a line
//! that starts in its first column with a statement keyword always begins a
//! new statement (unless the line before ended with a backslash).
//!
//! Each statement keeps the lines it came from, so that an error can point
//! at the place in the line as typed.

use crate::parser::is_statement_keyword;

/// One statement's text and where it came from.
#[derive(Debug, Clone, PartialEq)]
pub struct Source {
    /// The statement: the parts of its lines, joined by newlines, with
    /// comments and the closing `;` left out and a continuing backslash
    /// replaced by a space, so that offsets line up with the lines.
    pub text: String,
    /// The lines as typed.
    pub lines: Vec<String>,
    /// Where in the first line the statement begins.
    pub offset: usize,
}

impl Source {
    /// A statement from a single line.
    pub fn line(text: &str) -> Source {
        Source { text: text.to_string(), lines: vec![text.to_string()], offset: 0 }
    }

    /// The line (from 0) and the column (from 1, in characters) of a byte
    /// offset in `text`.
    pub fn locate(&self, pos: usize) -> (usize, usize) {
        let pos = pos.min(self.text.len());
        let before = &self.text[..pos];
        let line = before.matches('\n').count();
        let line_start = before.rfind('\n').map_or(0, |i| i + 1);
        let mut byte_col = pos - line_start;
        if line == 0 {
            byte_col += self.offset;
        }
        let raw = self.lines.get(line).map(String::as_str).unwrap_or("");
        let col = if byte_col <= raw.len() && raw.is_char_boundary(byte_col) {
            raw[..byte_col].chars().count()
        } else {
            raw.chars().count() + (byte_col - raw.len().min(byte_col))
        };
        (line, col + 1)
    }
}

#[derive(Debug, Default)]
pub struct Splitter {
    /// The statement being collected.
    text: String,
    lines: Vec<String>,
    offset: usize,
    /// How many brackets are open.
    depth: usize,
    /// The quote character of the text we are inside, if any.
    quote: Option<char>,
    /// Whether the previous line ended with a backslash.
    continued: bool,
}

impl Splitter {
    /// Feeds one line; returns the statements it completes.
    pub fn feed(&mut self, line: &str) -> Vec<Source> {
        let mut out = Vec::new();
        let line = line.trim_end_matches(['\r', '\n']);
        let open = self.depth > 0 || self.quote.is_some();
        if open && !self.continued && starts_with_keyword(line) {
            self.emit(&mut out);
        }
        let started = !self.text.trim().is_empty();
        if started {
            self.text.push('\n');
            self.lines.push(line.to_string());
        }
        let mut fresh = !started; // no statement under way yet in this line
        let mut iter = line.char_indices().peekable();
        while let Some((i, c)) = iter.next() {
            if fresh {
                if c.is_whitespace() {
                    continue;
                }
                fresh = false;
                self.offset = i;
                self.lines = vec![line.to_string()];
            }
            if let Some(q) = self.quote {
                self.text.push(c);
                if c == '\\' && q != '`' {
                    if let Some((_, n)) = iter.next() {
                        self.text.push(n);
                    }
                } else if c == q {
                    self.quote = None;
                }
                continue;
            }
            match c {
                '/' if iter.peek().is_some_and(|(_, n)| *n == '/') => break,
                '"' | '\'' | '`' => {
                    self.quote = Some(c);
                    self.text.push(c);
                }
                '(' | '[' | '{' => {
                    self.depth += 1;
                    self.text.push(c);
                }
                ')' | ']' | '}' => {
                    self.depth = self.depth.saturating_sub(1);
                    self.text.push(c);
                }
                ';' if self.depth == 0 => {
                    self.emit(&mut out);
                    fresh = true;
                }
                c => self.text.push(c),
            }
        }
        self.continued = false;
        if self.text.trim().is_empty() {
            self.reset();
            return out;
        }
        if self.quote.is_some() || self.depth > 0 {
            return out;
        }
        let trimmed = self.text.trim_end().len();
        if self.text[..trimmed].ends_with('\\') {
            self.text.truncate(trimmed - 1);
            self.text.push(' ');
            self.continued = true;
            return out;
        }
        self.emit(&mut out);
        out
    }

    /// Ends the input: whatever is left is a statement.
    pub fn finish(&mut self) -> Option<Source> {
        let mut out = Vec::new();
        self.emit(&mut out);
        out.pop()
    }

    fn emit(&mut self, out: &mut Vec<Source>) {
        let text = self.text.trim_end();
        if !text.trim().is_empty() {
            out.push(Source { text: text.to_string(), lines: std::mem::take(&mut self.lines), offset: self.offset });
        }
        self.reset();
    }

    fn reset(&mut self) {
        self.text.clear();
        self.lines.clear();
        self.offset = 0;
        self.depth = 0;
        self.quote = None;
    }
}

/// Whether a line starts, in its first column, with a statement keyword.
fn starts_with_keyword(line: &str) -> bool {
    let word: String = line.chars().take_while(|c| c.is_ascii_alphabetic()).collect();
    !word.is_empty() && is_statement_keyword(&word)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(v: Vec<Source>) -> Vec<String> {
        v.into_iter().map(|s| s.text).collect()
    }

    #[test]
    fn splits_and_joins() {
        let mut s = Splitter::default();
        assert_eq!(texts(s.feed("RETURN 1; RETURN 2 // c")), vec!["RETURN 1", "RETURN 2"]);
        assert!(s.feed("RETURN [1,").is_empty());
        assert_eq!(texts(s.feed("2]")), vec!["RETURN [1,\n2]"]);
        assert!(s.feed("RETURN 1 \\").is_empty());
        assert_eq!(texts(s.feed("+ 2")), vec!["RETURN 1  \n+ 2"]);
        assert_eq!(texts(s.feed("RETURN \"a;b // c\"")), vec!["RETURN \"a;b // c\""]);
    }

    #[test]
    fn keyword_line_ends_an_open_statement() {
        let mut s = Splitter::default();
        assert!(s.feed("RETURN (1 + 2").is_empty());
        assert_eq!(texts(s.feed("RETURN 3")), vec!["RETURN (1 + 2", "RETURN 3"]);
    }

    #[test]
    fn locates_positions() {
        let mut s = Splitter::default();
        let out = s.feed("RETURN 1;  RETURN 2 +");
        assert_eq!(out[1].locate(out[1].text.len()), (0, 22));
        assert!(s.feed("MATCH (p) \\").is_empty());
        let out = s.feed("  RETURN p");
        assert_eq!(out[0].locate(out[0].text.find("RETURN").unwrap()), (1, 3));
    }
}
