// Bismillah
//
// mysql_exact.rs - Ozden DB v0.4
// THE FLOATS OF A RESULT WITH ALL THEIR DIGITS: in the text protocol MySQL writes a FLOAT with 6 digits (16777216 comes
// as 16777200), so the results of the SQL tab and their files had another number. The rows of a table ask for
// FLOAT * 1E0 (read_term of mysql.rs); the statement of a person is not changed, so one with a FLOAT in its result is
// run in the binary protocol, where a value comes as it is kept. Its values are written here as the text protocol
// writes them: the rest of the app sees no difference but the digits.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use mysql_async::consts::{ColumnFlags, ColumnType};
use mysql_async::prelude::Queryable;
use mysql_async::{Column, Conn, Statement, Value};

use crate::sql::first_word;

/// The words a statement that only gives rows begins with
const READING_WORDS: &[&str] = &["SELECT", "WITH", "TABLE", "VALUES", "("];
/// The count of decimals of a FLOAT or a DOUBLE that has no count of its own (FLOAT(7,3) has one)
const NO_DECIMALS: u8 = 31;
/// Smaller than this or from this on, a number is written with an exponent ("1e-20", "3.4e38"), as the server does
const PLAIN_FROM: f64 = 1e-15;
const PLAIN_BELOW: f64 = 1e15;

/// The statement, ready to run in the binary protocol, when a column of its result is a FLOAT (forget() it after its
/// run). None: the text protocol loses nothing of it, or the server does not prepare it (its run says the error)
pub(crate) async fn prepare_exact(conn: &mut Conn, sql: &str) -> Option<Statement> {
    if !is_reading(sql) {
        return None;
    }
    let statement = conn.prep(sql).await.ok()?;
    let has_float = statement.columns().iter().any(|column| {
        column.column_type() == ColumnType::MYSQL_TYPE_FLOAT && column.decimals() >= NO_DECIMALS
    });
    if has_float && statement.num_params() == 0 {
        return Some(statement);
    }
    forget(conn, statement).await;
    None
}

/// The columns the statement gives now (None: the server does not prepare it)
pub(crate) async fn columns_of(conn: &mut Conn, sql: &str) -> Option<Vec<Column>> {
    let statement = conn.prep(sql).await.ok()?;
    let columns = statement.columns().to_vec();
    forget(conn, statement).await;
    Some(columns)
}

/// Every statement of a person ends in it. WHY: the library keeps the statements of a connection by their text, and the
/// server ties the names of one to the database it was prepared in: the same text after a USE would read the tables of
/// the earlier database. WHY its error is not looked at: a lost connection is found by the next statement
pub(crate) async fn forget(conn: &mut Conn, statement: Statement) {
    let _ = conn.close(statement).await;
}

/// true: the statement only gives rows, and the server can prepare it
pub(crate) fn is_reading(sql: &str) -> bool {
    let word = first_word(sql).to_uppercase();
    READING_WORDS.contains(&word.as_str())
}

/// A value of the binary protocol as the bytes the text protocol sends for it
pub(crate) fn as_sent_text(value: Value, column: &Column) -> Value {
    let text = match value {
        Value::NULL | Value::Bytes(_) => return value,
        Value::Int(number) => whole_text(&number.to_string(), column),
        Value::UInt(number) => whole_text(&number.to_string(), column),
        Value::Float(number) => match column.decimals() {
            NO_DECIMALS.. => float_text(number),
            digits => format!("{number:.0$}", usize::from(digits)),
        },
        Value::Double(number) => match column.decimals() {
            NO_DECIMALS.. => double_text(number),
            digits => format!("{number:.0$}", usize::from(digits)),
        },
        Value::Date(year, month, day, hours, minutes, seconds, micros) => {
            let day = format!("{year:04}-{month:02}-{day:02}");
            match column.column_type() {
                ColumnType::MYSQL_TYPE_DATE => day,
                _ => format!(
                    "{day} {hours:02}:{minutes:02}:{seconds:02}{}",
                    second_part(micros, column.decimals())
                ),
            }
        }
        Value::Time(is_negative, days, hours, minutes, seconds, micros) => format!(
            "{}{:02}:{minutes:02}:{seconds:02}{}",
            if is_negative { "-" } else { "" },
            days * 24 + u32::from(hours),
            second_part(micros, column.decimals())
        ),
    };
    Value::Bytes(text.into_bytes())
}

/// The shortest text of a FLOAT that reads back as the same FLOAT
pub(crate) fn float_text(number: f32) -> String {
    match is_plain(f64::from(number)) {
        true => format!("{number}"),
        false => format!("{number:e}"),
    }
}

/// The text of a FLOAT (0.1) as the DOUBLE that FLOAT is (1.0000000149011612e-1), with which the server compares it
pub(crate) fn float_as_double(text: &str) -> Option<String> {
    let number: f32 = text.trim().parse().ok()?;
    number
        .is_finite()
        .then(|| format!("{:e}", f64::from(number)))
}

/// true: a FLOAT, with digits of its own or not
pub(crate) fn is_float_type(type_name: &str) -> bool {
    type_name.to_lowercase().starts_with("float")
}

fn double_text(number: f64) -> String {
    match is_plain(number) {
        true => format!("{number}"),
        false => format!("{number:e}"),
    }
}

fn is_plain(number: f64) -> bool {
    number == 0.0 || (PLAIN_FROM..PLAIN_BELOW).contains(&number.abs())
}

/// A whole number with the zeros of a YEAR and of a ZEROFILL column
fn whole_text(digits: &str, column: &Column) -> String {
    let is_filled = column.flags().contains(ColumnFlags::ZEROFILL_FLAG)
        || column.column_type() == ColumnType::MYSQL_TYPE_YEAR;
    match is_filled {
        true => format!("{digits:0>0$}", column.column_length() as usize),
        false => digits.to_string(),
    }
}

/// ".500" of a DATETIME(3); "" when the column keeps whole seconds
fn second_part(micros: u32, digits: u8) -> String {
    match digits {
        1..=6 => format!(".{}", &format!("{micros:06}")[..usize::from(digits)]),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn column(of: ColumnType, length: u32, decimals: u8) -> Column {
        Column::new(of)
            .with_column_length(length)
            .with_decimals(decimals)
    }

    fn text(value: Value, column: &Column) -> String {
        match as_sent_text(value, column) {
            Value::Bytes(bytes) => String::from_utf8(bytes).unwrap(),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_value_of_the_binary_protocol_is_written_as_the_text_protocol_writes_it() {
        use ColumnType::*;
        let float = column(MYSQL_TYPE_FLOAT, 12, 31);
        assert_eq!(text(Value::Float(16_777_216.0), &float), "16777216");
        assert_eq!(text(Value::Float(0.1), &float), "0.1");
        assert_eq!(text(Value::Float(3.4e38), &float), "3.4e38");
        assert_eq!(text(Value::Float(-0.0), &float), "-0");
        let short = column(MYSQL_TYPE_FLOAT, 7, 3);
        assert_eq!(text(Value::Float(1234.568), &short), "1234.568");
        let double = column(MYSQL_TYPE_DOUBLE, 22, 31);
        assert_eq!(text(Value::Double(1e22), &double), "1e22");
        assert_eq!(text(Value::Double(0.5), &double), "0.5");
        let year = column(MYSQL_TYPE_YEAR, 4, 0);
        assert_eq!(text(Value::UInt(0), &year), "0000");
        let date = Value::Date(2026, 1, 2, 0, 0, 0, 0);
        assert_eq!(
            text(date.clone(), &column(MYSQL_TYPE_DATE, 10, 0)),
            "2026-01-02"
        );
        assert_eq!(
            text(date, &column(MYSQL_TYPE_DATETIME, 19, 0)),
            "2026-01-02 00:00:00"
        );
        let time = Value::Time(true, 34, 22, 59, 59, 120_000);
        assert_eq!(
            text(time, &column(MYSQL_TYPE_TIME, 10, 3)),
            "-838:59:59.120"
        );
    }
}
