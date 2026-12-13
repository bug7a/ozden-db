// Bismillah
//
// mysql_links.rs - Ozden DB v0.3
// THE FOREIGN KEYS of a table, read from information_schema: its columns that point at the rows of other tables, and
// the keys of other tables that point at its rows (what a delete of its rows does to them: CASCADE, SET NULL...). And
// the condition of the rows a link reaches, written by Rust from the values of a row, never by the page.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::filter::{is_plain_number, Dialect};
use crate::mysql::{describe, quote};
use crate::mysql_exact::{float_as_double, float_text, is_float_type};
use crate::{CellValue, DbResult, FilterColumn, ForeignKey};
use mysql_async::prelude::*;
use mysql_async::Conn;

// WHY one query for both sides: the server compares the names by its own rules (lower_case_table_names), not Rust
const FOREIGN_KEYS_SQL: &str = "SELECT k.CONSTRAINT_NAME, k.TABLE_SCHEMA, k.TABLE_NAME, k.COLUMN_NAME, \
     k.REFERENCED_TABLE_SCHEMA, k.REFERENCED_TABLE_NAME, k.REFERENCED_COLUMN_NAME, r.DELETE_RULE, r.UPDATE_RULE, \
     (r.CONSTRAINT_SCHEMA = ? AND r.TABLE_NAME = ?) AS is_own, \
     (r.UNIQUE_CONSTRAINT_SCHEMA = ? AND r.REFERENCED_TABLE_NAME = ?) AS is_referenced \
     FROM information_schema.REFERENTIAL_CONSTRAINTS r \
     JOIN information_schema.KEY_COLUMN_USAGE k ON k.CONSTRAINT_SCHEMA = r.CONSTRAINT_SCHEMA \
     AND k.TABLE_NAME = r.TABLE_NAME AND k.CONSTRAINT_NAME = r.CONSTRAINT_NAME \
     WHERE k.REFERENCED_TABLE_NAME IS NOT NULL \
     AND ((r.CONSTRAINT_SCHEMA = ? AND r.TABLE_NAME = ?) OR (r.UNIQUE_CONSTRAINT_SCHEMA = ? AND r.REFERENCED_TABLE_NAME = ?)) \
     ORDER BY k.TABLE_SCHEMA, k.TABLE_NAME, k.CONSTRAINT_NAME, k.ORDINAL_POSITION";

// WHY 1 and 0: the rows of read_foreign_keys, every key one of the database (LIMIT: the rows of at most that many
// keys of one column)
const DATABASE_KEYS_SQL: &str = "SELECT k.CONSTRAINT_NAME, k.TABLE_SCHEMA, k.TABLE_NAME, k.COLUMN_NAME, \
     k.REFERENCED_TABLE_SCHEMA, k.REFERENCED_TABLE_NAME, k.REFERENCED_COLUMN_NAME, r.DELETE_RULE, r.UPDATE_RULE, \
     1 AS is_own, 0 AS is_referenced \
     FROM information_schema.REFERENTIAL_CONSTRAINTS r \
     JOIN information_schema.KEY_COLUMN_USAGE k ON k.CONSTRAINT_SCHEMA = r.CONSTRAINT_SCHEMA \
     AND k.TABLE_NAME = r.TABLE_NAME AND k.CONSTRAINT_NAME = r.CONSTRAINT_NAME \
     WHERE k.REFERENCED_TABLE_NAME IS NOT NULL AND r.CONSTRAINT_SCHEMA = ? \
     ORDER BY k.TABLE_NAME, k.CONSTRAINT_NAME, k.ORDINAL_POSITION LIMIT ?";

type KeyRow = (
    String,
    String,
    String,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    String,
    String,
    i64,
    i64,
);

/// The foreign keys of a table (its columns that point at other rows) and the ones that point at its rows
pub(crate) async fn read_foreign_keys(
    conn: &mut Conn,
    database: &str,
    table: &str,
) -> DbResult<(Vec<ForeignKey>, Vec<ForeignKey>)> {
    let rows: Vec<KeyRow> = conn
        .exec(
            FOREIGN_KEYS_SQL,
            (
                database, table, database, table, database, table, database, table,
            ),
        )
        .await
        .map_err(describe)?;
    Ok(group_keys(rows))
}

/// The foreign keys of every table of a database
pub(crate) async fn read_database_foreign_keys(
    conn: &mut Conn,
    database: &str,
) -> DbResult<Vec<ForeignKey>> {
    let rows: Vec<KeyRow> = conn
        .exec(DATABASE_KEYS_SQL, (database, crate::FOREIGN_KEYS_MAX))
        .await
        .map_err(describe)?;
    let (mut keys, _) = group_keys(rows);
    keys.truncate(crate::FOREIGN_KEYS_MAX);
    Ok(keys)
}

/// The rows of KEY_COLUMN_USAGE (a row a column) made keys: the ones of the table, the ones that point at it
fn group_keys(rows: Vec<KeyRow>) -> (Vec<ForeignKey>, Vec<ForeignKey>) {
    let mut own: Vec<ForeignKey> = Vec::new();
    let mut referencing: Vec<ForeignKey> = Vec::new();
    let mut last: Option<(ForeignKey, bool, bool)> = None;
    for row in rows {
        let (name, key_database, key_table, column) = (row.0, row.1, row.2, row.3);
        let referenced_column = row.6.unwrap_or_default();
        if let Some((key, _, _)) = last.as_mut() {
            if key.name == name && key.database == key_database && key.table == key_table {
                key.columns.push(column);
                key.referenced_columns.push(referenced_column);
                continue;
            }
        }
        if let Some(done) = last.take() {
            sort_key(done, &mut own, &mut referencing);
        }
        let key = ForeignKey {
            name,
            database: key_database,
            table: key_table,
            columns: vec![column],
            referenced_database: row.4.unwrap_or_default(),
            referenced_table: row.5.unwrap_or_default(),
            referenced_columns: vec![referenced_column],
            on_delete: row.7,
            on_update: row.8,
            compares_as_referenced: false,
        };
        last = Some((key, row.9 == 1, row.10 == 1));
    }
    if let Some(done) = last.take() {
        sort_key(done, &mut own, &mut referencing);
    }
    (own, referencing)
}

/// A key of the table itself that points at its own rows is in both lists
fn sort_key(
    (key, is_own, is_referenced): (ForeignKey, bool, bool),
    own: &mut Vec<ForeignKey>,
    referencing: &mut Vec<ForeignKey>,
) {
    if is_referenced {
        referencing.push(key.clone());
    }
    if is_own {
        own.push(key);
    }
}

/// The condition of the rows whose columns have these values (Ex: `id` = '5' AND `code` = 'a''b')
pub(crate) fn row_filter(columns: &[String], values: &[CellValue]) -> DbResult<String> {
    if columns.is_empty() || columns.len() != values.len() {
        return Err("A link needs a value for each of its columns.".to_string());
    }
    let mut parts = Vec::new();
    for (column, value) in columns.iter().zip(values) {
        parts.push(format!("{} = {}", quote(column), literal_of(value)?));
    }
    Ok(parts.join(" AND "))
}

/// The condition that a column of a type has the value the grid shows of it ("Filter by this value")
pub(crate) fn value_condition(
    column: &str,
    type_name: &str,
    value: &CellValue,
) -> DbResult<String> {
    let name = quote(column);
    if let Some(number) = bits_of(type_name, value) {
        return Ok(format!("{name} = {number}"));
    }
    if let CellValue::Text(text) = value {
        // WHY: a JSON is never equal to a text
        if type_name.eq_ignore_ascii_case("json") {
            return Ok(format!("{name} = CAST({} AS JSON)", literal_of(value)?));
        }
        let (term, literals) = compared(column, type_name, &[text])?;
        return Ok(format!("{term} = {}", literals[0]));
    }
    row_filter(&[column.to_string()], std::slice::from_ref(value))
}

/// What makes a DOUBLE of a FLOAT without rounding it to 6 digits
const AS_DOUBLE: &str = "1E0";

/// A column of a type and the texts of its values as a comparison reads them exactly
fn compared(column: &str, type_name: &str, values: &[&str]) -> DbResult<(String, Vec<String>)> {
    let name = quote(column);
    if is_float_type(type_name) {
        let numbers: Option<Vec<String>> =
            values.iter().map(|text| float_as_double(text)).collect();
        if let Some(numbers) = numbers {
            return Ok((format!("({name} * {AS_DOUBLE})"), numbers));
        }
    }
    // WHY with no quotes: a DECIMAL is compared with a text as a DOUBLE, and its last digits are not read then
    if is_exact_number(type_name) && values.iter().all(|text| is_plain_number(text)) {
        return Ok((name, values.iter().map(|text| text.to_string()).collect()));
    }
    let literals = values
        .iter()
        .map(|text| literal_of(&CellValue::Text(text.to_string())))
        .collect::<DbResult<Vec<_>>>()?;
    // WHY as a text: a strict session does not read 0000-00-00 as a date (Error 1525)
    let has_zero_day = |text: &&str| text.starts_with("0000") || text.contains("-00");
    if has_day(type_name) && values.iter().any(has_zero_day) {
        return Ok((format!("CAST({name} AS CHAR)"), literals));
    }
    Ok((name, literals))
}

fn is_exact_number(type_name: &str) -> bool {
    let lower = type_name.to_lowercase();
    let base = lower.split(['(', ' ']).next().unwrap_or_default();
    base.ends_with("int") || matches!(base, "integer" | "decimal" | "numeric" | "year")
}

/// The conditions of the window of the WHERE, as MySQL reads them (filter.rs)
pub(crate) struct MySqlDialect;

impl Dialect for MySqlDialect {
    fn quote(&self, name: &str) -> String {
        quote(name)
    }

    fn equals(&self, column: &FilterColumn, value: &str) -> DbResult<String> {
        value_condition(
            &column.name,
            &column.type_name,
            &CellValue::Text(value.to_string()),
        )
    }

    fn compared(
        &self,
        column: &FilterColumn,
        values: &[&str],
        _is_list: bool,
    ) -> DbResult<(String, Vec<String>)> {
        compared(&column.name, &column.type_name, values)
    }

    fn like(&self, column: &FilterColumn) -> (String, &'static str) {
        (quote(&column.name), "LIKE")
    }

    fn text_literal(&self, text: &str) -> String {
        text_literal(text)
    }

    fn has_hours(&self, type_name: &str) -> bool {
        let lower = type_name.to_lowercase();
        lower.starts_with("datetime") || lower.starts_with("timestamp")
    }

    fn values_of(&self, type_name: &str, literals: Vec<String>) -> Vec<String> {
        if !is_float_type(type_name) {
            return literals;
        }
        literals
            .into_iter()
            .filter(|literal| literal != AS_DOUBLE)
            .map(|literal| match literal.parse::<f64>() {
                Ok(number) => float_text(number as f32),
                Err(_) => literal,
            })
            .collect()
    }

    fn name_mark(&self) -> char {
        '`'
    }
}

/// The number of a bit field. WHY: MariaDB compares it with X'01' as with the letter of that code
fn bits_of(type_name: &str, value: &CellValue) -> Option<u64> {
    let CellValue::Binary { hex, .. } = value else {
        return None;
    };
    let is_bits = type_name.to_lowercase().starts_with("bit");
    is_bits.then(|| u64::from_str_radix(hex, 16).ok()).flatten()
}

fn has_day(type_name: &str) -> bool {
    let lower = type_name.to_lowercase();
    lower.starts_with("date") || lower.starts_with("timestamp")
}

/// A value written so that it means the same in every sql_mode: a text in quotes (a quote written twice), a text with
/// a backslash or a control character as the hex of its UTF-8 bytes (a backslash is an escape only out of
/// NO_BACKSLASH_ESCAPES, and the field of the condition is one line), bytes as their hex
pub(crate) fn literal_of(value: &CellValue) -> DbResult<String> {
    match value {
        CellValue::Null => Err("The value is NULL: it points at no row.".to_string()),
        CellValue::Binary { binary, hex } => {
            // WHY checked: the hex comes from the page and goes into the condition as it is
            let is_hex = hex.len() % 2 == 0 && hex.bytes().all(|byte| byte.is_ascii_hexdigit());
            if !is_hex {
                return Err("The bytes of the value are not hex.".to_string());
            }
            if hex.len() != binary * 2 {
                return Err(
                    "The value is longer than the bytes the table shows: its rows can not be found from it."
                        .to_string(),
                );
            }
            Ok(format!("X'{hex}'"))
        }
        CellValue::Text(text) => Ok(text_literal(text)),
    }
}

fn text_literal(text: &str) -> String {
    if text
        .chars()
        .any(|letter| letter == '\\' || letter.is_control())
    {
        let hex: String = text.bytes().map(|byte| format!("{byte:02X}")).collect();
        return format!("_utf8mb4 X'{hex}'");
    }
    format!("'{}'", text.replace('\'', "''"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(value: &str) -> CellValue {
        CellValue::Text(value.to_string())
    }

    #[test]
    fn a_filter_quotes_the_names_and_the_values() {
        let columns = vec!["id".to_string(), "odd `name".to_string()];
        assert_eq!(
            row_filter(&columns, &[text("5"), text("it's")]),
            Ok("`id` = '5' AND `odd ``name` = 'it''s'".to_string())
        );
        assert_eq!(
            row_filter(&columns[..1], &[text("a\\b")]),
            Ok("`id` = _utf8mb4 X'615C62'".to_string())
        );
        assert_eq!(
            row_filter(&columns[..1], &[text("İ\n")]),
            Ok("`id` = _utf8mb4 X'C4B00A'".to_string())
        );
        let bytes = CellValue::Binary {
            binary: 2,
            hex: "FF00".to_string(),
        };
        assert_eq!(
            row_filter(&columns[..1], &[bytes]),
            Ok("`id` = X'FF00'".to_string())
        );
    }

    #[test]
    fn a_filter_refuses_what_it_can_not_write_exactly() {
        let columns = vec!["id".to_string()];
        assert!(row_filter(&columns, &[CellValue::Null]).is_err());
        assert!(row_filter(&columns, &[]).is_err());
        assert!(row_filter(&[], &[]).is_err());
        let cut = CellValue::Binary {
            binary: 40,
            hex: "00".repeat(16),
        };
        assert!(row_filter(&columns, &[cut]).is_err());
        let injected = CellValue::Binary {
            binary: 2,
            hex: "' OR 1 -- ".to_string(),
        };
        assert!(row_filter(&columns, &[injected]).is_err());
    }
}
