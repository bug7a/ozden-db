// Bismillah
//
// grid.rs - Ozden DB v0.4
// THE RULES OF THE GRID that every driver shares: the condition and the order of a page of rows, how a Save names a
// row in its errors and shows what it runs, which cell can be changed and why a table is read only.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::conditions::add_condition;
use crate::written::{ColumnRule, Keeper};
use crate::{
    CellEdit, CellRequest, CellValue, ColumnDefinition, ColumnInfo, ColumnValues, DbResult,
    PageRequest, TableInfo, ValuesRequest,
};
use futures::future::join_all;
use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

pub(crate) const STOPPED_TEXT: &str = "The query was stopped.";
// The start of a value an error shows
const EXAMPLE_MAX_CHARS: usize = 40;

/// The time between two cancels of one Stop, and how many are sent at most
const CANCEL_PAUSE: Duration = Duration::from_millis(100);
const CANCEL_TRIES: usize = 30;
/// How long the end of a connection waits for the queries that wait for a lock of another one before it cancels that one
/// anyway (the end of the app gives its servers 3 s), and how often it looks
const WAITERS_LIMIT: Duration = Duration::from_secs(1);
const WAITERS_LOOK: Duration = Duration::from_millis(20);
/// How long the end of a connection waits for the server to say which of its queries waits for a lock of another one
/// (then they are cancelled all at once). WHY 1.5 s: the question of a server far away takes a login and a query (about
/// 7 times the way there, 1.3 s with 200 ms a round trip), and the KILLs after it must still reach the server in the 3 s
/// the end of the app gives
pub(crate) const WAITS_ASK_LIMIT: Duration = Duration::from_millis(1500);

/// The queries that run now, by session or by the cancel key of a page, each with what stops it on the server (the
/// connection id of MySQL, the cancel token of PostgreSQL) and whether Stop has come for it. WHY the mark: a cancel
/// of the server that comes between two statements (the rows of a page and their count, the plan of an UPDATE and
/// the UPDATE) finds nothing running, and the next statement would run to its end; check() is asked before each one
pub(crate) struct Running<T>(Mutex<HashMap<String, RunningQuery<T>>>);

struct RunningQuery<T> {
    /// None: its connection is not open yet (wait())
    stopper: Option<T>,
    is_stopped: bool,
}

impl<T: Clone> Default for Running<T> {
    fn default() -> Self {
        Self(Mutex::new(HashMap::new()))
    }
}

impl<T: Clone> Running<T> {
    // WHY into_inner: a panic in another thread must not stop every later Stop
    fn map(&self) -> MutexGuard<'_, HashMap<String, RunningQuery<T>>> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// A run whose connection is not open yet. WHY it is here already: a lost connection takes seconds to open again,
    /// and the run must not go on after a Stop that comes then
    pub(crate) fn wait(&self, key: &str) {
        let waiting = RunningQuery {
            stopper: None,
            is_stopped: false,
        };
        self.map().insert(key.to_string(), waiting);
    }

    /// The query of key runs, or may from now on; a Stop that came since its wait() stays
    pub(crate) fn start(&self, key: &str, stopper: T) {
        let mut map = self.map();
        let is_stopped = map
            .get(key)
            .is_some_and(|query| query.stopper.is_none() && query.is_stopped);
        let started = RunningQuery {
            stopper: Some(stopper),
            is_stopped,
        };
        map.insert(key.to_string(), started);
    }

    pub(crate) fn end(&self, key: &str) {
        self.map().remove(key);
    }

    /// Marks the query of key stopped; what stops it on the server (Some(None): it has no connection yet, the mark is
    /// enough). None: nothing runs under key
    pub(crate) fn stop(&self, key: &str) -> Option<Option<T>> {
        let mut map = self.map();
        let query = map.get_mut(key)?;
        query.is_stopped = true;
        Some(query.stopper.clone())
    }

    /// The error of a query whose Stop has come (Ok: none came, or nothing runs under key)
    pub(crate) fn check(&self, key: &str) -> DbResult<()> {
        match self.map().get(key) {
            Some(query) if query.is_stopped => Err(STOPPED_TEXT.to_string()),
            _ => Ok(()),
        }
    }

    /// After a cancel was sent: waits, then true when the query is still there and the cancel goes out again. WHY: one
    /// that comes between check() and the start of the next statement on the server is lost, and that statement would
    /// run to its end. sent: the cancels so far
    pub(crate) async fn must_cancel_again(&self, key: &str, sent: usize) -> bool {
        if sent >= CANCEL_TRIES {
            return false;
        }
        tokio::time::sleep(CANCEL_PAUSE).await;
        self.check(key).is_err()
    }

    /// The queries that run on the server now, with what stops each
    pub(crate) fn stoppers(&self) -> Vec<(String, T)> {
        let map = self.map();
        let running = map
            .iter()
            .filter_map(|(key, query)| Some((key.clone(), query.stopper.clone()?)));
        running.collect()
    }

    /// The cancels of a connection that closes, after stop_all(): a query is cancelled when the ones that wait for a lock
    /// it holds have ended (WAITERS_LIMIT at most). waits: (the key that waits, the key it waits for). WHY: the cancel of
    /// the holder frees the lock, and a statement that waited for it runs to its end (a DELETE saved by itself) before
    /// its own cancel lands
    pub(crate) async fn cancel_all<'a, F: Future>(
        &self,
        keys: &'a [String],
        waits: &[(String, String)],
        cancel: impl Fn(&'a str) -> F,
    ) {
        let cancels = keys.iter().map(|key| {
            let waiters: Vec<&str> = waits
                .iter()
                .filter(|(_, holder)| holder == key)
                .map(|(waiter, _)| waiter.as_str())
                .collect();
            let cancelled = cancel(key);
            async move {
                self.until_ended(&waiters).await;
                cancelled.await;
            }
        });
        join_all(cancels).await;
    }

    async fn until_ended(&self, keys: &[&str]) {
        let started = Instant::now();
        while keys.iter().any(|key| self.check(key).is_err()) && started.elapsed() < WAITERS_LIMIT {
            tokio::time::sleep(WAITERS_LOOK).await;
        }
    }

    /// Marks every query stopped (its connection closes); their keys, for their cancels. WHY all before the first
    /// cancel: a cancel that frees a lock, or one that waits, lets another script go on to its next statements
    pub(crate) fn stop_all(&self) -> Vec<String> {
        let mut map = self.map();
        for query in map.values_mut() {
            query.is_stopped = true;
        }
        map.keys().cloned().collect()
    }
}

/// The waits for a lock the server gave, (the id that waits, the id it waits for), as the keys of the running queries
/// with those ids (keys); a wait of a connection of another is left out, and one of a query for itself (its cancel would
/// wait for its own end)
pub(crate) fn waits_of<Id: Eq + std::hash::Hash>(
    keys: &HashMap<Id, String>,
    ids: impl IntoIterator<Item = (Id, Id)>,
) -> Vec<(String, String)> {
    let keys_of =
        |(waiter, holder): (Id, Id)| Some((keys.get(&waiter)?.clone(), keys.get(&holder)?.clone()));
    let waits = ids.into_iter().filter_map(keys_of);
    waits.filter(|(waiter, holder)| waiter != holder).collect()
}

/// The key an export of a session runs under. WHY not the key of the session: a tab that closes stops its run, and
/// its export goes on to its end (the end of the connection stops both)
pub(crate) fn export_key(session: &str) -> String {
    format!("{session} export")
}

pub(crate) const EXPORT_IN_TRANSACTION_TEXT: &str =
    "The tab has a transaction open: commit it or roll it back first. An export reads the rows again in a transaction \
     of its own that can not change data.";
pub(crate) const EXPORT_LOST_TEXT: &str =
    "The connection of this tab was lost: run the query again, then export its rows.";

// The bytes of a binary value the page shows (as hex)
pub(crate) const PREVIEW_BYTES: usize = 16;
// The letters of a value of a key an error shows (a long one is cut)
const SHOWN_LETTERS: usize = 40;

pub(crate) const NOT_ADDED_TEXT: &str = "A new row was not added. Nothing is saved.";
pub(crate) const NOT_ALONE_TEXT: &str =
    " It did not run, nor the statements after it: run it alone to be asked about it.";

/// Bytes that are not a text: their count and the hex of the first ones
pub(crate) fn binary_cell(bytes: &[u8]) -> CellValue {
    let hex = hex_of(&bytes[..bytes.len().min(PREVIEW_BYTES)]);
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

/// A cell of bytes of a page: their count and their first bytes, as the server cut them (None: NULL)
pub(crate) fn cut_cell(first: Option<&[u8]>, count: Option<usize>) -> CellValue {
    match (first, count) {
        (Some(first), Some(binary)) => CellValue::Binary {
            binary,
            hex: hex_of(&first[..first.len().min(PREVIEW_BYTES)]),
        },
        _ => CellValue::Null,
    }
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
/// the order (its name; PostgreSQL the text of a type it can not order). ties: the terms that take the place of the key
/// in a page of a table with no key (read_ties of the driver; none for an export: its rows are read in one go).
// WHY the key after a chosen column too: rows with the same value of it have no order of their own (MySQL and
// PostgreSQL do not keep one from page to page), so a row could be shown on two pages or on none
pub(crate) fn make_order(
    request: &PageRequest,
    info: &TableInfo,
    term: impl Fn(&ColumnInfo) -> String,
    ties: &[String],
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
        .chain(ties.iter().cloned())
        .collect();
    if parts.is_empty() {
        return String::new();
    }
    format!(" ORDER BY {}", parts.join(", "))
}

/// The SELECT of a page as a person reads it in the SQL tab (Open as SQL): every column, the condition as it was
/// written, the order of make_order (the key after the chosen column), the place of the page. target: the table as
/// the driver names it; term, ties: as make_order. WHY a line each: a condition that ends with a -- comment ends its line
pub(crate) fn page_sql_text(
    request: &PageRequest,
    info: &TableInfo,
    target: &str,
    term: impl Fn(&ColumnInfo) -> String,
    ties: &[String],
) -> String {
    let mut lines = vec!["SELECT *".to_string(), format!("FROM {target}")];
    let filter = request.filter.trim();
    if !filter.is_empty() {
        lines.push(format!("WHERE {filter}"));
    }
    let order = make_order(request, info, term, ties);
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
    let row_count = row_count as u64;
    if request.skip_count {
        return Some(request.offset + row_count);
    }
    let total = request.known_total?;
    let end = request.offset + row_count;
    let agrees = if row_count < limit {
        end == total
    } else {
        end <= total
    };
    agrees.then_some(total)
}

/// The condition of the rows whose columns hold a text (a part of the value of one of them, the case not counted where
/// the server can): the list of a foreign key finds the row a person names. term: a column as a text (Ex: CAST(`name`
/// AS CHAR)), like: LIKE or ILIKE, literal: a text as the driver writes it. "": no text, every row.
// WHY an escape of its own: a % or a _ of the text is a letter, not a wildcard of LIKE
pub(crate) fn search_filter(
    columns: &[String],
    text: &str,
    term: impl Fn(&str) -> String,
    like: &str,
    literal: impl Fn(&CellValue) -> DbResult<String>,
) -> DbResult<String> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(String::new());
    }
    if columns.is_empty() {
        return Err("A search needs a column to look in.".to_string());
    }
    let escaped = text
        .replace('!', "!!")
        .replace('%', "!%")
        .replace('_', "!_");
    let pattern = literal(&CellValue::Text(format!("%{escaped}%")))?;
    let parts: Vec<String> = columns
        .iter()
        .map(|column| format!("{} {like} {pattern} ESCAPE '!'", term(column)))
        .collect();
    Ok(parts.join(" OR "))
}

/// "filter AND condition" of the rows whose column has the value (NULL: IS NULL); filter as it is when it has the
/// condition already. has_value (the condition of a value that is not NULL) and without_comments (the condition without
/// its line comments): the ones of the driver.
// WHY the condition of the person first: it is read as it was written, the new one after it
pub(crate) fn value_filter(
    filter: &str,
    quoted_column: &str,
    value: &CellValue,
    has_value: impl FnOnce() -> DbResult<String>,
    without_comments: fn(&str) -> String,
) -> DbResult<String> {
    let condition = match value {
        CellValue::Null => format!("{quoted_column} IS NULL"),
        _ => has_value()?,
    };
    // WHY: a comment at the end of the condition would swallow " AND ...", and a new line can not end it (the field of
    // the condition is one line)
    Ok(add_condition(&without_comments(filter), &condition))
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

/// The column whose values a list offers (not one of bytes or of JSON: they are only asked for NULL)
pub(crate) fn listed_column<'a>(
    info: &'a TableInfo,
    request: &ValuesRequest,
) -> DbResult<&'a ColumnInfo> {
    let column = info
        .columns
        .iter()
        .find(|column| column.name == request.column)
        .ok_or_else(|| format!("The table has no column \"{}\".", request.column))?;
    if matches!(column.kind.as_str(), "binary" | "json") {
        return Err(format!("The values of \"{}\" are not listed.", column.name));
    }
    Ok(column)
}

/// The values of a column, each once, in their order, one more than asked (has_more). term: the column as its value is
/// read; search: the condition of search_filter ("": none)
pub(crate) fn values_sql(
    term: &str,
    target: &str,
    search: &str,
    request: &ValuesRequest,
) -> String {
    let and_search = match search {
        "" => String::new(),
        _ => format!(" AND ({search})"),
    };
    let limit = request.limit.clamp(1, crate::PAGE_LIMIT_MAX) + 1;
    let rows = format!("{target} WHERE {term} IS NOT NULL{and_search}");
    format!("SELECT DISTINCT {term} FROM {rows} ORDER BY 1 LIMIT {limit}")
}

/// The values of values_sql as the page gets them. WHY no bytes: they are no text a condition can ask for (a text of
/// SQLite that is not UTF-8). WHY each text once: a column of SQLite without a type may hold 5 and '5', and a condition asks
/// for both
pub(crate) fn column_values_of(cells: Vec<CellValue>, request: &ValuesRequest) -> ColumnValues {
    let limit = request.limit.clamp(1, crate::PAGE_LIMIT_MAX) as usize;
    let has_more = cells.len() > limit;
    let mut seen = HashSet::new();
    let values = cells
        .into_iter()
        .take(limit)
        .filter_map(|cell| match cell {
            CellValue::Text(text) => seen.insert(text.clone()).then_some(text),
            _ => None,
        })
        .collect();
    ColumnValues { values, has_more }
}

pub(crate) fn row_gone_text(row: &str) -> String {
    format!(
        "The row {row} is not in the table any more (another session deleted it or changed its key). Nothing is \
         saved: show the rows again."
    )
}

/// The error of a deleted row whose cells are not the ones the page read
pub(crate) fn deleted_changed_text(row: &str) -> String {
    format!(
        "Another session changed the row {row} after it was read, and a delete would take that change with it. Nothing \
         is saved: show the rows again to see its values, then delete it again."
    )
}

/// The start of the error the page reads the rows again after: a table that can not take changes back holds a part of
/// the Save (ui/table-tab.js)
pub(crate) const SAVE_PART_WRITTEN: &str = "SAVE_PART_WRITTEN ";

/// The error of a changed row whose cells are not the ones the page read
pub(crate) fn changed_text(columns: &[String], row: &str) -> String {
    format!(
        "Another session changed {} of the row {row} after it was read. Nothing is saved: show the rows again to \
         see the value it has now, then change it again.",
        columns.join(", ")
    )
}

/// Ex: "id = 7", "order_id = 1, product_id = 4" (a long value cut)
/// The error of a new type that would change values of a column: their count and one of them
pub(crate) fn changed_values_text(
    type_name: &str,
    column: &str,
    count: u64,
    value: &str,
) -> String {
    let start: String = value.chars().take(EXAMPLE_MAX_CHARS).collect();
    format!(
        "As {type_name} the values of \"{column}\" would change ({count} of them, Ex: \"{start}\"). Nothing is \
         changed: choose a type that keeps them, or write the change in the SQL tab."
    )
}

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

/// Refuses a cell its column does not take, or would keep as another value (written.rs)
pub(crate) fn check_editable(info: &TableInfo, edit: &CellEdit, keeper: Keeper) -> DbResult<()> {
    let Some(column) = info
        .columns
        .iter()
        .find(|column| column.name == edit.column)
    else {
        return Err(format!("The table has no column \"{}\".", edit.column));
    };
    if edit.file.is_some() && edit.bytes.is_none() {
        return Err(FILE_GONE_TEXT.to_string());
    }
    if edit.bytes.is_some() && !takes_file(column) {
        return Err(format!(
            "\"{}\" does not hold bytes: a file is written only into a column of bytes.",
            column.name
        ));
    }
    let is_text_into_bytes = edit.bytes.is_none() && edit.value.is_some();
    if column.kind == "binary" && is_text_into_bytes {
        return Err(format!(
            "\"{}\" holds bytes: a file is written into it, not a text.",
            column.name
        ));
    }
    if edit.value.is_none() && edit.bytes.is_none() && !column.is_nullable {
        return Err(format!("\"{}\" can not be NULL.", column.name));
    }
    let Some(rule) = ColumnRule::of(column, keeper) else {
        return Ok(());
    };
    match (&edit.bytes, &edit.value) {
        (Some(bytes), _) => rule.check_bytes(bytes),
        // WHY not a text of SQLite: it is bound as the text it is (a copied '1e400')
        (None, Some(text)) if !edit.is_text => rule.check(text),
        _ => Ok(()),
    }
}

/// The SELECT of the whole value of a cell, after a check of the request: the table finds its rows by a key and has
/// the column. quote: a name as the driver quotes it; key_part: the WHERE of the row in the words of the driver.
pub(crate) fn cell_sql(
    info: &TableInfo,
    cell: &CellRequest,
    table_name: &str,
    quote: impl Fn(&str) -> String,
    key_part: impl FnOnce() -> String,
) -> DbResult<String> {
    let has_key = !info.key.is_empty() && cell.key.len() == info.key.len();
    if !has_key || cell.key.iter().any(Option::is_none) {
        return Err("The row of the cell has no key: its value is not read.".to_string());
    }
    let Some(column) = info
        .columns
        .iter()
        .find(|column| column.name == cell.column)
    else {
        return Err(format!("The table has no column \"{}\".", cell.column));
    };
    Ok(format!(
        "SELECT {} FROM {table_name} WHERE {} LIMIT 2",
        quote(&column.name),
        key_part()
    ))
}

/// The bytes of the one row a cell_sql found, when they are still the ones the page read
pub(crate) fn checked_cell(
    info: &TableInfo,
    cell: &CellRequest,
    rows: Vec<Option<Vec<u8>>>,
) -> DbResult<Vec<u8>> {
    let row = describe_row(info, &cell.key);
    if rows.len() > 1 {
        return Err(format!(
            "More than one row has the key {row}: the value is not read."
        ));
    }
    let Some(found) = rows.into_iter().next() else {
        return Err(format!(
            "The row {row} is not in the table any more: show the rows again."
        ));
    };
    let first = cell.bytes_start.first_bytes()?;
    let is_same = found.as_ref().is_some_and(|bytes| {
        bytes.len() as u64 == cell.bytes_start.binary && bytes.starts_with(&first)
    });
    match found {
        Some(bytes) if is_same => Ok(bytes),
        _ => Err(format!(
            "Another session changed {} of the row {row}: show the rows again.",
            cell.column
        )),
    }
}

/// The error of a Save whose file the app keeps no more (the app was opened again, or many files were chosen since)
pub const FILE_GONE_TEXT: &str =
    "A file chosen for a cell is no longer kept by the app: choose it again. Nothing is saved.";

/// Types of the kind "binary" that are not plain bytes: a bit field, a shape of MySQL
const NOT_FILE_TYPES: &[&str] = &[
    "bit",
    "geometry",
    "point",
    "linestring",
    "polygon",
    "multipoint",
    "multilinestring",
    "multipolygon",
    "geometrycollection",
    "geomcollection",
];

/// true: a file can be written into the column (BLOB, BINARY, VARBINARY, bytea)
pub fn takes_file(column: &ColumnInfo) -> bool {
    let type_name = column.type_name.to_lowercase();
    let base_type = type_name.split(['(', ' ']).next().unwrap_or_default();
    column.kind == "binary" && !NOT_FILE_TYPES.contains(&base_type)
}

/// The most bytes of a file Show SQL writes out: the rest is told by its size
const SHOWN_BYTES: usize = 32;

/// bytes in hex, two capital letters a byte
pub fn hex_of(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02X}")).collect()
}

/// A value of bytes as Show SQL writes it: all of it when it is short, else its first bytes and its size (a file of
/// megabytes would be a text of more megabytes). literal makes the literal of a hex.
pub(crate) fn shown_bytes(bytes: &[u8], literal: impl Fn(&str) -> String) -> String {
    if bytes.len() <= SHOWN_BYTES {
        return literal(&hex_of(bytes));
    }
    format!(
        "{} /* the first {SHOWN_BYTES} of {} bytes */",
        literal(&hex_of(&bytes[..SHOWN_BYTES])),
        bytes.len()
    )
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

// The top of what a Save runs, as the page shows it before it is saved
const SAVE_SQL_NOTE: &str = "What Save runs. Each statement must change exactly one row, or nothing is written. \
     The values go to the server apart from the statements (as parameters): here they are written in, to be read.";
/// The longest line of a comment of that text. WHY: the window of Show SQL does not wrap its lines (code), so a
/// longer one would be read only with a scroll to the side
const COMMENT_WIDTH: usize = 72;

/// text as lines of an SQL comment ("-- ..."), each at most COMMENT_WIDTH letters (a longer word stays whole)
fn comment_lines(text: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::from("--");
    for word in text.split_whitespace() {
        let is_full =
            line.len() > 2 && line.chars().count() + 1 + word.chars().count() > COMMENT_WIDTH;
        if is_full {
            lines.push(std::mem::replace(&mut line, String::from("--")));
        }
        line.push(' ');
        line.push_str(word);
    }
    if line.len() > 2 {
        lines.push(line);
    }
    lines
}

/// A statement of a Save with its values written in place of its marks, to be read (Save sends the values apart).
/// The marks: "?" one after the other (MySQL, SQLite) or "$1", "$2"... (PostgreSQL). A name in name_quote and a text
/// in '...' are copied as they are: a "?" or a "$1" in them is not a mark.
pub(crate) fn fill_marks(sql: &str, name_quote: char, literals: &[String]) -> String {
    let mut out = String::with_capacity(sql.len());
    let mut letters = sql.chars().peekable();
    let mut next_mark = 0;
    let mut open_quote: Option<char> = None;
    while let Some(letter) = letters.next() {
        out.push(letter);
        if let Some(quote) = open_quote {
            // a quote written twice stays in the name or the text
            if letter == quote && letters.next_if_eq(&quote).is_some() {
                out.push(quote);
            } else if letter == quote {
                open_quote = None;
            }
            continue;
        }
        if letter == name_quote || letter == '\'' {
            open_quote = Some(letter);
            continue;
        }
        let place: usize = match letter {
            '?' => {
                next_mark += 1;
                next_mark
            }
            '$' => {
                let mut digits = String::new();
                while let Some(digit) = letters.next_if(char::is_ascii_digit) {
                    digits.push(digit);
                }
                if digits.is_empty() {
                    continue;
                }
                digits.parse().unwrap_or(0)
            }
            _ => continue,
        };
        out.pop();
        match literals.get(place.wrapping_sub(1)) {
            Some(literal) => out.push_str(literal),
            None => out.push(letter),
        }
    }
    out
}

/// What a Save runs, as a text for the person: begin (the statements that open its transaction), its statements
/// with their values written in (fill_marks), then COMMIT. note: a line about this table ("": none).
pub(crate) fn save_sql_text(begin: &[String], statements: &[String], note: &str) -> String {
    let mut lines = comment_lines(SAVE_SQL_NOTE);
    lines.extend(comment_lines(note));
    lines.push(String::new());
    lines.extend(begin.iter().map(|statement| format!("{statement};")));
    lines.extend(statements.iter().map(|statement| format!("{statement};")));
    lines.push("COMMIT;".to_string());
    lines.join("\n")
}

#[cfg(test)]
mod save_sql_tests {
    use super::*;

    #[test]
    fn the_values_go_in_place_of_the_marks_and_not_into_names() {
        let literals = vec!["'Elif R.'".to_string(), "'2'".to_string()];
        assert_eq!(
            fill_marks(
                "UPDATE `a?b` SET `x` = ? WHERE `id` = ? LIMIT 1",
                '`',
                &literals
            ),
            "UPDATE `a?b` SET `x` = 'Elif R.' WHERE `id` = '2' LIMIT 1"
        );
        assert_eq!(
            fill_marks(
                "UPDATE \"t\"\"$1\" SET \"x\" = $1 WHERE \"id\" = $2",
                '"',
                &literals
            ),
            "UPDATE \"t\"\"$1\" SET \"x\" = 'Elif R.' WHERE \"id\" = '2'"
        );
        // the tenth mark is not the first one followed by a 0
        let many: Vec<String> = (1..=10).map(|number| number.to_string()).collect();
        assert_eq!(fill_marks("$1, $10", '"', &many), "1, 10");
        // a mark with no value stays as it is (the text is only read: a fault is seen, not hidden)
        assert_eq!(fill_marks("? ?", '`', &literals[..1]), "'Elif R.' ?");
    }

    #[test]
    fn the_text_of_a_save_holds_its_transaction() {
        let text = save_sql_text(
            &["BEGIN".to_string()],
            &["DELETE FROM t WHERE id = 1".to_string()],
            "",
        );
        assert!(text
            .starts_with("-- What Save runs. Each statement must change exactly one row, or\n-- "));
        assert!(text.ends_with("\n\nBEGIN;\nDELETE FROM t WHERE id = 1;\nCOMMIT;"));
        let longest = text
            .lines()
            .map(|line| line.chars().count())
            .max()
            .unwrap_or(0);
        assert!(longest <= COMMENT_WIDTH, "{text}");
    }

    #[test]
    fn a_comment_is_cut_between_its_words() {
        assert_eq!(comment_lines(""), Vec::<String>::new());
        assert_eq!(comment_lines("one  two"), vec!["-- one two"]);
        let word = "x".repeat(COMMENT_WIDTH + 5);
        assert_eq!(
            comment_lines(&format!("a {word} b")),
            vec!["-- a".to_string(), format!("-- {word}"), "-- b".to_string()]
        );
    }
}

#[cfg(test)]
mod running_tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    #[tokio::test]
    async fn a_query_is_cancelled_after_the_one_that_waits_for_its_lock_has_ended() {
        let running: Running<u32> = Running::default();
        running.start("holder", 1);
        running.start("waiter", 2);
        running.stop_all();
        let keys = ["holder".to_string(), "waiter".to_string()];
        let waits = [("waiter".to_string(), "holder".to_string())];
        let waiter_had_ended = AtomicBool::new(false);
        let cancel = |key: &str| {
            let (key, running, waiter_had_ended) = (key.to_string(), &running, &waiter_had_ended);
            async move {
                if key == "holder" {
                    waiter_had_ended.store(running.check("waiter").is_ok(), Ordering::Relaxed);
                    return;
                }
                // (the run of the waiter ends a while after its cancel)
                tokio::time::sleep(Duration::from_millis(50)).await;
                running.end("waiter");
            }
        };
        running.cancel_all(&keys, &waits, cancel).await;
        assert!(waiter_had_ended.load(Ordering::Relaxed));
    }

    #[test]
    fn a_stop_is_seen_by_the_next_statement_of_its_page() {
        let running: Running<u32> = Running::default();
        assert_eq!(running.stop("page-1"), None);
        running.start("page-1", 7);
        assert_eq!(running.check("page-1"), Ok(()));
        assert_eq!(running.stop("page-1"), Some(Some(7)));
        assert_eq!(running.check("page-1"), Err(STOPPED_TEXT.to_string()));
        assert_eq!(running.check("page-2"), Ok(()));
        running.end("page-1");
        assert_eq!(running.check("page-1"), Ok(()));
        running.start("page-1", 8);
        assert_eq!(running.check("page-1"), Ok(()));
    }

    #[test]
    fn every_query_is_stopped_before_the_first_cancel() {
        let running: Running<u32> = Running::default();
        running.start("tab-1", 7);
        running.wait("tab-2");
        let mut stopped = running.stop_all();
        stopped.sort();
        assert_eq!(stopped, ["tab-1", "tab-2"]);
        assert_eq!(running.check("tab-1"), Err(STOPPED_TEXT.to_string()));
        assert_eq!(running.check("tab-2"), Err(STOPPED_TEXT.to_string()));
        running.start("tab-2", 8);
        assert_eq!(running.check("tab-2"), Err(STOPPED_TEXT.to_string()));
    }

    #[test]
    fn a_stop_that_comes_before_the_connection_is_open_stays() {
        let running: Running<u32> = Running::default();
        running.wait("tab-1");
        assert_eq!(running.check("tab-1"), Ok(()));
        assert_eq!(
            running.stop("tab-1"),
            Some(None),
            "nothing on the server yet"
        );
        running.start("tab-1", 7);
        assert_eq!(running.check("tab-1"), Err(STOPPED_TEXT.to_string()));
        running.end("tab-1");
        // the next run of the tab is another one
        running.wait("tab-1");
        running.start("tab-1", 7);
        assert_eq!(running.check("tab-1"), Ok(()));
    }
}
