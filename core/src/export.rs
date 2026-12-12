// Bismillah
//
// export.rs - Ozden DB v0.4
// Writes rows to a file as CSV or as SQL INSERT statements, one row at a time (a table of millions of rows is never
// held in memory), after the statements that make the table when it is asked for. A driver reads the rows and gives
// their bytes; this file decides how each value is written.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::{ColumnInfo, DbResult, Exported, TableInfo, TableStructure};
use std::io::Write;

// WHY the mark: Excel reads a CSV file as UTF-8 only when it starts with it (without it "İzmir" is broken)
const UTF8_MARK: &[u8] = b"\xEF\xBB\xBF";
// WHY \r\n: the line end of RFC 4180, which every program that reads CSV accepts
const CSV_LINE_END: &str = "\r\n";
// The rows of one INSERT statement, and its bytes: a long statement is slow to import and may pass max_allowed_packet
// (one long row stands alone in its statement)
const ROWS_PER_INSERT: usize = 100;
const INSERT_BYTES: usize = 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ExportFormat {
    Csv,
    Sql,
    /// The statements that make the table (its CREATE, its indexes), then its rows: the file makes the table again
    SqlWithStructure,
}

impl ExportFormat {
    pub fn parse(name: &str) -> DbResult<Self> {
        match name {
            "csv" => Ok(Self::Csv),
            "sql" => Ok(Self::Sql),
            "sqlWithStructure" => Ok(Self::SqlWithStructure),
            other => Err(format!("Ozden DB can not export as \"{other}\".")),
        }
    }
}

/// The statements that make a table, for the top of an export file: its CREATE (and the indexes and triggers the
/// driver writes with it), each ending with ";". Its foreign keys that point at other tables are named first: those
/// tables must be there before the file runs. No DROP TABLE: a file run where the table is stops at its CREATE, and
/// its rows stay.
pub fn structure_text(structure: &TableStructure) -> DbResult<String> {
    if structure.kind != "table" {
        return Err(
            "A view has no rows of its own: export its rows as INSERT statements (its CREATE VIEW is in Structure)."
                .to_string(),
        );
    }
    let mut text = structure.create_sql.trim_end().to_string();
    if !text.ends_with(';') {
        text.push(';');
    }
    let mut others: Vec<&str> = Vec::new();
    for key in &structure.foreign_keys {
        let is_other = key.referenced_table != structure.table
            || key.referenced_database != structure.database;
        if is_other && !others.contains(&key.referenced_table.as_str()) {
            others.push(&key.referenced_table);
        }
    }
    if others.is_empty() {
        return Ok(text + "\n");
    }
    Ok(format!(
        "-- Its foreign keys point at {}: make those tables first.\n{text}\n",
        comment_text(&others.join(", "))
    ))
}

/// A text of one line, for a "-- " comment. WHY: a name can have a new line in it, and what comes after that line
/// would be a statement the file runs
pub(crate) fn comment_text(text: &str) -> String {
    text.replace(char::is_control, " ")
}

/// The start of an SQL file of MySQL after its comment. WHY its sql_mode, as mysqldump: the texts are written with the
/// escapes of a backslash, which NO_BACKSLASH_ESCAPES of the session that runs the file would keep as letters ("\r\n"
/// for a line break), and a 0 of an AUTO_INCREMENT column must stay 0, not become the next number; a
/// zero date (0000-00-00) of an old table is a value a strict session refuses. WHY UTC: its
/// TIMESTAMPs were read in UTC (read_in_utc of mysql.rs), and are the same moments in a session of another zone
const MYSQL_START: &str = "\nSET NAMES utf8mb4;\nSET @OZDEN_DB_SQL_MODE = @@SESSION.sql_mode;\n\
     SET SESSION sql_mode = CONCAT_WS(',', NULLIF(TRIM(BOTH ',' FROM REPLACE(REPLACE(REPLACE(REPLACE(\
     CONCAT(',', @@SESSION.sql_mode, ','), ',NO_BACKSLASH_ESCAPES,', ','), ',NO_ZERO_DATE,', ','), \
     ',NO_ZERO_IN_DATE,', ','), ',TRADITIONAL,', ',')), ''), 'NO_AUTO_VALUE_ON_ZERO');\n\
     SET @OZDEN_DB_TIME_ZONE = @@SESSION.time_zone;\nSET SESSION time_zone = '+00:00';\n";
/// The end of an SQL file of MySQL: the session gets its sql_mode back
const MYSQL_END: &str =
    "\nSET SESSION sql_mode = @OZDEN_DB_SQL_MODE;\nSET SESSION time_zone = @OZDEN_DB_TIME_ZONE;\n";

/// How the texts of an SQL file are written: for the kind of database it goes back into
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SqlDialect {
    /// The escapes of mysqldump, and SET NAMES
    MySql,
    /// A quote written twice; a backslash and a new line are themselves
    Sqlite,
    /// A quote written twice; E'...' for a text with a backslash (it reads the same whatever
    /// standard_conforming_strings is); bytes through decode()
    Postgres,
}

/// The columns of a table an export writes: all of them, but the generated ones in an SQL file
// WHY: the server works their values out again, and refuses an INSERT that gives them one
pub fn export_columns(info: &TableInfo, format: ExportFormat) -> Vec<ColumnInfo> {
    let keeps_all = format == ExportFormat::Csv || info.kind != "table";
    info.columns
        .iter()
        .filter(|column| keeps_all || !column.is_generated)
        .cloned()
        .collect()
}

/// A value as SQLite keeps it: a cell has a type of its own there, whatever the type of its column says
pub enum StoredValue<'a> {
    Null,
    /// An INTEGER or a REAL, as its text
    Number(String),
    Text(&'a [u8]),
    Blob(&'a [u8]),
}

impl StoredValue<'_> {
    fn bytes(&self) -> Option<&[u8]> {
        match self {
            Self::Null => None,
            Self::Number(text) => Some(text.as_bytes()),
            Self::Text(bytes) | Self::Blob(bytes) => Some(bytes),
        }
    }
}

/// The names an export writes into an SQL file, quoted by the driver (`name` in MySQL, "name" in SQLite and PostgreSQL)
pub struct SqlNames {
    /// The table of the INSERT statements
    pub table: String,
    pub columns: Vec<String>,
    /// The comment at the top (Ex: "`shop`.`customers`")
    pub source: String,
    pub dialect: SqlDialect,
    /// PostgreSQL: one of the columns is GENERATED ALWAYS AS IDENTITY, which takes a given value only from an INSERT
    /// that says so
    pub overrides_identity: bool,
    /// The statements that make the table, written before its rows (structure_text(); "": none)
    pub structure: String,
    /// The statements written after its rows (the triggers of a SQLite table, the next numbers of the columns of a
    /// PostgreSQL table; "": none)
    pub after_rows: String,
}

/// The file of a whole database (dump.rs): it takes the statements one by one
pub(crate) trait StatementFile: Send {
    /// rows: the count of the rows the statement writes
    fn insert(&mut self, table: &str, statement: &str, rows: u64) -> DbResult<()>;
}

/// Where the rows go
enum Target<'a> {
    File(&'a mut (dyn Write + Send)),
    /// A part of the file of a whole database: only the INSERT statements
    Part(&'a mut (dyn StatementFile + 'a)),
}

pub struct ExportWriter<'a> {
    out: Target<'a>,
    format: ExportFormat,
    names: SqlNames,
    kinds: Vec<String>,
    rows: u64,
    /// The INSERT statement that grows, and its rows
    insert: String,
    insert_rows: usize,
}

impl<'a> ExportWriter<'a> {
    fn new(out: Target<'a>, format: ExportFormat, columns: &[ColumnInfo], names: SqlNames) -> Self {
        Self {
            out,
            format,
            names,
            kinds: columns.iter().map(|column| column.kind.clone()).collect(),
            rows: 0,
            insert: String::new(),
            insert_rows: 0,
        }
    }

    /// The rows of a table as a part of the file of a whole database
    pub(crate) fn part(
        out: &'a mut (dyn StatementFile + 'a),
        columns: &[ColumnInfo],
        names: SqlNames,
    ) -> Self {
        Self::new(Target::Part(out), ExportFormat::Sql, columns, names)
    }

    /// Writes the start of the file: the names of the columns (CSV) or the comment and the character set (SQL)
    pub fn start(
        out: &'a mut (dyn Write + Send),
        format: ExportFormat,
        columns: &[ColumnInfo],
        names: SqlNames,
    ) -> DbResult<Self> {
        let mut writer = Self::new(Target::File(out), format, columns, names);
        match format {
            ExportFormat::Csv => {
                writer.write_bytes(UTF8_MARK)?;
                let header: Vec<String> = columns
                    .iter()
                    .map(|column| csv_text(&column.name))
                    .collect();
                writer.write_text(&(header.join(",") + CSV_LINE_END))?;
            }
            ExportFormat::Sql | ExportFormat::SqlWithStructure => {
                let source = comment_text(&writer.names.source);
                let mut top = format!("-- Exported by Ozden DB from {source}\n");
                match writer.names.dialect {
                    SqlDialect::MySql => top.push_str(MYSQL_START),
                    SqlDialect::Postgres => top.push_str("\nSET client_encoding = 'UTF8';\n"),
                    SqlDialect::Sqlite => {}
                }
                if !writer.names.structure.is_empty() {
                    top.push('\n');
                    top.push_str(&writer.names.structure);
                }
                writer.write_text(&top)?;
            }
        }
        Ok(writer)
    }

    /// values: the bytes of each column, as the server sent them (None: NULL)
    pub fn write_row(&mut self, values: &[Option<&[u8]>]) -> DbResult<()> {
        if self.format == ExportFormat::Csv {
            return self.write_csv_line(values);
        }
        let cells = values
            .iter()
            .zip(self.kinds.iter())
            .map(|(value, kind)| sql_value(*value, kind, self.names.dialect))
            .collect();
        self.add_to_insert(cells)
    }

    /// write_row of SQLite: an SQL file gives each value back with the type it has
    pub fn write_stored_row(&mut self, values: &[StoredValue]) -> DbResult<()> {
        if self.format == ExportFormat::Csv {
            let bytes: Vec<Option<&[u8]>> = values.iter().map(StoredValue::bytes).collect();
            return self.write_csv_line(&bytes);
        }
        self.add_to_insert(values.iter().map(sqlite_value).collect())
    }

    /// Ends the last statement and writes what waits in the buffer; returns the count of the rows
    pub fn finish(mut self) -> DbResult<Exported> {
        self.end_insert()?;
        let Target::File(_) = self.out else {
            return Ok(self.exported());
        };
        if !self.names.after_rows.is_empty() {
            let after_rows = format!("\n{}", self.names.after_rows);
            self.write_text(&after_rows)?;
        }
        if self.format != ExportFormat::Csv && self.names.dialect == SqlDialect::MySql {
            self.write_text(MYSQL_END)?;
        }
        if let Target::File(out) = &mut self.out {
            out.flush().map_err(|error| error.to_string())?;
        }
        Ok(self.exported())
    }

    fn exported(&self) -> Exported {
        Exported {
            rows: self.rows,
            retyped: Vec::new(),
        }
    }

    fn write_csv_line(&mut self, values: &[Option<&[u8]>]) -> DbResult<()> {
        let cells: Vec<String> = values
            .iter()
            .zip(self.kinds.iter())
            .map(|(value, kind)| csv_value(*value, kind))
            .collect();
        self.rows += 1;
        self.write_text(&(cells.join(",") + CSV_LINE_END))
    }

    /// cells: the values of the row as the file writes them
    fn add_to_insert(&mut self, cells: Vec<String>) -> DbResult<()> {
        let row = format!("({})", cells.join(", "));
        let is_full =
            self.insert_rows == ROWS_PER_INSERT || self.insert.len() + row.len() > INSERT_BYTES;
        if is_full {
            self.end_insert()?;
        }
        if self.insert_rows == 0 {
            self.insert = self.insert_start();
        } else {
            self.insert.push_str(",\n");
        }
        self.insert.push_str(&row);
        self.insert_rows += 1;
        self.rows += 1;
        Ok(())
    }

    fn insert_start(&self) -> String {
        let overriding = if self.names.overrides_identity {
            " OVERRIDING SYSTEM VALUE"
        } else {
            ""
        };
        format!(
            "INSERT INTO {} ({}){overriding} VALUES\n",
            self.names.table,
            self.names.columns.join(", ")
        )
    }

    /// Writes the INSERT statement that grew, when it has a row
    fn end_insert(&mut self) -> DbResult<()> {
        let rows = std::mem::take(&mut self.insert_rows) as u64;
        if rows == 0 {
            return Ok(());
        }
        let statement = std::mem::take(&mut self.insert);
        match &mut self.out {
            Target::Part(file) => file.insert(&self.names.source, &statement, rows),
            Target::File(_) => self.write_text(&format!("\n{statement};\n")),
        }
    }

    fn write_text(&mut self, text: &str) -> DbResult<()> {
        self.write_bytes(text.as_bytes())
    }

    fn write_bytes(&mut self, bytes: &[u8]) -> DbResult<()> {
        match &mut self.out {
            Target::File(out) => out.write_all(bytes).map_err(not_written),
            Target::Part(_) => Ok(()),
        }
    }
}

pub(crate) fn not_written(error: std::io::Error) -> String {
    format!("The file could not be written: {error}")
}

/// A NULL is an empty cell and an empty text is "" (so the two stay apart); bytes are written as 0x and their hex
fn csv_value(value: Option<&[u8]>, kind: &str) -> String {
    let Some(bytes) = value else {
        return String::new();
    };
    match text_of(bytes, kind) {
        Some("") => "\"\"".to_string(),
        Some(text) => csv_text(text),
        None => bytes_text(bytes),
    }
}

/// The text an import of a CSV file reads for a value (without the quotes of the file); None: NULL
pub(crate) fn csv_cell(value: &StoredValue, kind: &str) -> Option<String> {
    let bytes = value.bytes()?;
    Some(text_of(bytes, kind).map_or_else(|| bytes_text(bytes), str::to_string))
}

fn bytes_text(bytes: &[u8]) -> String {
    format!("0x{}", hex(bytes))
}

fn csv_text(text: &str) -> String {
    let needs_quotes = text.contains([',', '"', '\r', '\n']);
    if !needs_quotes {
        return text.to_string();
    }
    format!("\"{}\"", text.replace('"', "\"\""))
}

/// NULL, a number as it is, bytes as X'..', every other value a quoted text
fn sql_value(value: Option<&[u8]>, kind: &str, dialect: SqlDialect) -> String {
    let Some(bytes) = value else {
        return "NULL".to_string();
    };
    match text_of(bytes, kind) {
        Some(text) if kind == "number" && is_plain_number(text) => {
            // WHY in quotes: -0 is the whole number 0 before a FLOAT or a REAL sees its sign
            if text == "-0" {
                return format!("'{text}'");
            }
            text.to_string()
        }
        Some(_) if dialect == SqlDialect::Sqlite => sqlite_text(bytes),
        Some(text) if dialect == SqlDialect::Postgres => postgres_text(text),
        Some(text) => format!("'{}'", sql_text(text)),
        None if dialect == SqlDialect::Postgres => format!("decode('{}', 'hex')", hex(bytes)),
        None => format!("X'{}'", hex(bytes)),
    }
}

/// A value SQLite reads back with the same type and the same bytes
fn sqlite_value(value: &StoredValue) -> String {
    match value {
        StoredValue::Null => "NULL".to_string(),
        StoredValue::Number(text) => text.clone(),
        StoredValue::Text(bytes) => sqlite_text(bytes),
        StoredValue::Blob(bytes) => format!("X'{}'", hex(bytes)),
    }
}

// WHY the hex of a text with a NUL or with bytes that are not UTF-8: SQLite ends the statement at a NUL in it, and
// the file is UTF-8
fn sqlite_text(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(text) if !text.contains('\0') => format!("'{}'", text.replace('\'', "''")),
        _ => format!("CAST(X'{}' AS TEXT)", hex(bytes)),
    }
}

// WHY a check of the letters: a number column of a result may hold a text the server could not turn into a number
fn is_plain_number(text: &str) -> bool {
    !text.is_empty()
        && text
            .chars()
            .all(|letter| letter.is_ascii_digit() || "+-.eE".contains(letter))
}

/// The escapes of mysqldump, so the file imports into MySQL and MariaDB with their default settings
fn sql_text(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for letter in text.chars() {
        match letter {
            '\0' => escaped.push_str("\\0"),
            '\'' => escaped.push_str("\\'"),
            '"' => escaped.push_str("\\\""),
            '\\' => escaped.push_str("\\\\"),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            '\u{1A}' => escaped.push_str("\\Z"),
            other => escaped.push(other),
        }
    }
    escaped
}

fn postgres_text(text: &str) -> String {
    let quoted = text.replace('\'', "''");
    if !text.contains('\\') {
        return format!("'{quoted}'");
    }
    format!("E'{}'", quoted.replace('\\', "\\\\"))
}

/// The text of a value; None: bytes (a binary column, or bytes that are not UTF-8)
fn text_of<'b>(bytes: &'b [u8], kind: &str) -> Option<&'b str> {
    if kind == "binary" {
        return None;
    }
    std::str::from_utf8(bytes).ok()
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02X}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn column(name: &str, kind: &str) -> ColumnInfo {
        ColumnInfo {
            name: name.to_string(),
            kind: kind.to_string(),
            type_name: String::new(),
            base_type: None,
            is_key: false,
            is_nullable: true,
            default_value: None,
            is_auto: false,
            is_generated: false,
            choices: Vec::new(),
        }
    }

    fn export(format: ExportFormat, rows: &[Vec<Option<&[u8]>>]) -> String {
        let columns = vec![
            column("id", "number"),
            column("name, full", "text"),
            column("photo", "binary"),
        ];
        let names = SqlNames {
            table: "`people`".to_string(),
            columns: vec!["`id`".into(), "`name, full`".into(), "`photo`".into()],
            source: "`shop`.`people`".to_string(),
            dialect: SqlDialect::MySql,
            overrides_identity: false,
            structure: String::new(),
            after_rows: String::new(),
        };
        let mut out: Vec<u8> = Vec::new();
        let mut writer = ExportWriter::start(&mut out, format, &columns, names).unwrap();
        for row in rows {
            writer.write_row(row).unwrap();
        }
        assert_eq!(writer.finish().unwrap().rows, rows.len() as u64);
        String::from_utf8(out).unwrap()
    }

    #[test]
    fn a_csv_file_keeps_null_empty_quotes_and_bytes_apart() {
        let rows = vec![
            vec![Some(&b"1"[..]), Some("Ayşe \"A\", İzmir".as_bytes()), None],
            vec![Some(&b"2"[..]), Some(&b""[..]), Some(&[0x89, 0x50][..])],
            vec![Some(&b"3"[..]), None, Some(&b""[..])],
        ];
        let text = export(ExportFormat::Csv, &rows);
        assert_eq!(
            text,
            "\u{FEFF}id,\"name, full\",photo\r\n\
             1,\"Ayşe \"\"A\"\", İzmir\",\r\n\
             2,\"\",0x8950\r\n\
             3,,0x\r\n"
        );
    }

    #[test]
    fn an_sql_file_escapes_its_texts_and_ends_each_insert() {
        let rows: Vec<Vec<Option<&[u8]>>> = (0..ROWS_PER_INSERT + 1)
            .map(|_| vec![Some(&b"7"[..]), Some("it's \\ a\nline".as_bytes()), None])
            .collect();
        let text = export(ExportFormat::Sql, &rows);
        assert!(text.starts_with(&format!(
            "-- Exported by Ozden DB from `shop`.`people`\n{MYSQL_START}"
        )));
        assert!(text.contains(
            "\nINSERT INTO `people` (`id`, `name, full`, `photo`) VALUES\n(7, 'it\\'s \\\\ a\\nline', NULL),\n"
        ));
        assert_eq!(text.matches("INSERT INTO").count(), 2);
        assert!(text.ends_with(&format!("NULL);\n\nINSERT INTO `people` (`id`, `name, full`, `photo`) VALUES\n(7, 'it\\'s \\\\ a\\nline', NULL);\n{MYSQL_END}")));
        let mysql = SqlDialect::MySql;
        assert_eq!(sql_value(Some(&[0x00, 0xFF]), "binary", mysql), "X'00FF'");
        assert_eq!(sql_value(Some(b"12.50"), "number", mysql), "12.50");
        assert_eq!(sql_value(Some(b"abc"), "number", mysql), "'abc'");
        assert_eq!(
            sql_value(Some(b"2026-12-05"), "date", mysql),
            "'2026-12-05'"
        );
    }

    #[test]
    fn an_sql_file_of_sqlite_writes_its_texts_as_sqlite_reads_them() {
        use StoredValue::{Blob, Null, Number, Text};
        assert_eq!(
            sqlite_value(&Text("it's \\ a\nline".as_bytes())),
            "'it''s \\ a\nline'"
        );
        assert_eq!(sqlite_value(&Text(b"a\0b")), "CAST(X'610062' AS TEXT)");
        assert_eq!(sqlite_value(&Text(b"\xFFa")), "CAST(X'FF61' AS TEXT)");
        assert_eq!(sqlite_value(&Text(b"42")), "'42'");
        assert_eq!(sqlite_value(&Number("42".to_string())), "42");
        assert_eq!(sqlite_value(&Number("-1e999".to_string())), "-1e999");
        assert_eq!(sqlite_value(&Blob(b"AB")), "X'4142'");
        assert_eq!(sqlite_value(&Null), "NULL");
    }

    #[test]
    fn an_sql_file_of_postgresql_reads_the_same_with_any_setting() {
        let postgres = SqlDialect::Postgres;
        assert_eq!(
            sql_value(Some(b"it's\nok"), "text", postgres),
            "'it''s\nok'"
        );
        assert_eq!(sql_value(Some(b"a\\b'"), "text", postgres), "E'a\\\\b'''");
        assert_eq!(sql_value(Some(b"12.50"), "number", postgres), "12.50");
        assert_eq!(
            sql_value(Some(&[0x00, 0xFF]), "binary", postgres),
            "decode('00FF', 'hex')"
        );
    }

    #[test]
    fn an_empty_export_is_a_valid_file() {
        assert_eq!(
            export(ExportFormat::Sql, &[]),
            format!("-- Exported by Ozden DB from `shop`.`people`\n{MYSQL_START}{MYSQL_END}")
        );
        assert!(ExportFormat::parse("xls").is_err());
    }
}
