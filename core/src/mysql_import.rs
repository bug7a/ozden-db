// Bismillah
//
// mysql_import.rs - Ozden DB v0.3
// A CSV FILE INTO A MYSQL TABLE: its rows as INSERT statements of many rows (fewer when they are long: a statement
// stays under max_allowed_packet of the server), all in one transaction and in a strict sql_mode, so a value the
// server would change (a text in a number, a text too long) stops the import and nothing is written. The error names
// the line of the file. A table that can not take changes back (MyISAM...) gets one row a statement, so the error can
// say exactly how many rows stay written. Not LOAD DATA LOCAL: it is off in MySQL 8, and it can not refuse a value
// the way a strict INSERT does.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::import::{check_rounding, hex_bytes, CsvImport, CsvReader, CsvRecord, RoundingColumn};
use crate::mysql::{describe, kept_by_triggers_text, quote};
use crate::mysql_type::{changed_value, may_change};
use crate::{ColumnInfo, DbResult, TableInfo};
use mysql_async::prelude::*;
use mysql_async::{Conn, Value};
use std::io::BufRead;

/// The rows of one INSERT (fewer when the table has many columns: a statement takes at most 65 535 values)
const ROWS_PER_INSERT: usize = 500;
const VALUES_PER_STATEMENT: usize = 65_535;
/// Bytes a value takes in a statement besides its own: its type, its length, its bit of NULL
const VALUE_OVERHEAD: usize = 12;
const AT_ROW: &str = " at row ";

/// The columns of the table the values go into: (the place of the value in a row of the file, is it binary)
struct Target {
    insert_sql: String,
    places: Vec<(usize, bool)>,
    rounding: Vec<RoundingColumn>,
    /// The columns that may keep another value (changed_value: a JSON, an ENUM, a SET) and the place of their value
    changing: Vec<(usize, ColumnInfo)>,
    field_count: usize,
    rows_per_insert: usize,
    /// The bytes of the values of one statement: fewer rows when they are long (a row longer goes alone)
    statement_bytes: usize,
}

/// max_allowed_packet: of the session of the import
fn make_target(
    info: &TableInfo,
    import: &CsvImport,
    max_allowed_packet: usize,
) -> DbResult<Target> {
    let mut names = Vec::new();
    let mut places = Vec::new();
    let mut rounding = Vec::new();
    let mut changing = Vec::new();
    for (place, column) in import.columns.iter().enumerate() {
        let Some(name) = column else {
            continue;
        };
        let Some(found) = info.columns.iter().find(|item| &item.name == name) else {
            return Err(format!("There is no column \"{name}\" in {}.", info.table));
        };
        if names.contains(&quote(name)) {
            return Err(format!(
                "Two values of the file go into the column \"{name}\"."
            ));
        }
        names.push(quote(name));
        places.push((place, found.kind == "binary"));
        rounding.extend(RoundingColumn::of(place, found, false));
        if may_change(found) {
            changing.push((place, found.clone()));
        }
    }
    if names.is_empty() {
        return Err(
            "Choose the column of the table at least one value of the file goes into.".to_string(),
        );
    }
    let rows_per_insert = if info.is_transactional {
        ROWS_PER_INSERT
            .min(VALUES_PER_STATEMENT / names.len())
            .max(1)
    } else {
        1
    };
    Ok(Target {
        insert_sql: format!(
            "INSERT INTO {}.{} ({}) VALUES ",
            quote(&info.database),
            quote(&info.table),
            names.join(", ")
        ),
        places,
        rounding,
        changing,
        field_count: import.columns.len(),
        rows_per_insert,
        // WHY half: the server refuses a statement longer than its max_allowed_packet, and the bytes of the values are
        // counted here only nearly (the statement has a head too)
        statement_bytes: max_allowed_packet / 2,
    })
}

fn bytes_of(values: &[Value]) -> usize {
    values
        .iter()
        .map(|value| match value {
            Value::Bytes(bytes) => bytes.len() + VALUE_OVERHEAD,
            _ => VALUE_OVERHEAD,
        })
        .sum()
}

/// The values of a row as the statement sends them: a text as its bytes, a binary value from its 0x hex
fn row_values(target: &Target, record: CsvRecord) -> DbResult<Vec<Value>> {
    if record.values.len() != target.field_count {
        return Err(format!(
            "Line {}: it has {} values, the first row has {}.",
            record.line,
            record.values.len(),
            target.field_count
        ));
    }
    check_rounding(&target.rounding, &record)?;
    for (place, column) in &target.changing {
        let Some(Some(text)) = record.values.get(*place) else {
            continue;
        };
        if let Some(reason) = changed_value(column, text) {
            return Err(format!(
                "Line {}: a value of \"{}\" would change ({reason}).",
                record.line, column.name
            ));
        }
    }
    let mut values: Vec<Option<String>> = record.values;
    Ok(target
        .places
        .iter()
        .map(|(place, is_binary)| match values[*place].take() {
            None => Value::NULL,
            Some(text) if *is_binary => match hex_bytes(&text) {
                Some(bytes) => Value::Bytes(bytes),
                None => Value::Bytes(text.into_bytes()),
            },
            Some(text) => Value::Bytes(text.into_bytes()),
        })
        .collect())
}

fn insert_sql(target: &Target, row_count: usize) -> String {
    let one_row = format!("({})", vec!["?"; target.places.len()].join(", "));
    format!(
        "{}{}",
        target.insert_sql,
        vec![one_row; row_count].join(", ")
    )
}

/// The error of a statement of an import, with the line of the file it came from. WHY " at row" is cut: it is the row
/// of the statement, not of the file, and the line says it better.
fn error_at_lines(error: mysql_async::Error, lines: &[u64]) -> String {
    let text = describe(error);
    let first = lines.first().copied().unwrap_or(0);
    let last = lines.last().copied().unwrap_or(0);
    if let Some(at) = text.rfind(AT_ROW) {
        let row: Option<usize> = text[at + AT_ROW.len()..].trim().parse().ok();
        if let Some(line) = row.and_then(|row| lines.get(row.wrapping_sub(1))) {
            return format!("Line {line}: {}", &text[..at]);
        }
    }
    if first == last {
        return format!("Line {first}: {text}");
    }
    format!("A row of the lines {first}-{last}: {text}")
}

/// Writes the rows of the file; returns their count. conn is in a strict sql_mode (its caller sets and restores it).
pub(crate) async fn import_rows(
    conn: &mut Conn,
    info: &TableInfo,
    import: &CsvImport,
    input: &mut (dyn BufRead + Send),
) -> DbResult<u64> {
    if info.kind != "table" {
        return Err(format!(
            "{} is a view: rows are imported into a table.",
            info.table
        ));
    }
    let max_allowed_packet: u64 = conn
        .query_first("SELECT @@max_allowed_packet")
        .await
        .map_err(describe)?
        .unwrap_or_default();
    let target = make_target(info, import, max_allowed_packet as usize)?;
    let mut reader = CsvReader::new(
        input,
        import.options.delimiter_byte()?,
        import.options.has_header,
    );
    if import.options.has_header {
        reader.next_record()?;
    }
    conn.query_drop("START TRANSACTION")
        .await
        .map_err(describe)?;
    let written = write_all_rows(conn, &target, &mut reader).await;
    match written {
        Ok(count) => {
            conn.query_drop("COMMIT").await.map_err(describe)?;
            Ok(count)
        }
        Err((error, count)) => {
            let _ = conn.query_drop("ROLLBACK").await;
            Err(with_written_rows(info, error, count))
        }
    }
}

/// Err: the error and the rows written before it
async fn write_all_rows(
    conn: &mut Conn,
    target: &Target,
    reader: &mut CsvReader<'_>,
) -> Result<u64, (String, u64)> {
    let mut count: u64 = 0;
    // A row read that the statement before had no room for: (its line, its values)
    let mut waiting: Option<(u64, Vec<Value>)> = None;
    loop {
        let mut values = Vec::new();
        let mut lines = Vec::new();
        let mut bytes = 0;
        while lines.len() < target.rows_per_insert {
            let (line, row) = match waiting.take() {
                Some(read) => read,
                None => match reader.next_record() {
                    Ok(Some(record)) => (
                        record.line,
                        row_values(target, record).map_err(|error| (error, count))?,
                    ),
                    Ok(None) => break,
                    Err(error) => return Err((error, count)),
                },
            };
            let row_bytes = bytes_of(&row);
            if !lines.is_empty() && bytes + row_bytes > target.statement_bytes {
                waiting = Some((line, row));
                break;
            }
            bytes += row_bytes;
            lines.push(line);
            values.extend(row);
        }
        if lines.is_empty() {
            return Ok(count);
        }
        conn.exec_drop(insert_sql(target, lines.len()), values)
            .await
            .map_err(|error| (error_at_lines(error, &lines), count))?;
        count += lines.len() as u64;
    }
}

fn with_written_rows(info: &TableInfo, error: String, count: u64) -> String {
    if info.is_transactional || count == 0 {
        return match kept_by_triggers_text(info) {
            Some(kept) => format!("{error}\n\nNothing is imported into {}. {kept}", info.table),
            None => format!("{error}\n\nNothing is imported."),
        };
    }
    let what = if count == 1 { "row" } else { "rows" };
    format!(
        "{error}\n\nThe table is {}: it can not take changes back, so the {count} {what} before this line stay written.",
        info.engine
    )
}
