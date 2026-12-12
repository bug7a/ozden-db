// Bismillah
//
// mysql_kept.rs - Ozden DB v0.4
// WHAT THE SERVER DOES NOT GIVE AS IT IS FOR A FILE (mysql_dump.rs), found by asking it: the default of a FLOAT (shown with 6
// digits) is read exactly and written so; a stored column that depends on the time zone and a JSON with an exact decimal
// or a date in it can not be written again as they are, so the rows that will differ are counted and said.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::dump::Progress;
use crate::export::{export_columns, hex, ExportFormat};
use crate::mysql::{describe, is_short_float, quote, shortest_float};
use crate::mysql_schema::{significant_digits, FLOAT_SHOWN_DIGITS};
use crate::{ColumnInfo, DbResult, TableInfo};
use mysql_async::prelude::Queryable;
use mysql_async::Conn;

const GENERATED: &str = " GENERATED ALWAYS AS (";
const STORED: &str = ") STORED";
/// The functions that read a time of the session, also without a TIMESTAMP column
const ZONE_FUNCTIONS: &[&str] = &["from_unixtime(", "unix_timestamp("];

// *** THE BYTES OF A STATEMENT

/// A statement of SHOW CREATE as a text. WHY not read as one: MariaDB writes a default of bytes (BINARY, BLOB) as the bytes
/// themselves between its quotes, and they are no text: such a default is written as X'00FF'. None: bytes elsewhere too
pub(crate) fn made_text(bytes: Vec<u8>) -> Option<String> {
    let bytes = match String::from_utf8(bytes) {
        Ok(text) => return Some(text),
        Err(error) => error.into_bytes(),
    };
    let mut written = Vec::with_capacity(bytes.len());
    let mut place = 0;
    while place < bytes.len() {
        let quote = bytes[place];
        if quote != b'\'' && quote != b'`' {
            written.push(quote);
            place += 1;
            continue;
        }
        let end = end_of_quoted(&bytes, place);
        let quoted = &bytes[place..end];
        if quote == b'\'' && std::str::from_utf8(quoted).is_err() {
            let value = bytes_of_quoted(quoted);
            written.extend_from_slice(format!("X'{}'", hex(&value)).as_bytes());
        } else {
            written.extend_from_slice(quoted);
        }
        place = end;
    }
    String::from_utf8(written).ok()
}

/// The place after the text or the name in quotes that begins at start (a quote in it is written twice)
fn end_of_quoted(bytes: &[u8], start: usize) -> usize {
    let quote = bytes[start];
    let mut place = start + 1;
    while place < bytes.len() {
        if bytes[place] == b'\\' && quote == b'\'' {
            place += 2;
        } else if bytes[place] != quote {
            place += 1;
        } else if bytes.get(place + 1) == Some(&quote) {
            place += 2;
        } else {
            return place + 1;
        }
    }
    bytes.len()
}

/// 'a''b\0' -> its bytes
fn bytes_of_quoted(quoted: &[u8]) -> Vec<u8> {
    let inner = &quoted[1..quoted.len() - 1];
    let mut bytes = Vec::with_capacity(inner.len());
    let mut place = 0;
    while place < inner.len() {
        let (byte, next) = (inner[place], inner.get(place + 1));
        match (byte, next) {
            (b'\\', Some(letter)) => bytes.push(match letter {
                b'0' => 0,
                b'n' => b'\n',
                b'r' => b'\r',
                b't' => b'\t',
                b'Z' => 0x1A,
                other => *other,
            }),
            (b'\'', Some(b'\'')) => bytes.push(b'\''),
            _ => {
                bytes.push(byte);
                place += 1;
                continue;
            }
        }
        place += 2;
    }
    bytes
}

// *** THE DEFAULTS

/// The statement of a table with the exact defaults of its FLOAT columns. notes: the ones the server does not tell
pub(crate) async fn with_exact_defaults(
    conn: &mut Conn,
    info: &TableInfo,
    mut made: String,
    notes: &mut Vec<String>,
) -> DbResult<String> {
    for column in info.columns.iter().filter(|column| is_short_float(column)) {
        let shown = column.default_value.as_deref().unwrap_or_default();
        let is_number = shown.parse::<f64>().is_ok();
        if !is_number || significant_digits(shown) < FLOAT_SHOWN_DIGITS {
            continue;
        }
        let exact = read_default(conn, info, &column.name).await?;
        let written = exact.and_then(|exact| with_default(&made, &column.name, shown, &exact));
        match written {
            Some(written) => made = written,
            None => notes.push(format!(
                "The default of {} of {} is {shown} in the file: the server shows it with 6 digits, so look whether it has more.",
                column.name, info.table
            )),
        }
    }
    Ok(made)
}

/// WHY two ways: a column that takes no NULL gives its default only beside a row, the other one without any row too
async fn read_default(conn: &mut Conn, info: &TableInfo, column: &str) -> DbResult<Option<String>> {
    let term = format!("DEFAULT(t.{}) * 1E0", quote(column));
    let table = quote(&info.table);
    for sql in [
        format!("SELECT {term} FROM (SELECT 1 AS n) one LEFT JOIN {table} t ON FALSE"),
        format!("SELECT {term} FROM {table} t LIMIT 1"),
    ] {
        let found: Option<Option<String>> = conn.query_first(sql).await.map_err(describe)?;
        if let Some(exact) = found.flatten() {
            return Ok(shortest_float(&exact));
        }
    }
    Ok(None)
}

/// The statement with another default of a column (MySQL writes it as '1.23457', MariaDB as 1.23457)
fn with_default(made: &str, column: &str, shown: &str, exact: &str) -> Option<String> {
    let (start, line) = line_of(made, column)?;
    let old = [format!(" DEFAULT '{shown}'"), format!(" DEFAULT {shown}")];
    let (place, old) = old
        .iter()
        .find_map(|old| line.find(old.as_str()).map(|place| (start + place, old)))?;
    Some(format!(
        "{} DEFAULT '{exact}'{}",
        &made[..place],
        &made[place + old.len()..]
    ))
}

/// The line of a column in SHOW CREATE TABLE, and where it begins
fn line_of<'a>(made: &'a str, column: &str) -> Option<(usize, &'a str)> {
    let start = made.find(&format!("\n  {} ", quote(column)))? + 1;
    let line = &made[start..];
    Some((start, line.lines().next().unwrap_or(line)))
}

// *** THE VALUES

/// What the rows of a table lose on their way through the file
pub(crate) async fn note_changed_values(
    conn: &mut Conn,
    info: &TableInfo,
    made: &str,
    progress: &Progress,
    notes: &mut Vec<String>,
) -> DbResult<()> {
    for (column, value) in zone_columns(info, made) {
        let sql = changed_sql(info, column, value);
        let changed = match sql {
            Some(sql) => count(conn, &sql, progress).await?,
            None => None,
        };
        let many = match changed {
            Some(0) => continue,
            Some(1) => "1 row gets another value there".to_string(),
            Some(count) => format!("{count} rows get another value there"),
            None => "a value may be another one there".to_string(),
        };
        notes.push(format!(
            "The stored values of {} of {} depend on the time zone of the session that wrote them, and the file is read in \
             UTC: {many}.",
            column.name, info.table
        ));
    }
    let documents = export_columns(info, ExportFormat::Sql);
    for column in documents
        .iter()
        .filter(|column| column.type_name.eq_ignore_ascii_case("json"))
    {
        let name = quote(&column.name);
        let sql = format!(
            "SELECT COUNT(*) FROM {} WHERE NOT (CAST(CAST({name} AS CHAR) AS JSON) = {name})",
            quote(&info.table)
        );
        if let Some(changed) = count(conn, &sql, progress)
            .await?
            .filter(|count| *count > 0)
        {
            let rows = if changed == 1 { "row has" } else { "rows have" };
            notes.push(format!(
                "{changed} {rows} a value in {} of {} that the text of a JSON has no type for (an exact decimal, a date or \
                 bytes that SQL put there): read back, it is a number that may be rounded, or a text.",
                column.name, info.table
            ));
        }
    }
    Ok(())
}

/// None: the server refuses the question
async fn count(conn: &mut Conn, sql: &str, progress: &Progress) -> DbResult<Option<u64>> {
    let counted: Result<Option<u64>, _> = conn.query_first(sql).await;
    progress.check()?;
    match counted {
        Ok(counted) => Ok(counted),
        Err(mysql_async::Error::Server(_)) => Ok(None),
        Err(error) => Err(describe(error)),
    }
}

/// The stored columns whose value depends on the time zone of the session that wrote the row, each with its expression
fn zone_columns<'a>(info: &'a TableInfo, made: &'a str) -> Vec<(&'a ColumnInfo, &'a str)> {
    let is_moment = |column: &ColumnInfo| column.type_name.to_lowercase().starts_with("timestamp");
    let moments: Vec<String> = info
        .columns
        .iter()
        .filter(|column| is_moment(column))
        .map(|column| quote(&column.name))
        .collect();
    let mut found = Vec::new();
    for column in info.columns.iter().filter(|column| column.is_generated) {
        let Some(value) = line_of(made, &column.name).and_then(|(_, line)| stored_value(line))
        else {
            continue;
        };
        let lower = value.to_lowercase();
        let depends = is_moment(column)
            || moments.iter().any(|name| value.contains(name))
            || ZONE_FUNCTIONS.iter().any(|name| lower.contains(name));
        if depends {
            found.push((column, value));
        }
    }
    found
}

/// The expression of a stored column in its line of SHOW CREATE TABLE
fn stored_value(line: &str) -> Option<&str> {
    let (_, value) = line.split_once(GENERATED)?;
    value.split_once(STORED).map(|(value, _)| value)
}

/// The count of the rows whose stored value is not the one of now, in the zone of the file; None: a type that is not
/// compared. WHY a CAST: the expression gives a value of another type than the one the column keeps
fn changed_sql(info: &TableInfo, column: &ColumnInfo, value: &str) -> Option<String> {
    let type_name = column.type_name.to_lowercase();
    let (word, rest) = match type_name.find(['(', ' ']) {
        Some(end) => type_name.split_at(end),
        None => (type_name.as_str(), ""),
    };
    let size = rest
        .strip_prefix('(')
        .and_then(|rest| rest.split_once(')'))
        .map(|(size, _)| format!("({size})"))
        .unwrap_or_default();
    let kept_as = match word {
        "tinyint" | "smallint" | "mediumint" | "int" | "bigint" | "year" => {
            let sign = if rest.contains("unsigned") {
                "UNSIGNED"
            } else {
                "SIGNED"
            };
            sign.to_string()
        }
        "date" => "DATE".to_string(),
        "datetime" | "timestamp" => format!("DATETIME{size}"),
        "time" => format!("TIME{size}"),
        "decimal" => format!("DECIMAL{size}"),
        "char" | "varchar" | "tinytext" | "text" | "mediumtext" | "longtext" => "CHAR".to_string(),
        _ => return None,
    };
    Some(format!(
        "SELECT COUNT(*) FROM {} WHERE NOT (CAST({} AS {kept_as}) <=> CAST(({value}) AS {kept_as}))",
        quote(&info.table),
        quote(&column.name)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    const MADE: &str = "CREATE TABLE `t` (\n  `rate` float DEFAULT '1.23457' COMMENT 'DEFAULT ''1.23457''',\n  \
         `day` date GENERATED ALWAYS AS (cast(`placed` as date)) STORED,\n  `v` int GENERATED ALWAYS AS (1) VIRTUAL,\n  \
         KEY `rate` (`rate`)\n) ENGINE=InnoDB";

    #[test]
    fn bytes_in_a_statement_are_written_as_hex() {
        let made = b"CREATE TABLE `it's` (\n  `a` binary(4) DEFAULT '\\0\xFF''\\\\',\n  `b` varchar(9) DEFAULT 'it''s \\\\'\n)";
        assert_eq!(
            made_text(made.to_vec()).unwrap(),
            "CREATE TABLE `it's` (\n  `a` binary(4) DEFAULT X'00FF275C',\n  `b` varchar(9) DEFAULT 'it''s \\\\'\n)"
        );
        assert_eq!(made_text("DEFAULT 'Zoë'".into()).unwrap(), "DEFAULT 'Zoë'");
        assert_eq!(made_text(b"a \xFF".to_vec()), None);
    }

    #[test]
    fn only_the_default_of_the_column_is_changed() {
        let changed = with_default(MADE, "rate", "1.23457", "1.2345679").unwrap();
        assert!(changed.contains("`rate` float DEFAULT '1.2345679' COMMENT 'DEFAULT ''1.23457''',"));
        let bare = MADE.replace("DEFAULT '1.23457' ", "DEFAULT 1.23457 ");
        assert_eq!(
            with_default(&bare, "rate", "1.23457", "1.2345679").unwrap(),
            changed
        );
        assert_eq!(with_default(MADE, "day", "1.23457", "1"), None);
        assert_eq!(with_default(MADE, "none", "1.23457", "1"), None);
    }

    #[test]
    fn the_expression_of_a_stored_column_is_read() {
        let value = |column| line_of(MADE, column).and_then(|(_, line)| stored_value(line));
        assert_eq!(value("day"), Some("cast(`placed` as date)"));
        assert_eq!(value("v"), None);
        assert_eq!(value("rate"), None);
    }
}
