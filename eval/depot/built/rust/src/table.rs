//! Tables: how every list the system prints is laid out.

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Right,
}

/// How tables are printed: as text, or as a command's `| csv`, `| count` or
/// `| first N` asks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    Text,
    Csv,
    Count,
    First(usize),
}

thread_local! {
    static MODE: std::cell::Cell<Mode> = const { std::cell::Cell::new(Mode::Text) };
}

/// Sets how tables are printed until it is set again.
pub fn set_mode(m: Mode) {
    MODE.with(|c| c.set(m));
}

fn mode() -> Mode {
    MODE.with(|c| c.get())
}

pub struct Table {
    headers: Vec<(String, Align)>,
    rows: Vec<Vec<String>>,
}

impl Table {
    /// Columns are given as (header, alignment). Headers are printed in capitals.
    pub fn new(columns: &[(&str, Align)]) -> Self {
        Table { headers: columns.iter().map(|(h, a)| (h.to_uppercase(), *a)).collect(), rows: Vec::new() }
    }

    pub fn row(&mut self, cells: Vec<String>) {
        debug_assert_eq!(cells.len(), self.headers.len());
        self.rows.push(cells);
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// The table as lines, the way the output mode says (see `set_mode`).
    pub fn render(&self) -> Vec<String> {
        match mode() {
            Mode::Text => self.render_text(&self.rows),
            Mode::First(n) => self.render_text(&self.rows[..n.min(self.rows.len())]),
            Mode::Count => vec![self.rows.len().to_string()],
            Mode::Csv => {
                let header: Vec<String> =
                    self.headers.iter().map(|(h, _)| h.to_lowercase().replace(' ', "_")).collect();
                let mut out = vec![crate::csv::format_line(&header)];
                out.extend(self.rows.iter().map(|r| crate::csv::format_line(r)));
                out
            }
        }
    }

    fn render_text(&self, rows: &[Vec<String>]) -> Vec<String> {
        if rows.is_empty() {
            return vec!["(none)".to_string()];
        }
        let widths: Vec<usize> = (0..self.headers.len())
            .map(|i| {
                let h = self.headers[i].0.chars().count();
                rows.iter().map(|r| r[i].chars().count()).max().unwrap_or(0).max(h)
            })
            .collect();
        let mut out = Vec::with_capacity(rows.len() + 2);
        let header: Vec<String> = self.headers.iter().map(|(h, _)| h.clone()).collect();
        out.push(self.line(&header, &widths));
        let dashes: Vec<String> = widths.iter().map(|w| "-".repeat(*w)).collect();
        out.push(self.line(&dashes, &widths));
        for r in rows {
            out.push(self.line(r, &widths));
        }
        out
    }

    fn line(&self, cells: &[String], widths: &[usize]) -> String {
        let parts: Vec<String> = cells
            .iter()
            .zip(widths)
            .zip(&self.headers)
            .map(|((c, w), (_, a))| match a {
                Align::Left => format!("{c:<w$}"),
                Align::Right => format!("{c:>w$}"),
            })
            .collect();
        parts.join("  ").trim_end().to_string()
    }
}
