//! The command language: a table of commands, each with a usage line from
//! which the arity check is derived, and dispatch of script lines to them.

mod args;
mod audit;
mod basic;
mod bills;
mod bins;
mod budget;
mod calendar;
mod carrier;
mod category;
mod check;
mod config;
mod counts;
mod csv;
mod currency;
mod customer;
mod dashboard;
mod date;
mod discount;
mod documents;
mod errors;
mod find;
mod help;
mod invoice;
mod jobs;
mod json;
mod kits;
mod ledger;
mod lots;
mod notes;
mod notify;
mod order;
mod packing;
mod payment;
mod price;
mod product;
mod promo;
mod purchasing;
mod quotes;
mod records;
mod render;
mod reorder;
mod report;
mod reps;
mod returns;
mod routes;
mod search;
mod snapshots;
mod standing;
mod statement;
mod statements;
mod stock;
mod summarize;
mod tax;
mod transfers;
mod users;

use crate::domain::Depot;
use crate::error::{Error, Result};
pub use help::help;
pub use notify::dispatch as dispatch_events;
pub use render::notice as render_notice;
pub use standing::run_due as run_standing_orders;
pub use users::area as command_area;

/// Lines a command prints on success.
pub type Output = Vec<String>;

pub type Handler = fn(&mut Depot, &Args) -> Result<Output>;

/// What a command is given: the words after its name, and the raw text they
/// came from (for commands that parse expressions).
pub struct Args<'a> {
    pub words: &'a [String],
    pub raw: &'a str,
    /// Lines of data that followed the command, for commands that read them.
    pub data: &'a [String],
}

impl std::ops::Deref for Args<'_> {
    type Target = [String];
    fn deref(&self) -> &[String] {
        self.words
    }
}

pub struct Command {
    /// The command's name: one or two words (`version`, `product add`).
    pub name: &'static str,
    /// How it is written, e.g. `product add SKU NAME PRICE`. Words after the
    /// name are parameters: `[X]` is optional, `X...` takes one or more,
    /// `[X...]` takes any number.
    pub usage: &'static str,
    pub run: Handler,
    /// Whether the command changes anything (and so is audited).
    pub mutates: bool,
    /// If the command reads the lines after it, the line that ends them.
    pub data_end: Option<&'static str>,
}

impl Command {
    /// A command that changes something.
    pub fn change(name: &'static str, usage: &'static str, run: Handler) -> Self {
        Command { name, usage, run, mutates: true, data_end: None }
    }

    /// A command that only shows things.
    pub fn query(name: &'static str, usage: &'static str, run: Handler) -> Self {
        Command { name, usage, run, mutates: false, data_end: None }
    }

    /// This command reads the lines after it, up to a line that is just `end`
    /// (such as `.`).
    pub fn reading_data(mut self, end: &'static str) -> Self {
        self.data_end = Some(end);
        self
    }

    pub fn name_len(&self) -> usize {
        self.name.split(' ').count()
    }

    /// Checks the number of arguments against the usage line: at least the
    /// required parameters, and no more than all the optional ones (`[X]`,
    /// `[lot LOT [expires DATE]]`) as well, unless one ends `...`. Commands
    /// whose optional parts must come in groups check those themselves.
    /// A usage line may give alternatives separated by ` | `, each written
    /// in full; any of them will do.
    pub fn arity_ok(&self, n: usize) -> bool {
        self.usage.split(" | ").any(|alt| self.arity_fits(alt, n))
    }

    fn arity_fits(&self, usage: &str, n: usize) -> bool {
        let mut required = 0;
        let mut optional = 0;
        let mut depth = 0;
        for p in usage.split(' ').skip(self.name_len()) {
            if p.trim_end_matches(']').ends_with("...") {
                return n >= required;
            }
            let opens = p.matches('[').count();
            if depth + opens > 0 {
                optional += 1;
            } else {
                required += 1;
            }
            depth = depth + opens - p.matches(']').count();
        }
        n >= required && n <= required + optional
    }
}

/// Every command the program knows.
pub struct Registry {
    commands: Vec<Command>,
}

impl Default for Registry {
    fn default() -> Self {
        Self::new()
    }
}

impl Registry {
    pub fn new() -> Self {
        let mut commands = Vec::new();
        basic::register(&mut commands);
        audit::register(&mut commands);
        product::register(&mut commands);
        customer::register(&mut commands);
        stock::register(&mut commands);
        order::register(&mut commands);
        date::register(&mut commands);
        category::register(&mut commands);
        price::register(&mut commands);
        discount::register(&mut commands);
        tax::register(&mut commands);
        invoice::register(&mut commands);
        payment::register(&mut commands);
        report::register(&mut commands);
        returns::register(&mut commands);
        purchasing::register(&mut commands);
        ledger::register(&mut commands);
        statements::register(&mut commands);
        find::register(&mut commands);
        summarize::register(&mut commands);
        csv::register(&mut commands);
        json::register(&mut commands);
        documents::register(&mut commands);
        lots::register(&mut commands);
        kits::register(&mut commands);
        promo::register(&mut commands);
        carrier::register(&mut commands);
        calendar::register(&mut commands);
        routes::register(&mut commands);
        currency::register(&mut commands);
        users::register(&mut commands);
        config::register(&mut commands);
        notify::register(&mut commands);
        jobs::register(&mut commands);
        standing::register(&mut commands);
        reps::register(&mut commands);
        search::register(&mut commands);
        counts::register(&mut commands);
        bins::register(&mut commands);
        packing::register(&mut commands);
        reorder::register(&mut commands);
        snapshots::register(&mut commands);
        check::register(&mut commands);
        errors::register(&mut commands);
        statement::register(&mut commands);
        dashboard::register(&mut commands);
        budget::register(&mut commands);
        quotes::register(&mut commands);
        transfers::register(&mut commands);
        notes::register(&mut commands);
        bills::register(&mut commands);
        Registry { commands }
    }

    pub fn commands(&self) -> &[Command] {
        &self.commands
    }

    /// Whether a word is taken by a built-in command.
    pub fn is_builtin(&self, word: &str) -> bool {
        const RESERVED: [&str; 16] = [
            "let", "print", "undo", "redo", "if", "else", "end", "repeat", "while", "define", "macro", "login", "help",
            "begin", "commit", "rollback",
        ];
        RESERVED.contains(&word) || self.commands.iter().any(|c| c.name.split(' ').next() == Some(word))
    }

    /// If a line is a command that reads data lines after it, the line that
    /// ends them.
    pub fn data_end(&self, line: &str) -> Option<&'static str> {
        let words = crate::lexer::split_words(line).ok()?;
        if words.is_empty() {
            return None;
        }
        self.find(&words).ok()?.data_end
    }

    /// The command a line's words name: two-word names first, then one.
    pub fn find(&self, words: &[String]) -> Result<&Command> {
        if words.len() >= 2 {
            let two = format!("{} {}", words[0], words[1]);
            if let Some(c) = self.commands.iter().find(|c| c.name == two) {
                return Ok(c);
            }
        }
        if let Some(c) = self.commands.iter().find(|c| c.name == words[0]) {
            return Ok(c);
        }
        Err(Error::new(format!("unknown command {}", words[0])))
    }
}
