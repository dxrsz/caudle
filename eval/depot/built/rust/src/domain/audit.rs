//! A record of every command that changed anything.

use crate::date::Date;

#[derive(Debug, Clone)]
pub struct AuditEntry {
    pub seq: u32,
    pub date: Date,
    pub user: String,
    pub command: String,
    /// Lines of data the command read, if any.
    pub data: Vec<String>,
    /// The transaction it was part of, if any: undone and redone together.
    pub group: Option<u32>,
}

#[derive(Debug, Clone, Default)]
pub struct AuditLog {
    pub entries: Vec<AuditEntry>,
}

impl AuditLog {
    pub fn record(&mut self, date: Date, user: &str, command: &str, data: &[String], group: Option<u32>) {
        let seq = self.entries.len() as u32 + 1;
        let (user, command, data) = (user.to_string(), command.to_string(), data.to_vec());
        let e = AuditEntry { seq, date, user, command, data, group };
        self.entries.push(e);
    }
}
