use crate::display::{Cell, Column, ColumnFormatter, DisplayOptions};
use crate::fs::entry::Entry;
use crate::theme::Theme;
use std::io::{self, Write};

pub struct LongView<'a> {
    entries: &'a [Entry],
    theme: &'a Theme,
    options: &'a DisplayOptions,
    columns: Vec<Column>,
    headers: bool,
    autohide_columns: bool,
}

impl<'a> LongView<'a> {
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
        let has_git = self.entries.iter().any(|e| e.git_status.is_some());
        let columns = active_columns(&self.columns, self.autohide_columns, has_git);

        let mut widths: Vec<usize> = columns.iter().map(|c| header_label(*c).len()).collect();
        let table: Vec<Vec<Cell>> = self
            .entries
            .iter()
            .map(|entry| {
                let row: Vec<Cell> = columns
                    .iter()
                    .map(|col| formatter.format_column(*col, entry))
                    .collect();
                for (width, cell) in widths.iter_mut().zip(&row) {
                    *width = (*width).max(cell.width);
                }
                row
            })
            .collect();

        if self.headers {
            let row: Vec<Cell> = columns
                .iter()
                .map(|col| header_cell(*col, self.theme, self.options.color))
                .collect();
            write_row(out, &columns, &row, &widths)?;
        }
        for row in &table {
            write_row(out, &columns, row, &widths)?;
        }
        Ok(())
    }
}

/// Columns left after autohide: only the git column can be empty for every entry.
pub(crate) fn active_columns(columns: &[Column], autohide: bool, has_git: bool) -> Vec<Column> {
    columns
        .iter()
        .copied()
        .filter(|c| !(autohide && *c == Column::Git && !has_git))
        .collect()
}

pub(crate) fn header_label(col: Column) -> &'static str {
    match col {
        Column::Git => "Git",
        Column::Permissions => "Mode",
        Column::Links => "Link",
        Column::Owner => "User",
        Column::Group => "Group",
        Column::Size => "Size",
        Column::Date => "Date",
        Column::Name => "Name",
    }
}

pub(crate) fn header_cell(col: Column, theme: &Theme, color: bool) -> Cell {
    let label = header_label(col);
    let content = if color {
        theme
            .colors
            .paint(crate::theme::colors::Role::Header, label)
            .to_string()
    } else {
        label.to_string()
    };
    Cell {
        content,
        width: label.len(),
    }
}

pub(crate) fn right_aligned(col: Column) -> bool {
    matches!(col, Column::Links | Column::Size)
}

/// Cells separated by one space; the last column is not padded, so lines have no trailing blanks.
fn write_row(
    out: &mut dyn Write,
    columns: &[Column],
    row: &[Cell],
    widths: &[usize],
) -> io::Result<()> {
    for (i, ((col, cell), width)) in columns.iter().zip(row).zip(widths).enumerate() {
        let pad = width.saturating_sub(cell.width);
        let is_last = i == columns.len() - 1;
        if right_aligned(*col) {
            write!(out, "{:pad$}{}", "", cell.content)?;
        } else {
            write!(out, "{}", cell.content)?;
            if !is_last {
                write!(out, "{:pad$}", "")?;
            }
        }
        if !is_last {
            write!(out, " ")?;
        }
    }
    writeln!(out)
}
