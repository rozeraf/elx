use crate::display::long::{active_columns, header_cell, header_label, right_aligned};
use crate::display::{Cell, Column, ColumnFormatter, DisplayOptions};
use crate::fs::entry::Entry;
use crate::theme::Theme;
use std::io::{self, Write};

pub const VERTICAL: &str = "\u{2502}"; // │
pub const BRANCH: &str = "\u{251c}"; // ├
pub const LAST_BRANCH: &str = "\u{2514}"; // └
pub const HORIZONTAL: &str = "\u{2500}"; // ─

pub struct TreeView<'a> {
    entries: &'a [Entry],
    theme: &'a Theme,
    options: &'a DisplayOptions,
    columns: Vec<Column>,
    headers: bool,
    autohide_columns: bool,
}

impl<'a> TreeView<'a> {
    pub fn new(
        entries: &'a [Entry],
        theme: &'a Theme,
        options: &'a DisplayOptions,
        columns: Vec<Column>,
        headers: bool,
        autohide_columns: bool,
    ) -> Self {
        Self {
            entries,
            theme,
            options,
            columns,
            headers,
            autohide_columns,
        }
    }

    pub fn render(&self, out: &mut dyn Write) -> io::Result<()> {
        let formatter = ColumnFormatter::new(self.theme, self.options);
        let columns: Vec<Column> = if self.options.long_view {
            active_columns(&self.columns, self.autohide_columns, any_git(self.entries))
                .into_iter()
                .filter(|c| *c != Column::Name)
                .collect()
        } else {
            Vec::new()
        };

        // Every cell is formatted once, in render order; the widths need all of them up front.
        let mut widths: Vec<usize> = columns.iter().map(|c| header_label(*c).len()).collect();
        let mut rows = Vec::new();
        collect_rows(self.entries, &formatter, &columns, &mut widths, &mut rows);

        if self.headers && !columns.is_empty() {
            let header: Vec<Cell> = columns
                .iter()
                .map(|col| header_cell(*col, self.theme, self.options.color))
                .collect();
            write_cells(out, &columns, &header, &widths)?;
            writeln!(out)?;
        }

        let mut rows = rows.into_iter();
        for (i, entry) in self.entries.iter().enumerate() {
            let is_last = i == self.entries.len() - 1;
            self.render_entry(
                out, entry, "", is_last, &formatter, &columns, &widths, &mut rows,
            )?;
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn render_entry(
        &self,
        out: &mut dyn Write,
        entry: &Entry,
        prefix: &str,
        is_last: bool,
        formatter: &ColumnFormatter,
        columns: &[Column],
        widths: &[usize],
        rows: &mut std::vec::IntoIter<Vec<Cell>>,
    ) -> io::Result<()> {
        if let Some(row) = rows.next() {
            write_cells(out, columns, &row, widths)?;
        }

        let branch = if is_last { LAST_BRANCH } else { BRANCH };
        let name = formatter.format_column(Column::Name, entry);
        let collapsed = match (entry.collapsed, self.options.color) {
            (None, _) => String::new(),
            (Some(count), false) => format!(" … {count}"),
            (Some(count), true) => format!(
                " {}",
                self.theme
                    .colors
                    .paint(crate::theme::colors::Role::Collapsed, format!("… {count}"))
            ),
        };
        writeln!(
            out,
            "{prefix}{branch}{HORIZONTAL}{HORIZONTAL} {}{collapsed}",
            name.content
        )?;

        if let Some(children) = &entry.children {
            let next_prefix = if is_last {
                format!("{prefix}    ")
            } else {
                format!("{prefix}{VERTICAL}   ")
            };
            for (i, child) in children.iter().enumerate() {
                let is_last_child = i == children.len() - 1;
                self.render_entry(
                    out,
                    child,
                    &next_prefix,
                    is_last_child,
                    formatter,
                    columns,
                    widths,
                    rows,
                )?;
            }
        }
        Ok(())
    }
}

fn any_git(entries: &[Entry]) -> bool {
    entries
        .iter()
        .any(|e| e.git_status.is_some() || e.children.as_deref().is_some_and(any_git))
}

/// Rows in depth-first order, the order `render_entry` consumes them.
fn collect_rows(
    entries: &[Entry],
    formatter: &ColumnFormatter,
    columns: &[Column],
    widths: &mut [usize],
    rows: &mut Vec<Vec<Cell>>,
) {
    if columns.is_empty() {
        return;
    }
    for entry in entries {
        let row: Vec<Cell> = columns
            .iter()
            .map(|col| formatter.format_column(*col, entry))
            .collect();
        for (width, cell) in widths.iter_mut().zip(&row) {
            *width = (*width).max(cell.width);
        }
        rows.push(row);
        if let Some(children) = &entry.children {
            collect_rows(children, formatter, columns, widths, rows);
        }
    }
}

/// Metadata columns in front of the tree branches, each followed by one space.
fn write_cells(
    out: &mut dyn Write,
    columns: &[Column],
    row: &[Cell],
    widths: &[usize],
) -> io::Result<()> {
    for ((col, cell), width) in columns.iter().zip(row).zip(widths) {
        let pad = width.saturating_sub(cell.width);
        if right_aligned(*col) {
            write!(out, "{:pad$}{} ", "", cell.content)?;
        } else {
            write!(out, "{} {:pad$}", cell.content, "")?;
        }
    }
    Ok(())
}
