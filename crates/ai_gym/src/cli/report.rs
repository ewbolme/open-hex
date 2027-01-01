//! The form of a report: its parts, and how they look as text and as Markdown.

use serde::Serialize;

use super::arguments::OutputFormat;

/// What stands in a table for a value that there is not.
pub(super) const NO_VALUE: &str = "-";

/// A report for a reader, in parts that text and Markdown both can show.
#[derive(Default)]
pub(super) struct Report {
    /// The parts in order.
    parts: Vec<Part>,
}

/// A part of a report.
enum Part {
    /// A title.
    Heading(String),
    /// A statement.
    Line(String),
    /// An item of a list.
    Item(String),
    /// Rows under named columns.
    Table(Table),
}

/// Rows under named columns.
struct Table {
    /// Names of the columns.
    columns: Vec<&'static str>,
    /// The cells of each row, one per column.
    rows: Vec<Vec<String>>,
}

/// Renders a result: `result` itself as JSON, and the report that `build_report` makes of it in the
/// other forms.
///
/// # Errors
///
/// Returns the error of a result that has no JSON form.
pub(super) fn render(
    format: OutputFormat,
    result: &impl Serialize,
    build_report: impl FnOnce() -> Report,
) -> serde_json::Result<String> {
    Ok(match format {
        OutputFormat::Json => serde_json::to_string(result)? + "\n",
        OutputFormat::Text => build_report().to_text(),
        OutputFormat::Markdown => build_report().to_markdown(),
    })
}

/// Keeps a part on one line, whatever a seat or a file put into it.
fn on_one_line(text: &str) -> String {
    text.replace(['\n', '\r'], " ")
}

impl Report {
    /// Adds a title.
    pub(super) fn heading(&mut self, text: impl AsRef<str>) {
        self.parts.push(Part::Heading(on_one_line(text.as_ref())));
    }

    /// Adds a statement.
    pub(super) fn line(&mut self, text: impl AsRef<str>) {
        self.parts.push(Part::Line(on_one_line(text.as_ref())));
    }

    /// Adds an item of a list.
    pub(super) fn item(&mut self, text: impl AsRef<str>) {
        self.parts.push(Part::Item(on_one_line(text.as_ref())));
    }

    /// Adds a list under a title, unless it has no item.
    pub(super) fn list(&mut self, heading: &str, items: impl IntoIterator<Item = String>) {
        let mut items = items.into_iter().peekable();
        if items.peek().is_some() {
            self.heading(heading);
            items.for_each(|item| self.item(item));
        }
    }

    /// Adds a table, unless it has no row.
    pub(super) fn table(&mut self, columns: Vec<&'static str>, rows: Vec<Vec<String>>) {
        if rows.is_empty() {
            return;
        }
        let rows = rows
            .iter()
            .map(|row| row.iter().map(|cell| on_one_line(cell)).collect())
            .collect();
        self.parts.push(Part::Table(Table { columns, rows }));
    }

    /// Shows the report as lines, with everything under a title or statement indented.
    fn to_text(&self) -> String {
        let mut text = String::new();
        for part in &self.parts {
            match part {
                Part::Heading(line) | Part::Line(line) => push_line(&mut text, line),
                Part::Item(item) => push_line(&mut text, &format!("  {item}")),
                Part::Table(table) => {
                    for line in table.text_lines() {
                        push_line(&mut text, &format!("  {line}"));
                    }
                }
            }
        }
        text
    }

    /// Shows the report as Markdown. An empty line stands between all parts but the items of one
    /// list.
    fn to_markdown(&self) -> String {
        let mut text = String::new();
        let mut is_in_list = false;
        for part in &self.parts {
            let is_item = matches!(part, Part::Item(_));
            if !(text.is_empty() || is_item && is_in_list) {
                text.push('\n');
            }
            is_in_list = is_item;
            match part {
                Part::Heading(line) => push_line(&mut text, &format!("## {line}")),
                Part::Line(line) => push_line(&mut text, line),
                Part::Item(item) => push_line(&mut text, &format!("- {item}")),
                Part::Table(table) => {
                    for line in table.markdown_lines() {
                        push_line(&mut text, &line);
                    }
                }
            }
        }
        text
    }
}

/// Adds `line` and its end to `text`.
fn push_line(text: &mut String, line: &str) {
    text.push_str(line);
    text.push('\n');
}

impl Table {
    /// Lays the table out in aligned columns; a column of numbers is aligned to the right.
    fn text_lines(&self) -> Vec<String> {
        let header: Vec<String> = self.columns.iter().map(|name| (*name).to_owned()).collect();
        let layout: Vec<(usize, bool)> = (0..self.columns.len())
            .map(|position| {
                let cells = || self.rows.iter().filter_map(move |row| row.get(position));
                let width = header
                    .get(position)
                    .into_iter()
                    .chain(cells())
                    .map(|cell| cell.chars().count())
                    .max();
                let is_numeric =
                    cells().all(|cell| cell == NO_VALUE || cell.parse::<i64>().is_ok());
                (width.unwrap_or_default(), is_numeric)
            })
            .collect();
        std::iter::once(&header)
            .chain(&self.rows)
            .map(|row| {
                let cells: Vec<String> = row
                    .iter()
                    .zip(&layout)
                    .map(|(cell, (width, is_numeric))| {
                        if *is_numeric {
                            format!("{cell:>width$}")
                        } else {
                            format!("{cell:<width$}")
                        }
                    })
                    .collect();
                cells.join("  ").trim_end().to_owned()
            })
            .collect()
    }

    /// Writes the table in Markdown.
    fn markdown_lines(&self) -> Vec<String> {
        let header = format!("| {} |", self.columns.join(" | "));
        let rule = format!("|{}", " :--- |".repeat(self.columns.len()));
        let rows = self.rows.iter().map(|row| {
            let cells: Vec<String> = row.iter().map(|cell| cell.replace('|', "\\|")).collect();
            format!("| {} |", cells.join(" | "))
        });
        [header, rule].into_iter().chain(rows).collect()
    }
}
