// Bismillah
//
// mysql_moments.rs - Ozden DB v0.4
// THE TIMESTAMPs OF AN SQL FILE, written in UTC (the zone the file sets before its rows), so they are the same moments
// on a server of another zone. WHY each value by the server, and not the session in UTC: the condition and the dates
// of a query are read in the zone of the session, so in UTC "seen >= '2026-12-11'" finds other rows than the screen.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::mysql::{describe, quote, read_term};
use crate::mysql_exact::is_reading;
use crate::{ColumnInfo, DbResult};
use mysql_async::consts::ColumnType;
use mysql_async::prelude::Queryable;
use mysql_async::{Column, Conn};

/// The most digits a TIMESTAMP has after its seconds
const DIGITS_MAX: u8 = 6;

/// A query whose TIMESTAMPs are written in UTC, and the columns of the one the person wrote
pub(crate) struct InUtc {
    pub sql: String,
    pub columns: Vec<Column>,
}

/// The term of a column in the SELECT of an SQL file
pub(crate) fn file_term(column: &ColumnInfo) -> String {
    let type_name = column.type_name.to_lowercase();
    match type_name.strip_prefix("timestamp") {
        Some(size) => {
            let digits = size.trim_matches(['(', ')']).parse().unwrap_or(0);
            utc_term(&quote(&column.name), digits)
        }
        None => read_term(column),
    }
}

/// None: the query has no TIMESTAMP (or the server does not prepare it: its run says the error)
pub(crate) async fn query_in_utc(conn: &mut Conn, sql: &str) -> DbResult<Option<InUtc>> {
    if !is_reading(sql) {
        return Ok(None);
    }
    let Ok(statement) = conn.prep(sql).await else {
        return Ok(None);
    };
    let columns = statement.columns().to_vec();
    if !columns.iter().any(is_moment) {
        return Ok(None);
    }
    let sql = wrapped(sql, &columns);
    // WHY an error and not the query as it is: its moments would be others where the file is run
    conn.prep(&sql).await.map_err(|error| {
        format!(
            "The moments of this query can not be written in UTC, as an SQL file needs them: {}. Export it as CSV, \
             or without its TIMESTAMP columns.",
            describe(error)
        )
    })?;
    Ok(Some(InUtc { sql, columns }))
}

fn is_moment(column: &Column) -> bool {
    column.column_type() == ColumnType::MYSQL_TYPE_TIMESTAMP
}

/// WHY names of its own: a query may have two columns of one name. WHY on lines of its own: the query may end with a
/// comment
fn wrapped(sql: &str, columns: &[Column]) -> String {
    let names: Vec<String> = (1..=columns.len())
        .map(|number| format!("c{number}"))
        .collect();
    let terms: Vec<String> = names
        .iter()
        .zip(columns)
        .map(|(name, column)| match is_moment(column) {
            true => utc_term(name, column.decimals()),
            false => name.clone(),
        })
        .collect();
    format!(
        "WITH ozden_db_rows ({}) AS (\n{sql}\n) SELECT {} FROM ozden_db_rows",
        names.join(", "),
        terms.join(", ")
    )
}

/// WHY by its seconds: UNIX_TIMESTAMP() gives the moment a TIMESTAMP holds, also in the hour that comes twice when the
/// summer time ends. A zero date (0: no moment) stays one.
fn utc_term(name: &str, digits: u8) -> String {
    let digits = digits.min(DIGITS_MAX);
    let part = match digits {
        0 => String::new(),
        _ => format!(".{}", "0".repeat(usize::from(digits))),
    };
    format!(
        "IF(UNIX_TIMESTAMP({name}) = 0, '0000-00-00 00:00:00{part}', CAST(CAST(DATE_ADD('1970-01-01 00:00:00', \
         INTERVAL UNIX_TIMESTAMP({name}) SECOND) AS DATETIME({digits})) AS CHAR))"
    )
}
