// Bismillah
//
// grid.rs - Ozden DB v0.4
// THE RULES OF THE GRID that every driver shares: the condition and the order of a page of rows, how a Save names a
// row in its errors, which cell can be changed and why a table is read only.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::{CellEdit, CellValue, ColumnDefinition, ColumnInfo, DbResult, PageRequest, TableInfo};
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};

pub(crate) const STOPPED_TEXT: &str = "The query was stopped.";

/// The queries that run now, by session or by the cancel key of a page, each with what stops it on the server (the
/// connection id of MySQL, the cancel token of PostgreSQL) and whether Stop has come for it. WHY the mark: a cancel
/// of the server that comes between two statements of a page (its rows, then their count) finds nothing running,
/// and the next statement would run to its end; a page asks check() before each of its statements
pub(crate) struct Running<T>(Mutex<HashMap<String, (T, bool)>>);

impl<T: Clone> Default for Running<T> {
    fn default() -> Self {
        Self(Mutex::new(HashMap::new()))
    }
}

impl<T: Clone> Running<T> {
    // WHY into_inner: a panic in another thread must not stop every later Stop
    fn map(&self) -> MutexGuard<'_, HashMap<String, (T, bool)>> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub(crate) fn start(&self, key: &str, stopper: T) {
        self.map().insert(key.to_string(), (stopper, false));
    }

    pub(crate) fn end(&self, key: &str) {
        self.map().remove(key);
    }

    /// Marks the query of key stopped; what stops it on the server (None: nothing runs under key)
    pub(crate) fn stop(&self, key: &str) -> Option<T> {
        let mut map = self.map();
        let (stopper, is_stopped) = map.get_mut(key)?;
        *is_stopped = true;
        Some(stopper.clone())
    }

    /// The error of a query whose Stop has come (Ok: none came, or nothing runs under key)
    pub(crate) fn check(&self, key: &str) -> DbResult<()> {
        match self.map().get(key) {
            Some((_, true)) => Err(STOPPED_TEXT.to_string()),
            _ => Ok(()),
        }
    }

    pub(crate) fn keys(&self) -> Vec<String> {
        self.map().keys().cloned().collect()
    }

    pub(crate) fn stoppers(&self) -> Vec<T> {
        self.map()
            .values()
            .map(|(stopper, _)| stopper.clone())
            .collect()
    }
}

// The bytes of a binary value the page shows (as hex)
const PREVIEW_BYTES: usize = 16;
// The letters of a value of a key an error shows (a long one is cut)
const SHOWN_LETTERS: usize = 40;

pub(crate) const NOT_ADDED_TEXT: &str = "A new row was not added. Nothing is saved.";
pub(crate) const NOT_ALONE_TEXT: &str =
    " It did not run, nor the statements after it: run it alone to be asked about it.";

/// Bytes that are not a text: their count and the hex of the first ones
pub(crate) fn binary_cell(bytes: &[u8]) -> CellValue {
    let hex: String = bytes
        .iter()
        .take(PREVIEW_BYTES)
        .map(|byte| format!("{byte:02X}"))
        .collect();
    CellValue::Binary {
        binary: bytes.len(),
        hex,
    }
}

// WHY the new lines: a "-- comment" at the end of the condition ends at its line, not at the end of the SELECT
pub(crate) fn make_where(filter: &str) -> String {
    if filter.trim().is_empty() {
        return String::new();
    }
    format!(" WHERE (\n{filter}\n)")
}

/// The column a page is ordered by: the one of the request, or "" when the table has it no more (a tab keeps the name
/// of a column that may be renamed or dropped since)
pub(crate) fn order_column<'a>(request: &'a PageRequest, info: &TableInfo) -> &'a str {
    let is_there = info
        .columns
        .iter()
        .any(|column| column.name == request.order_by);
    if is_there {
        &request.order_by
    } else {
        ""
    }
}

/// " ORDER BY ...": the column of the request (order_column), then the key. term: how the driver writes a column in
/// the order (its name; PostgreSQL the text of a type it can not order).
// WHY the key after a chosen column too: rows with the same value of it have no order of their own (MySQL and
// PostgreSQL do not keep one from page to page), so a row could be shown on two pages or on none
pub(crate) fn make_order(
    request: &PageRequest,
    info: &TableInfo,
    term: impl Fn(&ColumnInfo) -> String,
) -> String {
    let ordered = order_column(request, info);
    // WHY ascending when the column is gone: the order of a new tab, as the page shows it then (no arrow)
    let is_descending = request.descending && ordered == request.order_by;
    let direction = if is_descending { "DESC" } else { "ASC" };
    let mut names: Vec<&str> = Vec::new();
    if !ordered.is_empty() {
        names.push(ordered);
    }
    for name in &info.key {
        if !names.contains(&name.as_str()) {
            names.push(name);
        }
    }
    let parts: Vec<String> = names
        .iter()
        .filter_map(|name| info.columns.iter().find(|column| column.name == *name))
        .map(|column| format!("{} {direction}", term(column)))
        .collect();
    if parts.is_empty() {
        return String::new();
    }
    format!(" ORDER BY {}", parts.join(", "))
}

/// The SELECT of a page as a person reads it in the SQL tab (Open as SQL): every column, the condition as it was
/// written, the order of make_order (the key after the chosen column), the place of the page. target: the table as
/// the driver names it; term: as make_order. WHY a line each: a condition that ends with a -- comment ends its line
pub(crate) fn page_sql_text(
    request: &PageRequest,
    info: &TableInfo,
    target: &str,
    term: impl Fn(&ColumnInfo) -> String,
) -> String {
    let mut lines = vec!["SELECT *".to_string(), format!("FROM {target}")];
    let filter = request.filter.trim();
    if !filter.is_empty() {
        lines.push(format!("WHERE {filter}"));
    }
    let order = make_order(request, info, term);
    if !order.is_empty() {
        lines.push(order.trim_start().to_string());
    }
    let limit = request.limit.clamp(1, crate::PAGE_LIMIT_MAX);
    let place = match request.offset {
        0 => String::new(),
        offset => format!(" OFFSET {offset}"),
    };
    lines.push(format!("LIMIT {limit}{place}"));
    format!("{};", lines.join("\n"))
}

/// The count of the rows of the condition the page knows, when the rows read agree with it: no COUNT then. None: they
/// are counted (the first page, a new condition, or a page that shows rows were added or deleted since).
// WHY: COUNT(*) reads every row of the condition (seconds on a big table), and a page turn does not change it
pub(crate) fn known_total(request: &PageRequest, row_count: usize, limit: u64) -> Option<u64> {
    let total = request.known_total?;
    let row_count = row_count as u64;
    let end = request.offset + row_count;
    let agrees = if row_count < limit {
        end == total
    } else {
        end <= total
    };
    agrees.then_some(total)
}

/// "(filter) AND condition" of the rows whose column has the value (NULL: IS NULL). quote and row_filter: the ones of
/// the driver.
// WHY the condition of the person first: it is read as it was written, the new one after it
pub(crate) fn value_filter(
    filter: &str,
    column: &str,
    value: &CellValue,
    quote: fn(&str) -> String,
    row_filter: fn(&[String], &[CellValue]) -> DbResult<String>,
) -> DbResult<String> {
    let condition = match value {
        CellValue::Null => format!("{} IS NULL", quote(column)),
        _ => row_filter(&[column.to_string()], std::slice::from_ref(value))?,
    };
    let filter = filter.trim();
    if filter.is_empty() {
        return Ok(condition);
    }
    Ok(format!("({filter}) AND {condition}"))
}

/// The columns of a new table: none takes the name of its key, id, and no two have one name. WHY in any case:
/// MySQL and SQLite see Name and name as one column
pub(crate) fn check_new_columns(columns: &[ColumnDefinition], key: &str) -> DbResult<()> {
    let mut seen: Vec<String> = vec![key.to_lowercase()];
    for column in columns {
        let name = column.name.trim().to_lowercase();
        if name == key {
            return Err(format!(
                "The table has its key {key} already: give the column another name."
            ));
        }
        if seen.contains(&name) {
            return Err(format!("Two columns are named {}.", column.name.trim()));
        }
        seen.push(name);
    }
    Ok(())
}

pub(crate) fn row_gone_text(row: &str) -> String {
    format!(
        "The row {row} is not in the table any more (another session deleted it or changed its key). Nothing is \
         saved: show the rows again."
    )
}

/// The error of a changed row whose cells are not the ones the page read
pub(crate) fn changed_text(columns: &[String], row: &str) -> String {
    format!(
        "Another session changed {} of the row {row} after it was read. Nothing is saved: show the rows again to \
         see the value it has now, then change it again.",
        columns.join(", ")
    )
}

/// Ex: "id = 7", "order_id = 1, product_id = 4" (a long value cut)
pub(crate) fn describe_row(info: &TableInfo, key: &[Option<String>]) -> String {
    let parts: Vec<String> = info
        .key
        .iter()
        .zip(key)
        .map(|(name, value)| {
            let text = value.as_deref().unwrap_or("NULL");
            let shown: String = text.chars().take(SHOWN_LETTERS).collect();
            let cut = if shown.len() < text.len() { "…" } else { "" };
            format!("{name} = {shown}{cut}")
        })
        .collect();
    parts.join(", ")
}

pub(crate) fn check_editable(info: &TableInfo, edit: &CellEdit) -> DbResult<()> {
    let Some(column) = info
        .columns
        .iter()
        .find(|column| column.name == edit.column)
    else {
        return Err(format!("The table has no column \"{}\".", edit.column));
    };
    if column.kind == "binary" {
        return Err(format!(
            "\"{}\" holds bytes: it is not changed here.",
            column.name
        ));
    }
    if edit.value.is_none() && !column.is_nullable {
        return Err(format!("\"{}\" can not be NULL.", column.name));
    }
    Ok(())
}

pub(crate) fn read_only_reason(kind: &str, key: &[String], columns: &[ColumnInfo]) -> String {
    if kind == "view" {
        return "A view: its rows are changed in its tables.".to_string();
    }
    if key.is_empty() {
        return "The table has no primary key: a row can not be told apart from another."
            .to_string();
    }
    let has_binary_key = columns
        .iter()
        .any(|column| column.is_key && column.kind == "binary");
    if has_binary_key {
        return "The primary key holds bytes: the rows are not changed here.".to_string();
    }
    String::new()
}

#[cfg(test)]
mod running_tests {
    use super::*;

    #[test]
    fn a_stop_is_seen_by_the_next_statement_of_its_page() {
        let running: Running<u32> = Running::default();
        assert_eq!(running.stop("page-1"), None);
        running.start("page-1", 7);
        assert_eq!(running.check("page-1"), Ok(()));
        assert_eq!(running.stop("page-1"), Some(7));
        assert_eq!(running.check("page-1"), Err(STOPPED_TEXT.to_string()));
        assert_eq!(running.check("page-2"), Ok(()));
        running.end("page-1");
        assert_eq!(running.check("page-1"), Ok(()));
        running.start("page-1", 8);
        assert_eq!(running.check("page-1"), Ok(()));
        assert_eq!(running.stoppers(), vec![8]);
    }
}
