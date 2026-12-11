// Bismillah
//
// mysql_type.rs - Ozden DB v0.4
// A NEW TYPE OF A MYSQL COLUMN IS TRIED FIRST: the server rounds a number, cuts a time or drops the spaces at the end
// of a text with no error, in a strict sql_mode too, and an ALTER TABLE can not be taken back. So each value is written
// into the new type and back in two temporary tables (the server makes the change itself, no rule of it is copied
// here), and a value that does not come back the same stops the change. PostgreSQL does the same in one query
// (TypeGuard of pg_schema.rs). A text that becomes a JSON of MySQL is checked for its numbers: it keeps a number with
// a dot as a DOUBLE, and 123456789.123456789 would be 123456789.12345679.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use mysql_async::prelude::Queryable;
use mysql_async::Conn;

use crate::grid::changed_values_text;
use crate::mysql::{describe, quote};
use crate::mysql_schema::{column_sql, parse_type, ParsedType, TypeArgs, TEXT_TYPES};
use crate::{ColumnDefault, ColumnDefinition, ColumnInfo, DbResult};

// The tables of the check, seen only by the connection that makes them, and their columns
const NEW_TABLE: &str = "ozden_db_new_type";
const BACK_TABLE: &str = "ozden_db_old_type";
const ROW: &str = "`ozden_db_row`";
const READ: &str = "`ozden_db_read`";
const BACK: &str = "`ozden_db_back`";

/// The whole numbers, from the smallest
const WHOLE_TYPES: &[&str] = &["tinyint", "smallint", "mediumint", "int", "bigint"];
const DECIMAL_TYPES: &[&str] = &["decimal", "dec", "numeric", "fixed"];
const BYTE_TYPES: &[&str] = &[
    "bit",
    "binary",
    "varbinary",
    "tinyblob",
    "blob",
    "mediumblob",
    "longblob",
];
/// DECIMAL is DECIMAL(10,0)
const DECIMAL_SIZE: (u64, u64) = (10, 0);
/// A number a DOUBLE may not keep: with a dot or an exponent and 16 digits or more, or a whole number past 64 bits.
/// WHY only a sieve: most of them are kept (3.141592653589793 is the DOUBLE it names), and a number in a text of the
/// JSON is no number of it; json_numbers_of and is_changed_by_double decide.
const LONG_NUMBER: &str =
    r"(?<![0-9.])(?:(?=[0-9]*[.eE])(?=(?:[0-9][.]?){16})|[0-9]{20}|(?<=-)[0-9]{19})";
/// The longest text LONG_NUMBER sieves on the server (bytes); a longer one is read whole. WHY: MySQL stops a regular
/// expression after regexp_time_limit (32 by default): LONG_NUMBER ran out of it at 50,000 letters, a REGEXP of
/// [0-9]{8} at 8 MB (Error 3699), and the change of a valid JSON with a long text in it was refused
const SIEVED_BYTES: u64 = 8192;
/// The errors of a regular expression that ran out of its time or of its stack (regexp_stack_limit)
const REGEXP_LIMIT_ERRORS: [u16; 2] = [3698, 3699];

/// A new type of a column, to be tried on its values before the column gets it
#[derive(Debug)]
pub(crate) struct TypeCheck {
    database: String,
    table: String,
    old: ColumnDefinition,
    new: ColumnDefinition,
    old_type: ParsedType,
    new_type: ParsedType,
    /// A text that becomes a JSON of MySQL: its numbers are checked (MariaDB keeps a JSON as its text)
    checks_json_numbers: bool,
}

impl TypeCheck {
    /// None: the new form of the column keeps its type, or every value fits into the new one as it is
    pub(crate) fn of(
        database: &str,
        table: &str,
        old: &ColumnDefinition,
        new: &ColumnDefinition,
        is_mariadb: bool,
    ) -> DbResult<Option<Self>> {
        let old_type = parse_type(&old.type_name)?;
        let new_type = parse_type(&new.type_name)?;
        let checks_json_numbers = new_type.base == "json" && is_text(&old_type) && !is_mariadb;
        if !checks_json_numbers && keeps_every_value(&old_type, &new_type) {
            return Ok(None);
        }
        Ok(Some(Self {
            database: database.to_string(),
            table: table.to_string(),
            old: old.clone(),
            new: new.clone(),
            old_type,
            new_type,
            checks_json_numbers,
        }))
    }

    fn name_of(&self, table: &str) -> String {
        format!("{}.{}", quote(&self.database), quote(table))
    }

    /// The tables of the check: each value as the new type keeps it, and that one read back by the old type
    // WHY two: the two texts of a long VARCHAR do not fit into one row of a table (65 535 bytes). WHY a key: a server
    // may refuse a table without one (sql_require_primary_key).
    fn table_statements(&self, collation: &str, backslashes: bool) -> DbResult<Vec<String>> {
        let new_column = plain_column(&self.new, &self.old.name);
        let back_column = plain_column(&self.old, BACK.trim_matches('`'));
        let collate = if collation.is_empty() {
            String::new()
        } else {
            format!(" COLLATE = {collation}")
        };
        Ok(vec![
            format!(
                "CREATE TEMPORARY TABLE {} ({ROW} BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY, \
                 {READ} LONGBLOB NULL, {}){collate}",
                self.name_of(NEW_TABLE),
                column_sql(&new_column, backslashes)?
            ),
            format!(
                "CREATE TEMPORARY TABLE {} ({ROW} BIGINT UNSIGNED NOT NULL PRIMARY KEY, {}){collate}",
                self.name_of(BACK_TABLE),
                column_sql(&back_column, backslashes)?
            ),
        ])
    }

    /// Every value written into the new type (a value it can not take is an error, as in the change itself), then back
    // WHY IGNORE on the way back: a value the old type does not take is only a value that does not come back the same
    fn fill_statements(&self) -> Vec<String> {
        let name = quote(&self.old.name);
        let new_table = self.name_of(NEW_TABLE);
        vec![
            format!(
                "INSERT INTO {new_table} ({READ}, {name}) SELECT {}, {name} FROM {} WHERE {name} IS NOT NULL",
                text_of(&name, &self.old_type),
                self.name_of(&self.table)
            ),
            format!(
                "INSERT IGNORE INTO {} ({ROW}, {BACK}) SELECT {ROW}, {name} FROM {new_table}",
                self.name_of(BACK_TABLE)
            ),
        ]
    }

    /// The count of the values that do not come back the same, and one of them
    fn count_sql(&self) -> String {
        let new_value = format!("n.{}", quote(&self.old.name));
        let read = format!("n.{READ}");
        let back = format!("b.{BACK}");
        let mut is_changed = format!("NOT ({} <=> {read})", text_of(&back, &self.old_type));
        // WHY the new value too: a number made of an ENUM is the place of its value, and it comes back as the value
        if is_choice(&self.old_type) || is_choice(&self.new_type) {
            let shown = text_of(&new_value, &self.new_type);
            is_changed = format!("({is_changed} OR NOT ({shown} <=> {read}))");
        }
        // WHY: "12.5" in a DECIMAL(8,2) is 12.50, the same number; "0012" is not, its zeros would be lost
        let is_exact_number = DECIMAL_TYPES.contains(&self.new_type.base.as_str())
            || WHOLE_TYPES.contains(&self.new_type.base.as_str());
        if is_exact_number && is_text(&self.old_type) && !is_choice(&self.old_type) {
            let text = format!("CONVERT({read} USING utf8mb4)");
            is_changed = format!(
                "{is_changed} AND NOT ({text} REGEXP '^-?(0|[1-9][0-9]*)([.][0-9]{{1,30}})?$' \
                 AND CAST({text} AS DECIMAL(65,30)) = {new_value})"
            );
        }
        format!(
            "SELECT COUNT(*), MIN({read}) FROM {} n JOIN {} b ON b.{ROW} = n.{ROW} WHERE {is_changed}",
            self.name_of(NEW_TABLE),
            self.name_of(BACK_TABLE)
        )
    }

    /// Stops a new type that would change a value of the column (a number rounded, a time cut, spaces lost). The table
    /// is locked after it, so no value comes between the check and the change: call end() after the change.
    pub(crate) async fn run(&self, conn: &mut Conn, backslashes: bool) -> DbResult<()> {
        if self.checks_json_numbers {
            return self.check_json_numbers(conn).await;
        }
        let collation: Option<Option<String>> = conn
            .exec_first(
                "SELECT TABLE_COLLATION FROM information_schema.TABLES WHERE TABLE_SCHEMA = ? AND TABLE_NAME = ?",
                (&self.database, &self.table),
            )
            .await
            .map_err(describe)?;
        let collation = collation.flatten().unwrap_or_default();
        for statement in self.table_statements(&collation, backslashes)? {
            conn.query_drop(statement).await.map_err(|error| {
                format!(
                    "The values of \"{}\" could not be checked before the change: {} Nothing is changed.",
                    self.old.name,
                    describe(error)
                )
            })?;
        }
        // WHY an error of it is not one of the change: a user without the right to lock (or a cluster that has no
        // LOCK TABLES) changes the table as before, only the short time between the check and the change is open
        let _ = conn
            .query_drop(format!("LOCK TABLES {} WRITE", self.name_of(&self.table)))
            .await;
        for statement in self.fill_statements() {
            conn.query_drop(statement)
                .await
                .map_err(|error| format!("{} Nothing is changed.", describe(error)))?;
        }
        let found: Option<(u64, Option<Vec<u8>>)> =
            conn.query_first(self.count_sql()).await.map_err(describe)?;
        let (count, example) = found.unwrap_or_default();
        if count == 0 {
            return Ok(());
        }
        let example = example.unwrap_or_default();
        Err(changed_values_text(
            &self.new.type_name,
            &self.old.name,
            count,
            &String::from_utf8_lossy(&example),
        ))
    }

    /// Stops a text that would become a JSON with a number another one: the rows with a long number (LONG_NUMBER, on
    /// the server) and the long texts are read, and each long number of them is tried as a DOUBLE
    async fn check_json_numbers(&self, conn: &mut Conn) -> DbResult<()> {
        let table = self.name_of(&self.table);
        let _ = conn.query_drop(format!("LOCK TABLES {table} WRITE")).await;
        let name = quote(&self.old.name);
        let every_row =
            format!("SELECT CONVERT({name} USING utf8mb4) FROM {table} WHERE {name} IS NOT NULL");
        // WHY OR in this order: MySQL tries the REGEXP only on a text that is not long
        let sieved = format!(
            "{every_row} AND (LENGTH({name}) > {SIEVED_BYTES} OR CONVERT({name} USING utf8mb4) REGEXP ?)"
        );
        let found = match changed_json_numbers(conn, sieved, (LONG_NUMBER,)).await {
            Err(mysql_async::Error::Server(error)) if REGEXP_LIMIT_ERRORS.contains(&error.code) => {
                changed_json_numbers(conn, every_row, ()).await
            }
            other => other,
        };
        let (count, example) =
            found.map_err(|error| format!("{} Nothing is changed.", describe(error)))?;
        if count == 0 {
            return Ok(());
        }
        Err(changed_values_text(
            &self.new.type_name,
            &self.old.name,
            count,
            &example,
        ))
    }

    /// The lock and the tables of the check go, whatever happened: the connection goes back to the pool
    pub(crate) async fn end(&self, conn: &mut Conn) {
        let _ = conn.query_drop("UNLOCK TABLES").await;
        for table in [NEW_TABLE, BACK_TABLE] {
            let sql = format!("DROP TEMPORARY TABLE IF EXISTS {}", self.name_of(table));
            let _ = conn.query_drop(sql).await;
        }
    }
}

/// The rows of sql (one text each) with a number a JSON would change: their count and the first of them
async fn changed_json_numbers(
    conn: &mut Conn,
    sql: String,
    params: impl Into<mysql_async::Params> + Send,
) -> Result<(u64, String), mysql_async::Error> {
    conn.exec_fold(
        sql,
        params,
        (0u64, String::new()),
        |(count, example), (text,): (String,)| {
            if !json_numbers_of(&text).any(is_changed_by_double) {
                return (count, example);
            }
            let example = if count == 0 { text } else { example };
            (count + 1, example)
        },
    )
    .await
}

/// Why a JSON column of MySQL would keep another number than one of the JSON text (None: it keeps them all; a JSON of
/// MariaDB is a text and keeps them too). WHY: a number with a dot or past 64 bits is a DOUBLE there, with no error
/// in a strict sql_mode: a Save or an import would say it wrote 123456789.123456789 and keep 123456789.12345679
pub(crate) fn changed_json_number(column: &ColumnInfo, text: &str) -> Option<String> {
    if !column.type_name.eq_ignore_ascii_case("json") {
        return None;
    }
    let written = json_numbers_of(text).find(|number| is_changed_by_double(number))?;
    let kept = match written.parse::<f64>() {
        Ok(number) if number.is_finite() => number,
        _ => return Some(format!("a JSON of MySQL can not keep the number {written}")),
    };
    let size = kept.abs();
    let kept = match size != 0.0 && !(1e-5..1e16).contains(&size) {
        true => format!("{kept:e}"),
        false => format!("{kept}"),
    };
    Some(format!(
        "a JSON of MySQL keeps the number {written} as {kept}: write it as a text, \"{written}\", to keep its digits"
    ))
}

/// The numbers of a JSON written as a text (not the ones in its texts), as they are written
fn json_numbers_of(text: &str) -> impl Iterator<Item = &str> {
    let bytes = text.as_bytes();
    let mut place = 0;
    std::iter::from_fn(move || {
        while place < bytes.len() {
            let letter = bytes[place];
            if letter == b'"' {
                place += 1;
                while place < bytes.len() && bytes[place] != b'"' {
                    place += if bytes[place] == b'\\' { 2 } else { 1 };
                }
                place += 1;
                continue;
            }
            if letter == b'-' || letter.is_ascii_digit() {
                let start = place;
                place += 1;
                while place < bytes.len()
                    && (bytes[place].is_ascii_digit() || b".eE+-".contains(&bytes[place]))
                {
                    place += 1;
                }
                return Some(&text[start..place]);
            }
            place += 1;
        }
        None
    })
}

/// true: a JSON of MySQL would keep another number than the one written: a number with a dot or past 64 bits is a
/// DOUBLE, and the DOUBLE nearest to 123456789.123456789 is 123456789.12345679
fn is_changed_by_double(written: &str) -> bool {
    let is_whole = !written.contains(['.', 'e', 'E']);
    if is_whole && (written.parse::<i64>().is_ok() || written.parse::<u64>().is_ok()) {
        return false;
    }
    let Ok(number) = written.parse::<f64>() else {
        return true;
    };
    // WHY {:e}: the shortest digits that name the same DOUBLE, the ones MySQL writes too
    !number.is_finite() || decimal_parts(written) != decimal_parts(&format!("{number:e}"))
}

/// A number as its sign, its digits without the zeros at both ends, and the place of its dot: 0.digits x 10^power
/// ("12.50" and "1.25e1" are (false, "125", 2)); None: it is no number
fn decimal_parts(text: &str) -> Option<(bool, String, i64)> {
    let (is_negative, unsigned) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let (mantissa, exponent) = match unsigned.find(['e', 'E']) {
        Some(place) => (
            &unsigned[..place],
            unsigned[place + 1..].parse::<i64>().ok()?,
        ),
        None => (unsigned, 0),
    };
    let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let digits = format!("{whole}{fraction}");
    let without_leading = digits.trim_start_matches('0');
    let significant = without_leading.trim_end_matches('0');
    if significant.is_empty() {
        return Some((false, String::new(), 0));
    }
    let leading = (digits.len() - without_leading.len()) as i64;
    let power = exponent
        .saturating_add(whole.len() as i64)
        .saturating_sub(leading);
    Some((is_negative, significant.to_string(), power))
}

/// A column with the type of another one and nothing else of it
fn plain_column(column: &ColumnDefinition, name: &str) -> ColumnDefinition {
    ColumnDefinition {
        name: name.to_string(),
        type_name: column.type_name.clone(),
        is_nullable: true,
        default: ColumnDefault::Null,
        is_auto: false,
        on_update: String::new(),
        comment: String::new(),
        charset: column.charset.clone(),
        collation: column.collation.clone(),
    }
}

fn is_text(parsed: &ParsedType) -> bool {
    TEXT_TYPES.contains(&parsed.base.as_str())
}

/// An ENUM or a SET: a value of a list, kept as its place in it
fn is_choice(parsed: &ParsedType) -> bool {
    matches!(parsed.args, TypeArgs::Values(_))
}

/// A value as the bytes of its text, to be compared letter by letter
fn text_of(value: &str, parsed: &ParsedType) -> String {
    let base = parsed.base.as_str();
    if is_text(parsed) {
        return format!("CAST(CONVERT({value} USING utf8mb4) AS BINARY)");
    }
    if BYTE_TYPES.contains(&base) {
        return format!("CAST({value} AS BINARY)");
    }
    // WHY + 0e0: the server writes a FLOAT with 6 digits, and a DOUBLE with all it has
    if base == "float" {
        return format!("CAST(CAST({value} + 0e0 AS CHAR) AS BINARY)");
    }
    format!("CAST(CAST({value} AS CHAR) AS BINARY)")
}

fn numbers_of(parsed: &ParsedType) -> Vec<u64> {
    match &parsed.args {
        TypeArgs::Numbers(text) => text.split(',').filter_map(|n| n.parse().ok()).collect(),
        _ => Vec::new(),
    }
}

fn decimal_size(parsed: &ParsedType) -> (u64, u64) {
    match numbers_of(parsed)[..] {
        [digits, fraction] => (digits, fraction),
        [digits] => (digits, 0),
        _ => DECIMAL_SIZE,
    }
}

/// true: every value of the old type is the same one in the new type, so a long table is not read for nothing. false
/// when it is not sure: the values are then tried.
fn keeps_every_value(old: &ParsedType, new: &ParsedType) -> bool {
    // WHY JSON: the server writes it with its own spaces, the same JSON, and refuses a text that is not one
    if old == new || new.base == "json" {
        return true;
    }
    if old.words != new.words {
        return false;
    }
    let place = |parsed: &ParsedType| WHOLE_TYPES.iter().position(|base| *base == parsed.base);
    if let (Some(from), Some(to)) = (place(old), place(new)) {
        return from <= to;
    }
    let (old_size, new_size) = (numbers_of(old), numbers_of(new));
    match (old.base.as_str(), new.base.as_str()) {
        ("decimal", "decimal") => {
            let (from, to) = (decimal_size(old), decimal_size(new));
            to.1 >= from.1 && to.0.saturating_sub(to.1) >= from.0.saturating_sub(from.1)
        }
        ("varchar", "varchar") | ("char", "char" | "varchar") | ("varbinary", "varbinary") => {
            !old_size.is_empty() && new_size >= old_size
        }
        ("datetime", "datetime") | ("timestamp", "timestamp") | ("time", "time") => {
            new_size.first().unwrap_or(&0) >= old_size.first().unwrap_or(&0)
        }
        ("char" | "varchar" | "tinytext" | "text", "text" | "mediumtext" | "longtext")
        | ("mediumtext", "longtext") => new_size.is_empty(),
        ("enum", "enum") | ("set", "set") => match (&old.args, &new.args) {
            (TypeArgs::Values(from), TypeArgs::Values(to)) => {
                from.iter().all(|value| to.contains(value))
            }
            _ => false,
        },
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keeps(old: &str, new: &str) -> bool {
        keeps_every_value(&parse_type(old).unwrap(), &parse_type(new).unwrap())
    }

    #[test]
    fn a_number_a_double_would_change_is_found() {
        let text =
            r#"{"a": 123456789.123456789, "b": "1.23456789123456789", "c\"": [-1.5e-3, 1e20]}"#;
        let numbers: Vec<&str> = json_numbers_of(text).collect();
        assert_eq!(numbers, vec!["123456789.123456789", "-1.5e-3", "1e20"]);
        for written in [
            "123456789.123456789",
            "3.1415926535897932",
            "12345678901234567890123",
            "-9999999999999999999",
            "1e400",
        ] {
            assert!(is_changed_by_double(written), "{written}");
        }
        for written in [
            "3.141592653589793",
            "0.30000000000000004",
            "1234567890123456789",
            "18446744073709551615",
            "-9223372036854775808",
            "100000000000000000000",
            "12.50",
            "-0.0",
            "1.7976931348623157e308",
        ] {
            assert!(!is_changed_by_double(written), "{written}");
        }
    }

    #[test]
    fn only_a_type_that_may_lose_something_is_tried() {
        for (old, new) in [
            ("int(11)", "int"),
            ("int unsigned", "bigint unsigned"),
            ("varchar(80)", "varchar(120)"),
            ("varchar(80)", "text"),
            ("char(3)", "varchar(3)"),
            ("decimal(8,2)", "decimal(10,4)"),
            ("decimal(8)", "decimal(9,1)"),
            ("datetime", "datetime(3)"),
            ("enum('a','b')", "enum('b','c','a')"),
            ("text", "json"),
            ("text", "longtext"),
        ] {
            assert!(keeps(old, new), "{old} as {new}");
        }
        for (old, new) in [
            ("bigint", "int"),
            ("int", "int unsigned"),
            ("varchar(80)", "varchar(20)"),
            ("varchar(80)", "char(80)"),
            ("longtext", "text"),
            ("decimal(8,3)", "decimal(8,2)"),
            ("decimal(8,2)", "decimal(8,3)"),
            ("decimal(8,2)", "int"),
            ("datetime(3)", "datetime"),
            ("double", "float"),
            ("enum('a','b')", "enum('a')"),
            ("enum('a','b')", "int"),
            ("binary(4)", "binary(8)"),
        ] {
            assert!(!keeps(old, new), "{old} as {new}");
        }
    }
}
