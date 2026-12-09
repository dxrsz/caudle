use crate::error::{Error, Result};

/// A word of a command line, with where it started and whether it was quoted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Word {
    pub text: String,
    /// Byte offset in the line where the word (or its opening quote) starts.
    pub start: usize,
    pub quoted: bool,
}

/// Splits a command line into words. Words are separated by spaces; a word
/// in double quotes may contain spaces. There are no escapes.
pub fn split_words(line: &str) -> Result<Vec<String>> {
    Ok(split_words_full(line)?.into_iter().map(|w| w.text).collect())
}

/// As `split_words`, keeping each word's position and whether it was quoted.
pub fn split_words_full(line: &str) -> Result<Vec<Word>> {
    let mut words = Vec::new();
    let mut chars = line.char_indices().peekable();
    loop {
        while chars.peek().is_some_and(|&(_, c)| c == ' ') {
            chars.next();
        }
        let Some(&(start, c)) = chars.peek() else { break };
        let mut text = String::new();
        let quoted = c == '"';
        if quoted {
            chars.next();
            loop {
                match chars.next() {
                    Some((_, '"')) => break,
                    Some((_, ch)) => text.push(ch),
                    None => return Err(Error::new("unterminated quote")),
                }
            }
        } else {
            while let Some(&(_, ch)) = chars.peek() {
                if ch == ' ' {
                    break;
                }
                text.push(ch);
                chars.next();
            }
        }
        words.push(Word { text, start, quoted });
    }
    Ok(words)
}
