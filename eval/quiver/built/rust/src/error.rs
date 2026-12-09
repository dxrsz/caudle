//! The single error type used throughout Quiver.

use std::fmt;

/// An error that stops a statement. Its message is printed after `error: `;
/// `pos`, when known, is the byte offset in the statement's text of the
/// place the error belongs to.
#[derive(Debug, Clone, PartialEq)]
pub struct Error {
    pub msg: String,
    pub pos: Option<usize>,
}

impl Error {
    pub fn new(msg: impl Into<String>) -> Self {
        Error { msg: msg.into(), pos: None }
    }

    /// Places the error at `pos`, unless it already has a place (the
    /// innermost place wins).
    pub fn at(mut self, pos: usize) -> Self {
        if self.pos.is_none() {
            self.pos = Some(pos);
        }
        self
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.msg)
    }
}

pub type Result<T> = std::result::Result<T, Error>;

/// Placing the error of a result.
pub trait At {
    fn at(self, pos: usize) -> Self;
}

impl<T> At for Result<T> {
    fn at(self, pos: usize) -> Self {
        self.map_err(|e| e.at(pos))
    }
}

/// Builds an `Err(Error)` from a format string.
#[macro_export]
macro_rules! err {
    ($($arg:tt)*) => {
        Err($crate::error::Error::new(format!($($arg)*)))
    };
}

/// Builds an `Err(Error)` placed at a position.
#[macro_export]
macro_rules! err_at {
    ($pos:expr, $($arg:tt)*) => {
        Err($crate::error::Error::new(format!($($arg)*)).at($pos))
    };
}
