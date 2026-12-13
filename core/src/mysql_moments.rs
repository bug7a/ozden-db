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
use crate::mysql_exact::{columns_of, forget, is_reading};
use crate::{ColumnInfo, DbResult};
use mysql_async::consts::ColumnType;
use mysql_async::prelude::Queryable;
use mysql_async::{Column, Conn};

/// The most digits a TIMESTAMP has after its seconds
const DIGITS_MAX: u8 = 6;
/// How many seconds the clocks go back by: an hour of most zones, half of one or two of them
const CLOCK_STEPS: &[u32] = &[3600, 1800, 7200];
/// The start of a moment that can not be told from another one (repeated_or)
const REPEATED_MARK: &str = "ozden_db_repeated_moment ";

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
    let Some(columns) = columns_of(conn, sql).await else {
        return Ok(None);
    };
    if !columns.iter().any(is_moment) {
        return Ok(None);
    }
    let sql = wrapped(sql, &columns);
    match conn.prep(&sql).await {
        Ok(tried) => {
            forget(conn, tried).await;
            Ok(Some(InUtc { sql, columns }))
        }
        Err(error) => Err(not_in_utc(&format!(": {}", describe(error)))),
    }
}

/// WHY an error and not the rows as they are: their moments would be others where the file is run
fn not_in_utc(why: &str) -> String {
    format!(
        "The moments of this result can not be written in UTC, as an SQL file needs them{why}. Export it as CSV, or \
         without its TIMESTAMP columns."
    )
}

/// The result of a statement query_in_utc() left as it is (a SHOW): Err, a column of it is a TIMESTAMP
pub(crate) fn check_no_moment(columns: &[Column]) -> DbResult<()> {
    match columns.iter().any(is_moment) {
        true => Err(not_in_utc("")),
        false => Ok(()),
    }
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
            true => repeated_or(name, &utc_term(name, column.decimals())),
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
/// summer time ends (of the column itself: see repeated_or). A zero date (0, NULL in MariaDB: no moment) stays one.
fn utc_term(name: &str, digits: u8) -> String {
    let digits = digits.min(DIGITS_MAX);
    let part = match digits {
        0 => String::new(),
        _ => format!(".{}", "0".repeat(usize::from(digits))),
    };
    format!(
        "IF({name} IS NULL, NULL, IF(COALESCE(UNIX_TIMESTAMP({name}), 0) = 0, '0000-00-00 00:00:00{part}', \
         CAST(CAST(DATE_ADD('1970-01-01 00:00:00', INTERVAL UNIX_TIMESTAMP({name}) SECOND) AS DATETIME({digits})) AS CHAR)))"
    )
}

/// term, or the mark when the clocks of the zone show this time twice. WHY: behind a WITH the server reads a TIMESTAMP as
/// the text of its zone, so both moments of such a time are the later one to UNIX_TIMESTAMP()
fn repeated_or(name: &str, term: &str) -> String {
    let others: Vec<String> = CLOCK_STEPS
        .iter()
        .flat_map(|step| {
            ["-", "+"]
                .map(|sign| format!("FROM_UNIXTIME(UNIX_TIMESTAMP({name}) {sign} {step}) = {name}"))
        })
        .collect();
    format!(
        "IF({}, CONCAT('{REPEATED_MARK}', {name}), {term})",
        others.join(" OR ")
    )
}

/// Err: a moment of a row of query_in_utc() is one of two, and the server does not say which
pub(crate) fn check_moments(cells: &[Option<&[u8]>]) -> DbResult<()> {
    let repeated = cells
        .iter()
        .flatten()
        .find_map(|cell| cell.strip_prefix(REPEATED_MARK.as_bytes()));
    match repeated {
        Some(moment) => Err(format!(
            "The clocks show the time {} twice (they went back an hour that day), and the result of a query does not say \
             which of the two it is, so nothing is exported. Export it as CSV, or export the table itself: its rows keep \
             their moments.",
            String::from_utf8_lossy(moment)
        )),
        None => Ok(()),
    }
}
