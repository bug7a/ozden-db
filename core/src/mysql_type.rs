// Bismillah
//
// mysql_type.rs - Ozden DB v0.4
// A NEW TYPE OF A MYSQL COLUMN IS TRIED FIRST: the server rounds a number, cuts a time or drops the spaces at the end
// of a text with no error, in a strict sql_mode too, and an ALTER TABLE can not be taken back. So the values go into a
// temporary table, the same ALTER TABLE turns them there into the new type and back, and a value that does not come
// back the same stops the change. WHY an ALTER and not an INSERT ... SELECT: the two do not write a FLOAT, a DECIMAL
// or a JSON in the same way. PostgreSQL does the same in one query (TypeGuard of pg_schema.rs). A text that becomes a
// JSON of MySQL is read here: it keeps a number with a dot as a DOUBLE (123456789.123456789 would be
// 123456789.12345679) and only one value of a key written twice.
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
use crate::json_text::repeated_key_reason;
use crate::mysql::{describe, quote, wait_shortly, LOCKED_TEXT};
use crate::mysql_schema::{column_sql, parse_type, ParsedType, TypeArgs, TEXT_TYPES};
use crate::{ColumnDefault, ColumnDefinition, DbResult};

// The table of the check, seen only by the connection that makes it, and its columns: the text of each value as it was,
// the same number (a FLOAT, a DOUBLE), and the value itself
const TRY_TABLE: &str = "ozden_db_new_type";
const ROW: &str = "`ozden_db_row`";
const READ: &str = "`ozden_db_read`";
const NUMBER: &str = "`ozden_db_number`";
const VALUE: &str = "ozden_db_value";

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
/// The types with a day
const DAY_TYPES: &[&str] = &["date", "datetime", "timestamp"];
/// DECIMAL is DECIMAL(10,0)
const DECIMAL_SIZE: (u64, u64) = (10, 0);
/// A new form of a column, to be tried on its values before the column gets it
#[derive(Debug)]
pub(crate) struct TypeCheck {
    database: String,
    table: String,
    old: ColumnDefinition,
    new: ColumnDefinition,
    old_type: ParsedType,
    new_type: ParsedType,
    /// A text that becomes a JSON of MySQL: its numbers and its keys are checked (MariaDB keeps a JSON as its text)
    becomes_json: bool,
    /// Every value fits into the new type as it is
    keeps_values: bool,
    /// The column takes no NULL any more. WHY checked here: MariaDB (and MySQL without explicit_defaults_for_timestamp)
    /// writes the time of now into each NULL of a TIMESTAMP, with no error in a strict sql_mode too. (A new
    /// AUTO_INCREMENT numbers them: that is what it is for)
    refuses_null: bool,
}

impl TypeCheck {
    /// None: every value of the column, NULL too, fits into its new form as it is
    pub(crate) fn of(
        database: &str,
        table: &str,
        old: &ColumnDefinition,
        new: &ColumnDefinition,
        is_mariadb: bool,
    ) -> DbResult<Option<Self>> {
        let old_type = parse_type(&old.type_name)?;
        let new_type = parse_type(&new.type_name)?;
        let becomes_json = new_type.base == "json" && is_text(&old_type) && !is_mariadb;
        let keeps_values = !becomes_json && keeps_every_value(&old_type, &new_type);
        let refuses_null = old.is_nullable && !new.is_nullable && !new.is_auto;
        if keeps_values && !refuses_null {
            return Ok(None);
        }
        Ok(Some(Self {
            database: database.to_string(),
            table: table.to_string(),
            old: old.clone(),
            new: new.clone(),
            old_type,
            new_type,
            becomes_json,
            keeps_values,
            refuses_null,
        }))
    }

    fn name_of(&self, table: &str) -> String {
        format!("{}.{}", quote(&self.database), quote(table))
    }

    /// The table of the check with the values of the column in their own type
    // WHY a key: a server may refuse a table without one (sql_require_primary_key)
    fn table_statement(&self, collation: &str, backslashes: bool) -> DbResult<String> {
        let collate = if collation.is_empty() {
            String::new()
        } else {
            format!(" COLLATE = {collation}")
        };
        Ok(format!(
            "CREATE TEMPORARY TABLE {} ({ROW} BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY, \
             {READ} LONGBLOB NULL, {NUMBER} DOUBLE NULL, {}){collate}",
            self.name_of(TRY_TABLE),
            column_sql(&plain_column(&self.old, VALUE), backslashes)?
        ))
    }

    fn fill_statement(&self) -> String {
        let name = quote(&self.old.name);
        let number = if is_double(&self.old_type) {
            name.as_str()
        } else {
            "NULL"
        };
        format!(
            "INSERT INTO {} ({READ}, {NUMBER}, {}) SELECT {}, {number}, {name} FROM {} WHERE {name} IS NOT NULL",
            self.name_of(TRY_TABLE),
            quote(VALUE),
            text_of(&name, &self.old_type),
            self.name_of(&self.table)
        )
    }

    /// The change itself, on the table of the check
    fn turn_statement(&self, column: &ColumnDefinition, backslashes: bool) -> DbResult<String> {
        Ok(format!(
            "ALTER TABLE {} MODIFY COLUMN {}",
            self.name_of(TRY_TABLE),
            column_sql(&plain_column(column, VALUE), backslashes)?
        ))
    }

    /// The condition that a value in its new type is not the one it was, where the way back would not tell it or would
    /// be too strict (None: the way back tells it)
    fn changed_in_new_type(&self) -> Option<String> {
        let value = quote(VALUE);
        // WHY: a number made of an ENUM is the place of its value, and it comes back as the value
        if is_choice(&self.old_type) || is_choice(&self.new_type) {
            return Some(format!(
                "NOT ({} <=> {READ})",
                text_of(&value, &self.new_type)
            ));
        }
        // WHY: a JSON keeps every digit of a DECIMAL, but the server writes a very small one through a DOUBLE
        // (-9.999999999999999e-31), and so does everything that reads it
        let is_exact = DECIMAL_TYPES.contains(&self.old_type.base.as_str());
        if self.new_type.base == "json" && is_exact {
            return Some(format!(
                "NOT ({} <=> {READ})",
                text_of(&value, &self.new_type)
            ));
        }
        // WHY: MariaDB reads the 64 bits of a BIT(64) as a number with a sign: its greatest one is the DOUBLE -1
        if self.old_type.base == "bit" && is_double(&self.new_type) {
            return Some(format!("{value} < 0"));
        }
        // WHY: "12.5" in a DECIMAL(8,2) is 12.50, the same number; "0012" is not, its zeros would be lost
        self.is_text_to_number().then(|| {
            let text = format!("CONVERT({READ} USING utf8mb4)");
            format!(
                "NOT CASE WHEN {text} REGEXP '^-?(0|[1-9][0-9]*)([.][0-9]{{1,30}})?$' \
                 THEN CAST({text} AS DECIMAL(65,30)) = {value} ELSE 0 END"
            )
        })
    }

    fn is_text_to_number(&self) -> bool {
        let base = self.new_type.base.as_str();
        let is_exact_number = DECIMAL_TYPES.contains(&base) || WHOLE_TYPES.contains(&base);
        is_exact_number && is_text(&self.old_type) && !is_choice(&self.old_type)
    }

    /// The condition that a value did not come back the same
    fn changed_on_way_back(&self) -> String {
        let value = quote(VALUE);
        // WHY the number: the server writes the text of a DOUBLE with fewer digits than it has
        if is_double(&self.old_type) {
            return format!("NOT ({value} <=> {NUMBER})");
        }
        format!("NOT ({} <=> {READ})", text_of(&value, &self.old_type))
    }

    /// true: the value comes back the same and is still another one in the new type: a TIME gets the day of today (and a
    /// DATETIME of today loses only that), and the bits of a BIT are the codes of letters in a text
    fn is_never_the_same(&self) -> bool {
        let (old, new) = (self.old_type.base.as_str(), self.new_type.base.as_str());
        let is_pair = |one: &dyn Fn(&str) -> bool, other: &dyn Fn(&str) -> bool| {
            (one(old) && other(new)) || (one(new) && other(old))
        };
        let is_text_type = |base: &str| TEXT_TYPES.contains(&base) || base == "json";
        is_pair(&|base| base == "time", &|base| DAY_TYPES.contains(&base))
            || is_pair(&|base| base == "bit", &is_text_type)
    }

    /// Refuses the change when a row of a table meets the condition
    async fn check_count(
        &self,
        conn: &mut Conn,
        table: &str,
        read: &str,
        is_changed: &str,
    ) -> DbResult<()> {
        let sql = format!("SELECT COUNT(*), MIN({read}) FROM {table} WHERE {is_changed}");
        let found: Option<(u64, Option<Vec<u8>>)> =
            conn.query_first(sql).await.map_err(describe)?;
        let (count, example) = found.unwrap_or_default();
        if count == 0 {
            return Ok(());
        }
        Err(changed_values_text(
            &self.new.type_name,
            &self.old.name,
            count,
            &String::from_utf8_lossy(&example.unwrap_or_default()),
        ))
    }

    /// Stops a new type that would change a value of the column (a number rounded, a time cut, spaces lost). The table
    /// is locked after it, so no value comes between the check and the change: call end() after the change.
    pub(crate) async fn run(&self, conn: &mut Conn, backslashes: bool) -> DbResult<()> {
        if self.becomes_json || self.keeps_values {
            self.lock(conn).await?;
            self.check_nulls(conn).await?;
            return match self.becomes_json {
                true => self.check_json_values(conn).await,
                false => Ok(()),
            };
        }
        let collation: Option<Option<String>> = conn
            .exec_first(
                "SELECT TABLE_COLLATION FROM information_schema.TABLES WHERE TABLE_SCHEMA = ? AND TABLE_NAME = ?",
                (&self.database, &self.table),
            )
            .await
            .map_err(describe)?;
        let collation = collation.flatten().unwrap_or_default();
        conn.query_drop(self.table_statement(&collation, backslashes)?)
            .await
            .map_err(|error| {
                format!(
                    "The values of \"{}\" could not be checked before the change: {} Nothing is changed.",
                    self.old.name,
                    describe(error)
                )
            })?;
        self.lock(conn).await?;
        self.check_nulls(conn).await?;
        let name = quote(&self.old.name);
        if self.is_never_the_same() {
            let (table, read) = (self.name_of(&self.table), text_of(&name, &self.old_type));
            return self
                .check_count(conn, &table, &read, &format!("{name} IS NOT NULL"))
                .await;
        }
        let table = self.name_of(TRY_TABLE);
        for statement in [
            self.fill_statement(),
            self.turn_statement(&self.new, backslashes)?,
        ] {
            conn.query_drop(statement)
                .await
                .map_err(|error| self.try_error(error))?;
        }
        if let Some(is_changed) = self.changed_in_new_type() {
            self.check_count(conn, &table, READ, &is_changed).await?;
        }
        if self.is_text_to_number() {
            return Ok(());
        }
        conn.query_drop(self.turn_statement(&self.old, backslashes)?)
            .await
            .map_err(|error| {
                format!(
                    "\"{}\" can not become {}: a value of it would be another one ({}). Nothing is changed.",
                    self.old.name,
                    self.new.type_name,
                    self.in_own_words(describe(error)).trim_end_matches('.')
                )
            })?;
        self.check_count(conn, &table, READ, &self.changed_on_way_back())
            .await
    }

    /// No value comes between the check and the change
    // WHY another error of it is not one of the change: a user without the right to lock (or a cluster that has no LOCK
    // TABLES) changes the table as before, only the short time between the check and the change is open
    async fn lock(&self, conn: &mut Conn) -> DbResult<()> {
        let sql = format!("LOCK TABLES {} WRITE", self.name_of(&self.table));
        match wait_shortly(conn, &sql).await {
            Err(error) if error == LOCKED_TEXT => Err(error),
            _ => Ok(()),
        }
    }

    async fn check_nulls(&self, conn: &mut Conn) -> DbResult<()> {
        if !self.refuses_null {
            return Ok(());
        }
        let table = self.name_of(&self.table);
        let sql = format!(
            "SELECT COUNT(*) FROM {table} WHERE {} IS NULL",
            quote(&self.old.name)
        );
        let count: u64 = conn.query_first(sql).await.map_err(describe)?.unwrap_or(0);
        if count == 0 {
            return Ok(());
        }
        Err(format!(
            "\"{}\" is NULL in {count} {}: write a value there before the column takes no NULL. Nothing is changed.",
            self.old.name,
            if count == 1 { "row" } else { "rows" }
        ))
    }

    /// An error of the server about the table of the check, with the name of the column of the person
    fn in_own_words(&self, error: String) -> String {
        error.replace(VALUE, &self.old.name)
    }

    fn try_error(&self, error: mysql_async::Error) -> String {
        format!("{} Nothing is changed.", self.in_own_words(describe(error)))
    }

    /// Stops a text that would become a JSON with another number, or without a value of a key written twice. WHY every
    /// row is read: no expression of the server finds such a key, and ALTER TABLE reads every row as well
    async fn check_json_values(&self, conn: &mut Conn) -> DbResult<()> {
        let table = self.name_of(&self.table);
        let name = quote(&self.old.name);
        let sql =
            format!("SELECT CONVERT({name} USING utf8mb4) FROM {table} WHERE {name} IS NOT NULL");
        let count_changed = |(count, example): (u64, String), (text,): (String,)| {
            if changed_json(&text).is_none() {
                return (count, example);
            }
            let example = if count == 0 { text } else { example };
            (count + 1, example)
        };
        let (count, example) = conn
            .exec_fold(sql, (), (0u64, String::new()), count_changed)
            .await
            .map_err(|error| format!("{} Nothing is changed.", describe(error)))?;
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

    /// The lock and the table of the check go, whatever happened: the connection goes back to the pool
    pub(crate) async fn end(&self, conn: &mut Conn) {
        let _ = conn.query_drop("UNLOCK TABLES").await;
        let sql = format!("DROP TEMPORARY TABLE IF EXISTS {}", self.name_of(TRY_TABLE));
        let _ = conn.query_drop(sql).await;
    }
}

/// Why a JSON column of MySQL would keep another JSON than the text: a number, or a key written twice
pub(crate) fn changed_json(text: &str) -> Option<String> {
    changed_json_number(text).or_else(|| repeated_key_reason(text, "a JSON of MySQL"))
}

/// A number with a dot or past 64 bits is a DOUBLE in a JSON of MySQL: 123456789.123456789 is 123456789.12345679
fn changed_json_number(text: &str) -> Option<String> {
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
    !has_digits_of_double(written)
}

/// true: the DOUBLE nearest to a number is written with the same digits
pub(crate) fn has_digits_of_double(written: &str) -> bool {
    let Ok(number) = written.parse::<f64>() else {
        return false;
    };
    // WHY {:e}: the shortest digits that name the same DOUBLE, the ones MySQL writes too
    number.is_finite() && decimal_parts(written) == decimal_parts(&format!("{number:e}"))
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

fn is_double(parsed: &ParsedType) -> bool {
    ["float", "double", "real"].contains(&parsed.base.as_str())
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
    // WHY a text as JSON: the server writes it with its own spaces, the same JSON, and refuses a text that is not one
    if old == new || (new.base == "json" && is_text(old) && !is_choice(old)) {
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
