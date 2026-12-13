// Bismillah
//
// sqlite_schema.rs - Ozden DB v0.4
// THE STRUCTURE OF A TABLE OF SQLITE: its columns, its indexes, its foreign keys (and the ones that point at its
// rows), the statements that make it; the changes ALTER TABLE of SQLite can make (a column is added at the end, a
// column only gets a new name: another change is a new table, written in the SQL tab); the condition of the rows a
// link reaches, written by Rust from the values of a row.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::export::structure_text;
use crate::filter::{is_plain_number, Dialect};
use crate::grid::check_new_columns;
use crate::import::hex_bytes;
use crate::sqlite::{
    affinity_of, column_value, default_text, describe, is_text_column, is_unchanged_column,
    kind_of_type, quote, read_columns, read_table_info, read_table_names, real_text, value_of,
    ColumnRow,
};
use crate::written::{check_default, Keeper};
use crate::{
    CellValue, ColumnDefault, ColumnDefinition, ColumnDetail, DbResult, FilterColumn, ForeignKey,
    IndexInfo, LinkAsk, SchemaChange, TableStructure,
};
use rusqlite::types::Value;
use rusqlite::Connection;
use std::collections::HashMap;
use std::ffi::CStr;

// The key of a new table: one INTEGER PRIMARY KEY is the rowid, a new row gets the next number
const NEW_TABLE_KEY: &str = "id";
const AUTO_TEXT: &str =
    "SQLite numbers the rows of a table itself (the rowid): an added column is never auto increment.";

// The name the structure shows for the index of the primary key (as MySQL names it)
const PRIMARY: &str = "PRIMARY";
const INDEX_TYPE: &str = "BTREE";
// The digits of a REAL SQLite is sure to write into a text as they are
const REAL_TEXT_DIGITS: usize = 15;
// The table a default is tried in, seen only by the connection that makes it
const TRY_TABLE: &str = "ozden_db_new_default";
// The start of bytes written as hex
const HEX_START: &str = "0x";
// The words of a default that is the time of now
const TIME_WORDS: &[&str] = &["CURRENT_TIMESTAMP", "CURRENT_DATE", "CURRENT_TIME"];
const ONLY_NAME_TEXT: &str =
    "SQLite changes only the name of a column. A new type, NULL or default is a new \
     table with the rows copied into it: write it in the SQL tab.";

const FOREIGN_KEYS_SQL: &str =
    "SELECT m.name, f.id, f.\"table\", f.\"from\", f.\"to\", f.on_update, f.on_delete \
     FROM {database}.sqlite_master AS m JOIN pragma_foreign_key_list(m.name, ?2) AS f \
     WHERE m.type = 'table' AND (m.name = ?1 COLLATE NOCASE OR f.\"table\" = ?1 COLLATE NOCASE) \
     ORDER BY m.name, f.id, f.seq";

/// A row of FOREIGN_KEYS_SQL: the table of the key, its id, the referenced table, a column and the one it points at
type KeyRow = (String, i64, String, String, Option<String>, String, String);

pub(crate) fn read_structure(
    conn: &Connection,
    database: &str,
    table: &str,
) -> DbResult<TableStructure> {
    let info = read_table_info(conn, database, table)?;
    let is_table = info.kind == "table";
    let rows = read_columns(conn, database, table)?;
    let indexes = read_indexes(conn, database, table, &rows)?;
    let columns = rows
        .into_iter()
        .map(|row| {
            let is_auto = info
                .columns
                .iter()
                .any(|column| column.name == row.name && column.is_auto);
            detail_of(row, is_table, is_auto)
        })
        .collect();
    Ok(TableStructure {
        create_sql: read_create_sql(conn, database, table)?,
        database: info.database,
        table: info.table,
        kind: info.kind,
        columns,
        indexes,
        foreign_keys: info.foreign_keys,
        referenced_by: info.referenced_by,
        engine: String::new(),
    })
}

fn detail_of(row: ColumnRow, is_table: bool, is_auto: bool) -> ColumnDetail {
    let extra = match row.hidden {
        2 => "generated (virtual)",
        3 => "generated (stored)",
        _ if is_auto => "rowid: a new row gets the next number",
        _ => "",
    };
    let (definition, locked_reason) = if !is_table {
        (None, "A view is changed in the SQL tab.")
    } else if row.hidden >= 2 {
        (None, "A generated column is changed in the SQL tab.")
    } else {
        (Some(definition_of(&row, is_auto)), "")
    };
    ColumnDetail {
        is_key: row.key_place > 0,
        default_value: row.default_value.as_deref().map(default_text),
        name: row.name,
        type_name: row.type_name,
        is_nullable: row.is_nullable,
        extra: extra.to_string(),
        comment: String::new(),
        definition,
        locked_reason: locked_reason.to_string(),
    }
}

fn definition_of(row: &ColumnRow, is_auto: bool) -> ColumnDefinition {
    ColumnDefinition {
        name: row.name.clone(),
        type_name: row.type_name.clone(),
        is_nullable: row.is_nullable,
        default: default_of(row.default_value.as_deref()),
        is_auto,
        on_update: String::new(),
        comment: String::new(),
        charset: String::new(),
        collation: String::new(),
    }
}

/// The default of a column from its SQL (None: no DEFAULT)
fn default_of(sql: Option<&str>) -> ColumnDefault {
    let Some(sql) = sql else {
        return ColumnDefault::None;
    };
    if sql.eq_ignore_ascii_case("NULL") {
        return ColumnDefault::Null;
    }
    if TIME_WORDS.iter().any(|word| sql.eq_ignore_ascii_case(word)) {
        return ColumnDefault::Expression(sql.to_uppercase());
    }
    let text = default_text(sql);
    let is_literal = text != sql
        || matches!(
            value_of(&Some(sql.to_string())),
            Value::Integer(_) | Value::Real(_)
        );
    if is_literal {
        return ColumnDefault::Text(text);
    }
    ColumnDefault::Expression(sql.to_string())
}

/// The indexes of a table, the primary key first (named PRIMARY)
fn read_indexes(
    conn: &Connection,
    database: &str,
    table: &str,
    rows: &[ColumnRow],
) -> DbResult<Vec<IndexInfo>> {
    let mut statement = conn
        .prepare("SELECT name, \"unique\", origin FROM pragma_index_list(?1, ?2) ORDER BY name")
        .map_err(describe)?;
    let list: Vec<(String, bool, String)> = statement
        .query_map((table, database), |row| {
            Ok((row.get(0)?, row.get::<_, i64>(1)? == 1, row.get(2)?))
        })
        .map_err(describe)?
        .collect::<Result<_, _>>()
        .map_err(describe)?;
    let mut indexes = Vec::new();
    let has_key_index = list.iter().any(|(_, _, origin)| origin == "pk");
    if !has_key_index {
        // WHY: an INTEGER PRIMARY KEY is the rowid, which has no index of its own
        let mut places: Vec<(i64, String)> = rows
            .iter()
            .filter(|row| row.key_place > 0)
            .map(|row| (row.key_place, row.name.clone()))
            .collect();
        places.sort();
        if !places.is_empty() {
            indexes.push(IndexInfo {
                name: PRIMARY.to_string(),
                columns: places.into_iter().map(|(_, name)| name).collect(),
                is_unique: true,
                index_type: INDEX_TYPE.to_string(),
            });
        }
    }
    for (name, is_unique, origin) in list {
        let mut statement = conn
            .prepare("SELECT name FROM pragma_index_info(?1, ?2) ORDER BY seqno")
            .map_err(describe)?;
        let columns: Vec<String> = statement
            .query_map((&name, database), |row| row.get::<_, Option<String>>(0))
            .map_err(describe)?
            .map(|column| column.map(|name| name.unwrap_or_else(|| "(expression)".to_string())))
            .collect::<Result<_, _>>()
            .map_err(describe)?;
        let is_primary = origin == "pk";
        let index = IndexInfo {
            name: if is_primary {
                PRIMARY.to_string()
            } else {
                name
            },
            columns,
            is_unique,
            index_type: INDEX_TYPE.to_string(),
        };
        if is_primary {
            indexes.insert(0, index);
        } else {
            indexes.push(index);
        }
    }
    Ok(indexes)
}

/// The statements that make the table or the view, then its indexes and its triggers
fn read_create_sql(conn: &Connection, database: &str, table: &str) -> DbResult<String> {
    read_create_parts(conn, database, table, ALL_PARTS)
}

/// The statements of an export with its structure: the table and its indexes before its rows, its triggers after
/// them. WHY after: a trigger made first would run for each row read back in (and change other tables), as
/// sqlite3 .dump and mysqldump know.
pub(crate) fn read_export_structure(
    conn: &Connection,
    database: &str,
    table: &str,
) -> DbResult<(String, String)> {
    let mut structure = read_structure(conn, database, table)?;
    structure.create_sql = read_create_parts(conn, database, table, PARTS_BEFORE_ROWS)?;
    let before_rows = structure_text(&structure)?;
    let triggers = read_create_parts(conn, database, table, TRIGGERS)?;
    let after_rows = if triggers.is_empty() {
        String::new()
    } else {
        triggers + "\n"
    };
    Ok((before_rows, after_rows))
}

// The parts of read_create_parts (a condition on the type of a row of sqlite_master)
const ALL_PARTS: &str = "1";
const PARTS_BEFORE_ROWS: &str = "type <> 'trigger'";
const TRIGGERS: &str = "type = 'trigger'";

fn read_create_parts(
    conn: &Connection,
    database: &str,
    table: &str,
    parts: &str,
) -> DbResult<String> {
    let sql = format!(
        "SELECT sql FROM {}.sqlite_master WHERE tbl_name = ?1 COLLATE NOCASE AND sql IS NOT NULL AND {parts} \
         ORDER BY type NOT IN ('table', 'view'), type, name",
        quote(database)
    );
    let mut statement = conn.prepare(&sql).map_err(describe)?;
    let parts: Vec<String> = statement
        .query_map([table], |row| row.get(0))
        .map_err(describe)?
        .collect::<Result<_, _>>()
        .map_err(describe)?;
    Ok(parts
        .iter()
        .map(|part| format!("{part};"))
        .collect::<Vec<_>>()
        .join("\n\n"))
}

/// The columns of the primary key of a table, in its order (a foreign key that names no column points at them)
fn primary_key_of(conn: &Connection, database: &str, table: &str) -> Vec<String> {
    let Ok(rows) = read_columns(conn, database, table) else {
        return Vec::new();
    };
    let mut places: Vec<(i64, String)> = rows
        .into_iter()
        .filter(|row| row.key_place > 0)
        .map(|row| (row.key_place, row.name))
        .collect();
    places.sort();
    places.into_iter().map(|(_, name)| name).collect()
}

/// The foreign keys of every table of a database
pub(crate) fn read_database_foreign_keys(
    conn: &Connection,
    database: &str,
) -> DbResult<Vec<ForeignKey>> {
    let mut keys = Vec::new();
    for (name, kind) in read_table_names(conn, database)? {
        if kind != "table" {
            continue;
        }
        keys.extend(read_foreign_keys(conn, database, &name)?.0);
        if keys.len() >= crate::FOREIGN_KEYS_MAX {
            break;
        }
    }
    keys.truncate(crate::FOREIGN_KEYS_MAX);
    Ok(keys)
}

/// The foreign keys of a table (its columns that point at other rows) and the ones that point at its rows. SQLite
/// names no foreign key: each is named as PostgreSQL would (Ex: "orders_customer_id_fkey").
pub(crate) fn read_foreign_keys(
    conn: &Connection,
    database: &str,
    table: &str,
) -> DbResult<(Vec<ForeignKey>, Vec<ForeignKey>)> {
    let sql = FOREIGN_KEYS_SQL.replace("{database}", &quote(database));
    let mut statement = conn.prepare(&sql).map_err(describe)?;
    let rows: Vec<KeyRow> = statement
        .query_map((table, database), |row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
                row.get(5)?,
                row.get(6)?,
            ))
        })
        .map_err(describe)?
        .collect::<Result<_, _>>()
        .map_err(describe)?;
    // WHY the names of the tree: a key may write the name of its table in other letters ("Customers"). WHY only the
    // ASCII ones: SQLite takes "Ürün" and "ürün" as two tables, and the keys of one would be shown as keys of the other
    let names: HashMap<String, String> = read_table_names(conn, database)?
        .into_iter()
        .map(|(name, _)| (name.to_ascii_lowercase(), name))
        .collect();
    let real_name = |name: &str| {
        names
            .get(&name.to_ascii_lowercase())
            .cloned()
            .unwrap_or_else(|| name.to_string())
    };
    let mut keys: Vec<(ForeignKey, bool)> = Vec::new();
    for (key_table, id, referenced, column, referenced_column, on_update, on_delete) in rows {
        let is_same_key = keys
            .last()
            .is_some_and(|(key, _)| key.table == key_table && key.name == id.to_string());
        if !is_same_key {
            let key = ForeignKey {
                // WHY the id first: the name is made when its columns are known
                name: id.to_string(),
                database: database.to_string(),
                table: key_table.clone(),
                columns: Vec::new(),
                referenced_database: database.to_string(),
                referenced_table: real_name(&referenced),
                referenced_columns: Vec::new(),
                on_delete,
                on_update,
                compares_as_referenced: false,
            };
            keys.push((key, referenced_column.is_none()));
        }
        let Some((key, _)) = keys.last_mut() else {
            continue;
        };
        key.columns.push(column);
        key.referenced_columns
            .push(referenced_column.unwrap_or_default());
    }
    let mut own = Vec::new();
    let mut referencing = Vec::new();
    for (mut key, points_at_key) in keys {
        if points_at_key {
            key.referenced_columns = primary_key_of(conn, database, &key.referenced_table);
        } else {
            name_as_its_table(conn, database, &mut key);
        }
        key.compares_as_referenced = !compares_alike(conn, &key);
        key.name = format!("{}_{}_fkey", key.table, key.columns.join("_"));
        if key.referenced_table.eq_ignore_ascii_case(table) {
            referencing.push(key.clone());
        }
        if key.table.eq_ignore_ascii_case(table) {
            own.push(key);
        }
    }
    Ok((own, referencing))
}

/// The referenced columns by the names of their table: a key may write them in other letters (id for ID), and a row of
/// the grid is asked for its value by the name
fn name_as_its_table(conn: &Connection, database: &str, key: &mut ForeignKey) {
    let Ok(rows) = read_columns(conn, database, &key.referenced_table) else {
        return;
    };
    for name in &mut key.referenced_columns {
        if let Some(row) = rows.iter().find(|row| row.name.eq_ignore_ascii_case(name)) {
            name.clone_from(&row.name);
        }
    }
}

/// false: a column of the key and the one it points at compare a text otherwise (their collation or their affinity)
fn compares_alike(conn: &Connection, key: &ForeignKey) -> bool {
    let rule_of = |table: &str, column: &str| {
        let (type_name, collation, ..) = conn
            .column_metadata(Some(key.database.as_str()), table, column)
            .ok()?;
        let text = |value: Option<&CStr>| {
            value
                .map(|value| value.to_string_lossy().into_owned())
                .unwrap_or_default()
        };
        Some((
            affinity_of(&text(type_name)),
            text(collation).to_ascii_uppercase(),
        ))
    };
    key.columns
        .iter()
        .zip(&key.referenced_columns)
        .all(|(column, referenced)| {
            let own = rule_of(&key.table, column);
            let other = rule_of(&key.referenced_table, referenced);
            own.is_none() || other.is_none() || own == other
        })
}

/// The condition of the rows of key.table that point at the row with these values. WHY through the referenced table when
/// the columns compare otherwise: SQLite compares a key as the referenced column does ("abc" points at "ABC" of a
/// NOCASE column), so "Pid" = 'ABC' shows fewer rows than a deleted row takes with it. WHY the +: the value of the key
/// is taken as it is, and the referenced column says how it is compared.
pub(crate) fn link_filter(link: &LinkAsk) -> DbResult<String> {
    let columns = link.asked_columns();
    if columns.is_empty() || columns.len() != link.values.len() {
        return Err("A link needs a value for each of its columns.".to_string());
    }
    let through = link.key.as_ref().filter(|key| {
        key.compares_as_referenced && key.columns.len() == key.referenced_columns.len()
    });
    let Some(key) = through else {
        let parts: DbResult<Vec<String>> = columns
            .iter()
            .enumerate()
            .map(|(place, column)| link_value(link, place, &quote(column)))
            .collect();
        return Ok(parts?.join(" AND "));
    };
    let row = if key.table.eq_ignore_ascii_case("referenced") {
        quote("referenced row")
    } else {
        quote("referenced")
    };
    let mut parts = Vec::new();
    for (place, (column, referenced)) in key.columns.iter().zip(&key.referenced_columns).enumerate()
    {
        let referenced = format!("{row}.{}", quote(referenced));
        parts.push(format!(
            "{referenced} = +{}.{}",
            quote(&key.table),
            quote(column)
        ));
        parts.push(link_value(link, place, &referenced)?);
    }
    Ok(format!(
        "EXISTS (SELECT 1 FROM {}.{} AS {row} WHERE {})",
        quote(&key.referenced_database),
        quote(&key.referenced_table),
        parts.join(" AND ")
    ))
}

/// name = a value of the link. WHY the text itself of a column of texts: a column without a type keeps 5 and '5' apart, and
/// the key points at the '5'
fn link_value(link: &LinkAsk, place: usize, name: &str) -> DbResult<String> {
    match (&link.values[place], link.types.get(place)) {
        (CellValue::Text(text), Some(type_name)) if is_text_column(type_name) => {
            Ok(format!("{name} = {}", text_literal(text)))
        }
        (value, _) => equals(name, value),
    }
}

/// The condition of the rows whose columns have these values (Ex: "id" = 5 AND "code" = 'a''b')
pub(crate) fn row_filter(columns: &[String], values: &[CellValue]) -> DbResult<String> {
    if columns.is_empty() || columns.len() != values.len() {
        return Err("A link needs a value for each of its columns.".to_string());
    }
    let mut parts = Vec::new();
    for (column, value) in columns.iter().zip(values) {
        parts.push(equals(&quote(column), value)?);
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
    // WHY the text itself: a column of texts holds no number, and SQLite writes 1e20 otherwise (equals)
    if let (CellValue::Text(text), true) = (value, is_text_column(type_name)) {
        return Ok(format!("{name} = {}", text_literal(text)));
    }
    let condition = equals(&name, value)?;
    match value {
        // WHY: the page shows the bytes of a text that is not UTF-8, and no text is equal to bytes
        CellValue::Binary { hex, .. } if !is_utf8_hex(hex) => {
            Ok(format!("CAST({name} AS BLOB) = X'{hex}'"))
        }
        // WHY: such a column keeps 5 and '5' apart, and the page shows 5 of both
        CellValue::Text(text)
            if is_unchanged_column(type_name)
                && !matches!(value_of(&Some(text.clone())), Value::Text(_)) =>
        {
            Ok(format!("({condition} OR {name} = {})", text_literal(text)))
        }
        _ => Ok(condition),
    }
}

/// A column of a type and the texts of its values as a comparison reads them: both 5 and '5' for a column that keeps
/// them apart (is_list: "IN", "<>"; an order takes the number)
fn compared(
    column: &FilterColumn,
    values: &[&str],
    is_list: bool,
) -> DbResult<(String, Vec<String>)> {
    let mut literals = Vec::new();
    for text in values {
        if is_text_column(&column.type_name) {
            literals.push(text_literal(text));
            continue;
        }
        // WHY the digits as they are: 100.50 is not the text of a number SQLite keeps (100.5), so literal_of writes it as a
        // text, and a column without a type holds every text as greater than every number
        if !is_list && is_plain_number(text) {
            literals.push(text.to_string());
            continue;
        }
        let literal = literal_of(&CellValue::Text(text.to_string()))?;
        let as_text = text_literal(text);
        let has_both = is_list && is_unchanged_column(&column.type_name) && literal != as_text;
        literals.push(literal);
        if has_both {
            literals.push(as_text);
        }
    }
    Ok((quote(&column.name), literals))
}

/// The conditions of the window of the WHERE, as SQLite reads them (filter.rs)
pub(crate) struct SqliteDialect;

impl Dialect for SqliteDialect {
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
        is_list: bool,
    ) -> DbResult<(String, Vec<String>)> {
        compared(column, values, is_list)
    }

    fn like(&self, column: &FilterColumn) -> (String, &'static str) {
        (quote(&column.name), "LIKE")
    }

    fn text_literal(&self, text: &str) -> String {
        text_literal(text)
    }

    // WHY every date: the type of a column says nothing of its values, and "< the day after" is right for a day too
    fn has_hours(&self, _type_name: &str) -> bool {
        true
    }
}

fn is_utf8_hex(hex: &str) -> bool {
    hex_bytes(&format!("0x{hex}")).is_some_and(|bytes| std::str::from_utf8(&bytes).is_ok())
}

/// The condition that a column has a value, whatever the type of the column
fn equals(name: &str, value: &CellValue) -> DbResult<String> {
    let literal = literal_of(value)?;
    let text = match value {
        CellValue::Text(text) if is_rewritten_real(text) => text_literal(text),
        _ => return Ok(format!("{name} = {literal}")),
    };
    Ok(format!(
        "({name} = {text} OR (typeof({name}) = 'real' AND {name} = {literal}))"
    ))
}

/// true: a number SQLite writes with other letters when it makes a text of it (1e20: '1.0e+20'), so a column of texts
/// must be asked for the text itself
fn is_rewritten_real(text: &str) -> bool {
    let is_real = matches!(value_of(&Some(text.to_string())), Value::Real(_));
    let digit_count = text.bytes().filter(u8::is_ascii_digit).count();
    is_real && (text.contains('e') || digit_count > REAL_TEXT_DIGITS)
}

/// A text in quotes; one with a control character as the hex of its UTF-8 bytes (the field of the condition is one
/// line)
pub(crate) fn text_literal(text: &str) -> String {
    if !text.chars().any(char::is_control) {
        return format!("'{}'", text.replace('\'', "''"));
    }
    let hex: String = text.bytes().map(|byte| format!("{byte:02X}")).collect();
    format!("CAST(X'{hex}' AS TEXT)")
}

/// A value as SQLite keeps it (a number as a number: a column without a type compares 5 and '5' apart), a text as
/// text_literal, bytes as their hex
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
        CellValue::Text(text) => match value_of(&Some(text.clone())) {
            Value::Integer(number) => Ok(number.to_string()),
            Value::Real(number) => Ok(real_text(number)),
            _ => Ok(text_literal(text)),
        },
    }
}

// WHY a check of the letters: the type is written into the statement as it is (Ex: "VARCHAR(80)", "DECIMAL(12, 2)",
// "UNSIGNED BIG INT"), so a quote or a ";" in it must never reach SQLite
fn check_type_name(type_name: &str) -> DbResult<()> {
    let is_plain = type_name
        .chars()
        .all(|letter| letter.is_ascii_alphanumeric() || " (),_+-.".contains(letter));
    if !is_plain {
        return Err(format!(
            "\"{type_name}\" is not a type of SQLite (Ex: INTEGER, REAL, TEXT, BLOB, NUMERIC)."
        ));
    }
    Ok(())
}

/// The DEFAULT of a new column ("" when it has none)
fn default_sql(column: &ColumnDefinition) -> String {
    match &column.default {
        ColumnDefault::None => String::new(),
        ColumnDefault::Null => " DEFAULT NULL".to_string(),
        // WHY: 0x41 is how the page writes bytes; in quotes it would be the four letters
        ColumnDefault::Text(text) if is_bytes(column, text) => {
            format!(" DEFAULT X'{}'", &text[HEX_START.len()..])
        }
        ColumnDefault::Text(text) => match column_value(&column.type_name, &Some(text.clone())) {
            Value::Integer(_) | Value::Real(_) => format!(" DEFAULT {text}"),
            _ => format!(" DEFAULT '{}'", text.replace('\'', "''")),
        },
        ColumnDefault::Expression(expression) => {
            if TIME_WORDS
                .iter()
                .any(|word| expression.eq_ignore_ascii_case(word))
            {
                format!(" DEFAULT {expression}")
            } else {
                format!(" DEFAULT ({expression})")
            }
        }
    }
}

fn is_bytes(column: &ColumnDefinition, text: &str) -> bool {
    kind_of_type(&column.type_name) == "binary" && hex_bytes(text).is_some()
}

/// Refuses a default a column of a STRICT table does not take. WHY: SQLite adds such a column to an empty table with no
/// error, and then every new row without a value of it fails
pub(crate) fn try_default(conn: &Connection, column: &ColumnDefinition) -> DbResult<()> {
    let ColumnDefault::Text(text) = &column.default else {
        return Ok(());
    };
    let drop = format!("DROP TABLE IF EXISTS temp.{TRY_TABLE}");
    let make = format!(
        "CREATE TEMP TABLE {TRY_TABLE} ({}) STRICT",
        column_part(column)
    );
    let insert = format!("INSERT INTO temp.{TRY_TABLE} DEFAULT VALUES");
    let tried = [&drop, &make, &insert]
        .iter()
        .try_for_each(|sql| conn.execute(sql, []).map(|_| ()));
    let _ = conn.execute(&drop, []);
    tried.map_err(|error| {
        format!(
            "The default {text} of \"{}\" does not fit {}: {}. Nothing is changed.",
            column.name,
            column.type_name,
            describe(error).trim_end_matches('.')
        )
    })
}

/// "name TYPE NOT NULL DEFAULT ...": a column in ADD COLUMN or in CREATE TABLE (checked before)
fn column_part(column: &ColumnDefinition) -> String {
    let not_null = if column.is_nullable { "" } else { " NOT NULL" };
    format!(
        "{} {}{not_null}{}",
        quote(&column.name),
        column.type_name.trim(),
        default_sql(column)
    )
}

/// What SQLite can not keep of a column the dialog writes
fn check_column(column: &ColumnDefinition) -> DbResult<()> {
    if column.name.trim().is_empty() {
        return Err("A column needs a name.".to_string());
    }
    check_type_name(&column.type_name)?;
    if !column.on_update.is_empty() {
        return Err(
            "SQLite has no ON UPDATE of a column: a trigger does it (in the SQL tab).".to_string(),
        );
    }
    if !column.comment.is_empty() {
        return Err("SQLite keeps no comment of a column.".to_string());
    }
    check_default(column, Keeper::Sqlite)
}

/// The definitions are the same but their names
fn is_only_renamed(old: &ColumnDefinition, new: &ColumnDefinition) -> bool {
    old.type_name
        .trim()
        .eq_ignore_ascii_case(new.type_name.trim())
        && old.is_nullable == new.is_nullable
        && old.default == new.default
        && old.is_auto == new.is_auto
}

/// Refuses to drop a table whose rows other rows point at with an ON DELETE that changes them. WHY: DROP TABLE deletes
/// the rows first, and SQLite runs the ON DELETE of every key that points at them: the rows of the other table would
/// go (CASCADE) or change (SET NULL, SET DEFAULT) with no word of it. NO ACTION and RESTRICT stop the drop themselves.
fn check_rows_pointing_at(conn: &Connection, database: &str, table: &str) -> DbResult<()> {
    let (_, referencing) = read_foreign_keys(conn, database, table)?;
    for key in referencing {
        // WHY: the rows of the table itself go with it
        if key.table.eq_ignore_ascii_case(table) {
            continue;
        }
        let columns = key.columns.join(", ");
        let what = match key.on_delete.to_uppercase().as_str() {
            "CASCADE" => "would be deleted too".to_string(),
            "SET NULL" => format!("would get NULL in {columns}"),
            "SET DEFAULT" => format!("would get the default of {columns}"),
            _ => continue,
        };
        // WHY every column of the key: a row with a NULL in one of them points at no row
        let condition: Vec<String> = key
            .columns
            .iter()
            .map(|column| format!("{} IS NOT NULL", quote(column)))
            .collect();
        let sql = format!(
            "SELECT 1 FROM {}.{} WHERE {} LIMIT 1",
            quote(database),
            quote(&key.table),
            condition.join(" AND ")
        );
        let has_rows = conn
            .prepare(&sql)
            .and_then(|mut statement| statement.exists([]))
            .map_err(describe)?;
        if has_rows {
            return Err(format!(
                "The rows of {} that point at its rows {what} (ON DELETE {} of {}). Change them first, or drop the \
                 table in the SQL tab.",
                key.table, key.on_delete, key.name
            ));
        }
    }
    Ok(())
}

/// Refuses to drop the unique index a foreign key finds its rows by. WHY: SQLite drops it, and then every write of the
/// table of the key fails ("foreign key mismatch") until an index of those columns is made again.
fn check_index_of_keys(conn: &Connection, database: &str, table: &str, name: &str) -> DbResult<()> {
    let rows = read_columns(conn, database, table)?;
    let indexes = read_indexes(conn, database, table, &rows)?;
    let Some(dropped) = indexes
        .iter()
        .find(|index| index.name.eq_ignore_ascii_case(name))
    else {
        return Ok(());
    };
    if !dropped.is_unique || !serves_keys(conn, database, table, &dropped.name)? {
        return Ok(());
    }
    let is_same = |one: &[String], other: &[String]| {
        one.len() == other.len()
            && one
                .iter()
                .all(|column| other.iter().any(|item| item.eq_ignore_ascii_case(column)))
    };
    let (_, referencing) = read_foreign_keys(conn, database, table)?;
    for key in referencing {
        if !is_same(&key.referenced_columns, &dropped.columns) {
            continue;
        }
        let mut has_another = false;
        for index in &indexes {
            let is_other = !index.name.eq_ignore_ascii_case(name)
                && index.is_unique
                && is_same(&index.columns, &key.referenced_columns);
            if is_other && serves_keys(conn, database, table, &index.name)? {
                has_another = true;
                break;
            }
        }
        if !has_another {
            return Err(format!(
                "The foreign key {} of {} finds its rows by this index: without it every write of {} fails \
                 (foreign key mismatch). Make another unique index of {} first.",
                key.name,
                key.table,
                key.table,
                key.referenced_columns.join(", ")
            ));
        }
    }
    Ok(())
}

/// Can a unique index of table be the one a foreign key finds its rows by? SQLite takes only an index that is not
/// partial, of columns (no expression), each with the collation of its column in the table: a unique index of
/// code COLLATE NOCASE does not serve a key of a code that compares as BINARY (every write: foreign key mismatch).
/// PRIMARY with no index of its own is the rowid: it serves.
fn serves_keys(conn: &Connection, database: &str, table: &str, name: &str) -> DbResult<bool> {
    let mut statement = conn
        .prepare(
            "SELECT name, partial FROM pragma_index_list(?1, ?2) WHERE origin = 'pk' OR name = ?3",
        )
        .map_err(describe)?;
    let found: Vec<(String, bool)> = statement
        .query_map((table, database, name), |row| {
            Ok((row.get(0)?, row.get::<_, i64>(1)? == 1))
        })
        .map_err(describe)?
        .collect::<Result<_, _>>()
        .map_err(describe)?;
    // WHY the index of origin pk: read_indexes names it PRIMARY
    let index = found
        .iter()
        .find(|(index_name, _)| index_name.eq_ignore_ascii_case(name) || name == PRIMARY);
    let Some((index_name, is_partial)) = index else {
        return Ok(name == PRIMARY);
    };
    if *is_partial {
        return Ok(false);
    }
    let mut statement = conn
        .prepare("SELECT name, coll FROM pragma_index_xinfo(?1, ?2) WHERE key = 1 ORDER BY seqno")
        .map_err(describe)?;
    let columns: Vec<(Option<String>, String)> = statement
        .query_map((index_name, database), |row| Ok((row.get(0)?, row.get(1)?)))
        .map_err(describe)?
        .collect::<Result<_, _>>()
        .map_err(describe)?;
    for (column, collation) in columns {
        let Some(column) = column else {
            return Ok(false);
        };
        let (_, own_collation, ..) = conn
            .column_metadata(Some(database), table, column.as_str())
            .map_err(describe)?;
        let own_collation = own_collation
            .map(|text| text.to_string_lossy().into_owned())
            .unwrap_or_else(|| "BINARY".to_string());
        if !own_collation.eq_ignore_ascii_case(&collation) {
            return Ok(false);
        }
    }
    Ok(true)
}

/// The statement of a change of the structure of table (createTable: the new table)
pub(crate) fn statement_of(
    conn: &Connection,
    database: &str,
    table: &str,
    change: &SchemaChange,
) -> DbResult<String> {
    let target = format!("{}.{}", quote(database), quote(table));
    match change {
        SchemaChange::AddColumn { column, after } => {
            check_column(column)?;
            if after.is_some() {
                return Err("SQLite adds a column at the end of the table.".to_string());
            }
            if column.is_auto {
                return Err(AUTO_TEXT.to_string());
            }
            Ok(format!(
                "ALTER TABLE {target} ADD COLUMN {}",
                column_part(column)
            ))
        }
        SchemaChange::ChangeColumn { name, column } => {
            check_column(column)?;
            let rows = read_columns(conn, database, table)?;
            let Some(row) = rows.iter().find(|row| &row.name == name) else {
                return Err(format!("The table has no column \"{name}\"."));
            };
            let info = read_table_info(conn, database, table)?;
            let is_auto = info
                .columns
                .iter()
                .any(|item| &item.name == name && item.is_auto);
            if !is_only_renamed(&definition_of(row, is_auto), column) {
                return Err(ONLY_NAME_TEXT.to_string());
            }
            if column.name == *name {
                return Err("The column is as it was: nothing to change.".to_string());
            }
            Ok(format!(
                "ALTER TABLE {target} RENAME COLUMN {} TO {}",
                quote(name),
                quote(&column.name)
            ))
        }
        SchemaChange::DropColumn { name } => {
            Ok(format!("ALTER TABLE {target} DROP COLUMN {}", quote(name)))
        }
        SchemaChange::AddIndex {
            name,
            columns,
            is_unique,
        } => {
            if columns.is_empty() {
                return Err("Choose the columns of the index.".to_string());
            }
            if columns.iter().any(|column| column.contains('(')) {
                return Err(
                    "SQLite has no index of the first characters of a column: index the whole column."
                        .to_string(),
                );
            }
            let index_name = if name.trim().is_empty() {
                format!("{table}_{}_index", columns.join("_"))
            } else {
                name.trim().to_string()
            };
            let names: Vec<String> = columns.iter().map(|column| quote(column)).collect();
            let unique = if *is_unique { "UNIQUE " } else { "" };
            // WHY the database on the index: CREATE INDEX names the table without it
            Ok(format!(
                "CREATE {unique}INDEX {}.{} ON {} ({})",
                quote(database),
                quote(&index_name),
                quote(table),
                names.join(", ")
            ))
        }
        SchemaChange::DropIndex { name } => {
            if name == PRIMARY {
                return Err(
                    "The primary key is changed in the SQL tab (the rows are found by it)."
                        .to_string(),
                );
            }
            check_index_of_keys(conn, database, table, name)?;
            Ok(format!("DROP INDEX {}.{}", quote(database), quote(name)))
        }
        SchemaChange::RenameTable { new_name } => {
            if new_name.trim().is_empty() {
                return Err("A table needs a name.".to_string());
            }
            Ok(format!(
                "ALTER TABLE {target} RENAME TO {}",
                quote(new_name.trim())
            ))
        }
        SchemaChange::DropTable => {
            let info = read_table_info(conn, database, table)?;
            if info.kind == "view" {
                return Ok(format!("DROP VIEW {target}"));
            }
            check_rows_pointing_at(conn, database, table)?;
            Ok(format!("DROP TABLE {target}"))
        }
        SchemaChange::CreateTable { columns } => {
            check_new_columns(columns, NEW_TABLE_KEY)?;
            let mut parts = vec![format!("{} INTEGER PRIMARY KEY", quote(NEW_TABLE_KEY))];
            for column in columns {
                check_column(column)?;
                if column.is_auto {
                    return Err(AUTO_TEXT.to_string());
                }
                parts.push(column_part(column));
            }
            Ok(format!("CREATE TABLE {target} ({})", parts.join(", ")))
        }
    }
}
