//! Notes and tags on records.

use std::collections::BTreeMap;

use super::Depot;
use crate::date::Date;
use crate::error::Result;
use crate::fail;

/// The kinds of record that can carry notes and tags, in listing order.
pub const KINDS: [&str; 5] = ["product", "customer", "order", "invoice", "po"];

/// A record: its kind and id.
pub type RecordKey = (String, String);

#[derive(Debug, Clone)]
pub struct Note {
    pub no: u32,
    pub date: Date,
    pub user: String,
    pub text: String,
}

/// A record's notes, numbered from 1; numbers are not reused.
#[derive(Debug, Clone, Default)]
pub struct Notes {
    pub notes: Vec<Note>,
    pub last_no: u32,
}

/// Tags are lower-case words: letters, digits and `-`, starting with a letter.
pub fn valid_tag(s: &str) -> bool {
    s.chars().next().is_some_and(|c| c.is_ascii_lowercase())
        && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

impl Depot {
    /// Checks a record exists and gives its key.
    pub fn record_key(&self, kind: &str, id: &str) -> Result<RecordKey> {
        match kind {
            "product" => {
                self.product(id)?;
            }
            "customer" => {
                self.customer(id)?;
            }
            "order" => {
                self.order(id)?;
            }
            "invoice" => {
                self.invoice(id)?;
            }
            "po" => {
                self.purchase_order(id)?;
            }
            _ => fail!("cannot annotate {kind}"),
        }
        Ok((kind.to_string(), id.to_string()))
    }

    /// A record's name, for listing: what it is called, or whose it is.
    pub fn record_name(&self, key: &RecordKey) -> String {
        let (kind, id) = (key.0.as_str(), key.1.as_str());
        let customer_name = |c: u32| self.customers.get(&c).map(|c| c.name.clone()).unwrap_or_default();
        match kind {
            "product" => self.product(id).map(|p| p.name.clone()).unwrap_or_default(),
            "customer" => self.customer(id).map(|c| c.name.clone()).unwrap_or_default(),
            "order" => self.order(id).map(|o| customer_name(o.customer)).unwrap_or_default(),
            "invoice" => self.invoice(id).map(|i| customer_name(i.customer)).unwrap_or_default(),
            "po" => self
                .purchase_order(id)
                .ok()
                .and_then(|p| self.suppliers.get(&p.supplier))
                .map(|s| s.name.clone())
                .unwrap_or_default(),
            _ => String::new(),
        }
    }

    pub fn add_note(&mut self, key: RecordKey, text: &str) -> Result<u32> {
        if text.trim().is_empty() {
            fail!("empty name");
        }
        let (date, user) = (self.today, self.actor.clone());
        let n = self.notes.entry(key).or_default();
        n.last_no += 1;
        let no = n.last_no;
        n.notes.push(Note { no, date, user, text: text.to_string() });
        Ok(no)
    }

    pub fn remove_note(&mut self, key: &RecordKey, no: u32) -> Result<()> {
        let found = self.notes.get_mut(key).and_then(|n| n.notes.iter().position(|x| x.no == no).map(|i| (n, i)));
        let Some((n, i)) = found else { fail!("no note {no} on {} {}", key.0, key.1) };
        n.notes.remove(i);
        Ok(())
    }

    pub fn notes_of(&self, key: &RecordKey) -> &[Note] {
        self.notes.get(key).map_or(&[], |n| n.notes.as_slice())
    }

    pub fn add_tag(&mut self, key: RecordKey, tag: &str) -> Result<()> {
        if !valid_tag(tag) {
            fail!("invalid tag {tag}");
        }
        self.tags.entry(key).or_default().insert(tag.to_string());
        Ok(())
    }

    pub fn remove_tag(&mut self, key: &RecordKey, tag: &str) -> Result<()> {
        let removed = self.tags.get_mut(key).is_some_and(|t| t.remove(tag));
        if !removed {
            fail!("{} {} has no tag {tag}", key.0, key.1);
        }
        Ok(())
    }

    /// A record's tags, in order, separated by spaces.
    pub fn tags_of(&self, kind: &str, id: &str) -> String {
        let key = (kind.to_string(), id.to_string());
        self.tags.get(&key).map(|t| t.iter().cloned().collect::<Vec<_>>().join(" ")).unwrap_or_default()
    }

    /// Every tag with how many records carry it.
    pub fn tag_counts(&self) -> BTreeMap<String, usize> {
        let mut m = BTreeMap::new();
        for t in self.tags.values().flatten() {
            *m.entry(t.clone()).or_insert(0) += 1;
        }
        m
    }

    /// The records carrying a tag, by kind then id.
    pub fn tagged(&self, tag: &str) -> Vec<RecordKey> {
        let mut v: Vec<RecordKey> = self.tags.iter().filter(|(_, t)| t.contains(tag)).map(|(k, _)| k.clone()).collect();
        v.sort_by_key(|(kind, id)| (KINDS.iter().position(|k| k == kind), id.clone()));
        v
    }

    /// Moves a record's notes and tags to another key (a merge or rename).
    pub fn move_annotations(&mut self, from: &RecordKey, to: &RecordKey) {
        if let Some(tags) = self.tags.remove(from) {
            self.tags.entry(to.clone()).or_default().extend(tags);
        }
        if let Some(old) = self.notes.remove(from) {
            let n = self.notes.entry(to.clone()).or_default();
            for mut note in old.notes {
                n.last_no += 1;
                note.no = n.last_no;
                n.notes.push(note);
            }
        }
    }

    /// `tags: a b` and `notes: N` lines for a record's `show`, when it has any.
    pub fn annotation_lines(&self, kind: &str, id: &str) -> Vec<String> {
        let mut out = Vec::new();
        let tags = self.tags_of(kind, id);
        if !tags.is_empty() {
            out.push(format!("tags: {tags}"));
        }
        let n = self.notes_of(&(kind.to_string(), id.to_string())).len();
        if n > 0 {
            out.push(format!("notes: {n}"));
        }
        out
    }
}
