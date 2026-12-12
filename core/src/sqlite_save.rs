// Bismillah
//
// sqlite_save.rs - Ozden DB v0.4
// THE SAVE OF A TABLE OF SQLITE, and the import of a CSV file into it: all the statements in one transaction, all of
// them or none. Each changed or deleted row is found by its key (or its rowid) and must be exactly one row; a changed
// cell is compared with the value the page read, so the change of another connection is never written over.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::grid::{
    cell_sql, changed_text, check_editable, checked_cell, deleted_changed_text, describe_row,
    fill_marks, row_gone_text, save_sql_text, shown_bytes, NOT_ADDED_TEXT,
};
use crate::import::{hex_bytes, not_taken_text, CsvImport, CsvReader, CsvRecord};
use crate::sqlite::{
    column_value, describe, held_values, is_text_column, quote, real_text, table_name, text_value,
    ROWID_TYPE,
};
use crate::sqlite_schema::text_literal;
use crate::written::{check_record, ColumnRule, Keeper};
use crate::{CellEdit, CellRequest, ColumnInfo, DbResult, RowChange, TableEdits, TableInfo};
use rusqlite::types::{Value, ValueRef};
use rusqlite::{params_from_iter, Connection, Transaction, TransactionBehavior};
use std::io::BufRead;

/// A statement of a Save, and what its error says when it does not change exactly one row
pub(crate) struct SaveStatement {
    sql: String,
    values: Vec<Value>,
    /// Ex: "id = 7"
    row: String,
    gone: String,
    /// A changed row whose cells were compared: the statement that finds it by its key alone (the error can then say
    /// it is still there) and the error when it is
    changed: Option<(String, Vec<Value>, String)>,
}

/// The declared type of a column ("": it has none)
fn type_of<'a>(info: &'a TableInfo, name: &str) -> &'a str {
    info.columns
        .iter()
        .find(|column| column.name == name)
        .map_or("", |column| column.type_name.as_str())
}

/// The WHERE of a row found by its key, and its values
fn find_by_key(info: &TableInfo, key: &[Option<String>]) -> (String, Vec<Value>) {
    let mut parts = Vec::new();
    let mut values = Vec::new();
    for (name, value) in info.key.iter().zip(key) {
        let held = held_values(type_of(info, name), value);
        parts.push(match held.len() {
            1 => format!("{} = ?", quote(name)),
            _ => format!("{} IN (?, ?)", quote(name)),
        });
        values.extend(held);
    }
    (parts.join(" AND "), values)
}

/// How a cell is compared with the value the page read: a text of a column of texts letter by letter, another value
/// as the value SQLite keeps or as its text (a column without a type may keep "5" as a text); a BLOB by its size and
/// its first bytes, all the page has of it
// WHY COLLATE BINARY: in a column of COLLATE NOCASE "a" would be taken for "A", a change missed
fn read_value_condition(
    column: &ColumnInfo,
    cell: &CellEdit,
    values: &mut Vec<Value>,
) -> DbResult<String> {
    let name = quote(&column.name);
    if let Some(start) = &cell.bytes_start {
        let first = start.first_bytes()?;
        // WHY alone: substr() of an empty blob is NULL, which is equal to nothing
        if start.binary == 0 {
            return Ok(format!("(typeof({name}) = 'blob' AND length({name}) = 0)"));
        }
        values.push(Value::Integer(start.binary as i64));
        values.push(Value::Integer(first.len() as i64));
        values.push(Value::Blob(first));
        // WHY a text too: the page shows the bytes of a text that is not UTF-8
        return Ok(format!(
            "(typeof({name}) IN ('blob', 'text') AND length(CAST({name} AS BLOB)) = ? \
             AND substr(CAST({name} AS BLOB), 1, ?) = ?)"
        ));
    }
    values.push(column_value(&column.type_name, &cell.value));
    if is_text_column(&column.type_name) {
        return Ok(format!("{name} IS ? COLLATE BINARY"));
    }
    values.push(text_value(&cell.value));
    Ok(format!(
        "({name} IS ? COLLATE BINARY OR CAST({name} AS TEXT) IS ? COLLATE BINARY)"
    ))
}

/// The new value of a cell: the bytes of a file, or its text as its column keeps it (a copied '5' stays a text: in a
/// column with a type SQLite makes of it what the column keeps)
fn edit_value(info: &TableInfo, edit: &CellEdit) -> Value {
    match &edit.bytes {
        Some(bytes) => Value::Blob(bytes.to_vec()),
        None if edit.is_text => text_value(&edit.value),
        None => column_value(type_of(info, &edit.column), &edit.value),
    }
}

fn edit_values(info: &TableInfo, edits: &[CellEdit]) -> Vec<Value> {
    edits.iter().map(|edit| edit_value(info, edit)).collect()
}

/// true: the rows of the table are found by their rowid (it has no primary key)
// WHY it matters: VACUUM gives the rows of such a table new numbers, so the number the page read may be another row
fn is_rowid_key(info: &TableInfo) -> bool {
    let [key] = info.key.as_slice() else {
        return false;
    };
    info.columns
        .iter()
        .any(|column| &column.name == key && column.type_name == ROWID_TYPE)
}

/// The error of a row found by its rowid whose cells are not the ones the page read
fn rowid_moved_text(row: &str) -> String {
    format!(
        "The row {row} is not the row that was read: another session changed it, or VACUUM gave the rows of the \
         table new numbers. Nothing is saved: show the rows again."
    )
}

/// The conditions that a row still has the cells the page read: its changed cells; every cell of a deleted row
/// (changed: None) and of a table found by its rowid. Returns the conditions, their values and the names of the
/// compared columns.
fn read_conditions(
    info: &TableInfo,
    old: &[CellEdit],
    changed: Option<&[CellEdit]>,
) -> DbResult<(Vec<String>, Vec<Value>, Vec<String>)> {
    let compares_every_cell = is_rowid_key(info) || changed.is_none();
    let changed = changed.unwrap_or_default();
    let mut conditions = Vec::new();
    let mut values = Vec::new();
    let mut names = Vec::new();
    for cell in old {
        let is_changed = changed.iter().any(|edit| edit.column == cell.column);
        if info.key.contains(&cell.column) || !(is_changed || compares_every_cell) {
            continue;
        }
        let column = info
            .columns
            .iter()
            .find(|column| column.name == cell.column);
        let Some(column) = column else {
            continue;
        };
        conditions.push(read_value_condition(column, cell, &mut values)?);
        names.push(cell.column.clone());
    }
    Ok((conditions, values, names))
}

/// The UPDATE of a changed row, and the names of the cells it compares with the values the page read
fn make_update(
    info: &TableInfo,
    change: &RowChange,
) -> DbResult<(String, Vec<Value>, Vec<String>)> {
    if change.key.len() != info.key.len() || change.key.iter().any(Option::is_none) {
        return Err("A changed row has no key: nothing is saved.".to_string());
    }
    if change.values.is_empty() {
        return Err("A changed row has no changed cell: nothing is saved.".to_string());
    }
    for edit in &change.values {
        check_editable(info, edit, Keeper::Sqlite)?;
    }
    let set_part: Vec<String> = change
        .values
        .iter()
        .map(|edit| format!("{} = ?", quote(&edit.column)))
        .collect();
    let mut values = edit_values(info, &change.values);
    let (key_part, key_values) = find_by_key(info, &change.key);
    let mut where_part = vec![key_part];
    values.extend(key_values);
    let (conditions, read_values, compared) =
        read_conditions(info, &change.old, Some(&change.values))?;
    where_part.extend(conditions);
    values.extend(read_values);
    let sql = format!(
        "UPDATE OR ABORT {} SET {} WHERE {}",
        table_name(info),
        set_part.join(", "),
        where_part.join(" AND ")
    );
    Ok((sql, values, compared))
}

/// "INSERT OR ABORT INTO "main"."table" ("a", "b") VALUES (?, ?)": the columns the person gave; the others take their
/// defaults. WHY OR ABORT here, in the UPDATE and in the INSERT of a file: a UNIQUE ON CONFLICT REPLACE of the table
/// would delete the row that has the same value (and with ON DELETE CASCADE the rows of other tables) without a word
fn make_insert(info: &TableInfo, values: &[CellEdit]) -> DbResult<(String, Vec<Value>)> {
    for edit in values {
        check_editable(info, edit, Keeper::Sqlite)?;
    }
    let names: Vec<String> = values.iter().map(|edit| quote(&edit.column)).collect();
    let marks: Vec<&str> = values.iter().map(|_| "?").collect();
    // WHY DEFAULT VALUES: a new row the person gave no value keeps every default
    let sql = if values.is_empty() {
        format!("INSERT OR ABORT INTO {} DEFAULT VALUES", table_name(info))
    } else {
        format!(
            "INSERT OR ABORT INTO {} ({}) VALUES ({})",
            table_name(info),
            names.join(", "),
            marks.join(", ")
        )
    };
    Ok((sql, edit_values(info, values)))
}

/// The DELETE of a row, and the names of the cells it compares with the values the page read
fn make_delete(
    info: &TableInfo,
    key: &[Option<String>],
    old: &[CellEdit],
) -> DbResult<(String, Vec<Value>, Vec<String>)> {
    if key.len() != info.key.len() || key.iter().any(Option::is_none) {
        return Err("A deleted row has no key: nothing is saved.".to_string());
    }
    let (key_part, mut values) = find_by_key(info, key);
    let mut where_part = vec![key_part];
    let (conditions, read_values, compared) = read_conditions(info, old, None)?;
    where_part.extend(conditions);
    values.extend(read_values);
    let sql = format!(
        "DELETE FROM {} WHERE {}",
        table_name(info),
        where_part.join(" AND ")
    );
    Ok((sql, values, compared))
}

/// What a statement that compared cells says when it changes no row although its key is still there
fn changed_error(info: &TableInfo, compared: &[String], row: &str) -> String {
    if is_rowid_key(info) {
        return rowid_moved_text(row);
    }
    changed_text(compared, row)
}

/// The statement that finds the row of a compared statement by its key alone, its values and its error
fn find_changed(
    info: &TableInfo,
    key: &[Option<String>],
    compared: &[String],
    row: &str,
) -> Option<(String, Vec<Value>, String)> {
    if compared.is_empty() {
        return None;
    }
    let (key_part, key_values) = find_by_key(info, key);
    Some((
        find_row_sql(info, &key_part),
        key_values,
        changed_error(info, compared, row),
    ))
}

/// The whole value of a cell of bytes (CellRequest), when it is still the one the page read
pub(crate) fn read_cell(
    conn: &Connection,
    info: &TableInfo,
    cell: &CellRequest,
) -> DbResult<Vec<u8>> {
    let (key_part, values) = find_by_key(info, &cell.key);
    let sql = cell_sql(info, cell, &table_name(info), quote, || key_part)?;
    let mut statement = conn.prepare(&sql).map_err(describe)?;
    let rows = statement
        .query_map(params_from_iter(values.iter()), |row| {
            Ok(match row.get_ref(0)? {
                // A text that is not UTF-8 is bytes on the page too
                ValueRef::Blob(bytes) | ValueRef::Text(bytes) => Some(bytes.to_vec()),
                _ => None,
            })
        })
        .map_err(describe)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(describe)?;
    checked_cell(info, cell, rows)
}

fn find_row_sql(info: &TableInfo, key_part: &str) -> String {
    format!(
        "SELECT 1 FROM {} WHERE {key_part} LIMIT 1",
        table_name(info)
    )
}

/// The statements of the edits, in the order they run: the changed rows, the deleted ones, the new ones
pub(crate) fn make_statements(
    info: &TableInfo,
    edits: &TableEdits,
) -> DbResult<Vec<SaveStatement>> {
    let mut statements = Vec::new();
    for change in &edits.updates {
        let (sql, values, compared) = make_update(info, change)?;
        let row = describe_row(info, &change.key);
        let changed = find_changed(info, &change.key, &compared, &row);
        statements.push(SaveStatement {
            sql,
            values,
            gone: row_gone_text(&row),
            row,
            changed,
        });
    }
    for (place, key) in edits.deletes.iter().enumerate() {
        let (sql, values, compared) = make_delete(info, key, edits.old_of_deleted(place))?;
        let row = describe_row(info, key);
        let changed = find_changed(info, key, &compared, &row).map(|(find_sql, key, error)| {
            let is_moved = is_rowid_key(info);
            (
                find_sql,
                key,
                if is_moved {
                    error
                } else {
                    deleted_changed_text(&row)
                },
            )
        });
        statements.push(SaveStatement {
            sql,
            values,
            gone: row_gone_text(&row),
            row,
            changed,
        });
    }
    for values in &edits.inserts {
        let (sql, values) = make_insert(info, values)?;
        statements.push(SaveStatement {
            sql,
            values,
            row: String::new(),
            gone: NOT_ADDED_TEXT.to_string(),
            changed: None,
        });
    }
    Ok(statements)
}

/// Runs the statements of a Save in one transaction: all of them, or (an error, a row that is gone) none of them
/// What a Save of edits runs, as a text to read (save_sql of the driver): nothing runs
pub(crate) fn save_sql(info: &TableInfo, edits: &TableEdits) -> DbResult<String> {
    let texts: Vec<String> = make_statements(info, edits)?
        .iter()
        .map(|statement| {
            let literals: Vec<String> = statement.values.iter().map(save_literal).collect();
            fill_marks(&statement.sql, '"', &literals)
        })
        .collect();
    Ok(save_sql_text(&["BEGIN IMMEDIATE".to_string()], &texts, ""))
}

/// A value of a Save as SQLite reads it: a number as a number (the Save sends it so), a text in quotes, bytes in hex
fn save_literal(value: &Value) -> String {
    match value {
        Value::Null => "NULL".to_string(),
        Value::Integer(number) => number.to_string(),
        Value::Real(number) => real_text(*number),
        Value::Text(text) => text_literal(text),
        Value::Blob(bytes) => shown_bytes(bytes, |hex| format!("X'{hex}'")),
    }
}

pub(crate) fn write_statements(
    conn: &mut Connection,
    statements: &[SaveStatement],
) -> DbResult<()> {
    // WHY IMMEDIATE: the lock of the writer is taken at once, so a Save waits for another writer before it starts
    let transaction = Transaction::new(conn, TransactionBehavior::Immediate).map_err(describe)?;
    for statement in statements {
        let count = transaction
            .execute(&statement.sql, params_from_iter(statement.values.iter()))
            .map_err(describe)?;
        // WHY no rollback() here: a transaction that is dropped is taken back
        match count {
            1 => continue,
            0 => return Err(why_not_written(&transaction, statement)),
            more => {
                return Err(format!(
                    "{more} rows have the key {}: nothing is saved.",
                    statement.row
                ))
            }
        }
    }
    transaction.commit().map_err(describe)
}

/// The error of a statement that changed no row: the row is there (so another connection changed a cell of it) or not
fn why_not_written(transaction: &Transaction, statement: &SaveStatement) -> String {
    let Some((find_sql, key, changed_text)) = &statement.changed else {
        return statement.gone.clone();
    };
    let found = transaction.query_row(find_sql, params_from_iter(key.iter()), |_| Ok(()));
    if found.is_ok() {
        changed_text.clone()
    } else {
        statement.gone.clone()
    }
}

/// A column of the table a value of a file goes into
struct Target<'a> {
    /// The place of the value in a row of the file
    place: usize,
    column: &'a ColumnInfo,
}

/// The INSERT of a row of a file, and the columns its values go into
fn make_target<'a>(info: &'a TableInfo, import: &CsvImport) -> DbResult<(String, Vec<Target<'a>>)> {
    let mut names = Vec::new();
    let mut targets = Vec::new();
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
        targets.push(Target {
            place,
            column: found,
        });
    }
    if names.is_empty() {
        return Err(
            "Choose the column of the table at least one value of the file goes into.".to_string(),
        );
    }
    let marks = vec!["?"; names.len()].join(", ");
    let sql = format!(
        "INSERT OR ABORT INTO {} ({}) VALUES ({marks})",
        table_name(info),
        names.join(", ")
    );
    Ok((sql, targets))
}

/// The values of a row as the statement binds them: a binary value from its 0x hex, a text as its column keeps it
fn row_values(targets: &[Target], field_count: usize, record: CsvRecord) -> DbResult<Vec<Value>> {
    if record.values.len() != field_count {
        return Err(format!(
            "Line {}: it has {} values, the first row has {}.",
            record.line,
            record.values.len(),
            field_count
        ));
    }
    let mut values = record.values;
    Ok(targets
        .iter()
        .map(|target| imported_value(target.column, values[target.place].take()))
        .collect())
}

/// A value of a CSV file as an import gives it to a column: bytes from their 0x hex, a text as its column keeps it
pub(crate) fn imported_value(column: &ColumnInfo, text: Option<String>) -> Value {
    match text {
        None => Value::Null,
        Some(text) if column.kind == "binary" => match hex_bytes(&text) {
            Some(bytes) => Value::Blob(bytes),
            None => Value::Blob(text.into_bytes()),
        },
        text => column_value(&column.type_name, &text),
    }
}

/// Writes the rows of the file in one transaction; returns their count (an error names the line of the file, and no
/// row stays written)
pub(crate) fn import_rows(
    conn: &mut Connection,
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
    let (sql, targets) = make_target(info, import)?;
    let rules: Vec<(usize, ColumnRule)> = targets
        .iter()
        .filter_map(|target| Some((target.place, ColumnRule::of(target.column, Keeper::Sqlite)?)))
        .collect();
    let mut reader = CsvReader::new(
        input,
        import.options.delimiter_byte()?,
        import.options.has_header,
    );
    if import.options.has_header {
        reader.next_record()?;
    }
    let transaction = Transaction::new(conn, TransactionBehavior::Immediate).map_err(describe)?;
    let mut count: u64 = 0;
    {
        let mut statement = transaction.prepare(&sql).map_err(describe)?;
        while let Some(record) = reader.next_record()? {
            let line = record.line;
            if record.values.len() == import.columns.len() {
                check_record(&rules, &record)?;
            }
            let values = row_values(&targets, import.columns.len(), record)?;
            let written = statement
                .execute(params_from_iter(values.iter()))
                .map_err(|error| format!("Line {line}: {}", describe(error)))?;
            // WHY checked: ON CONFLICT IGNORE or a trigger leaves a row out without an error
            if written != 1 {
                return Err(not_taken_text(line));
            }
            count += 1;
        }
    }
    transaction.commit().map_err(describe)?;
    Ok(count)
}
