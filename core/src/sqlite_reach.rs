// Bismillah
//
// sqlite_reach.rs - Ozden DB v0.4
// WHICH ROWS CAN A FOREIGN KEY POINT AT? The list a key is chosen from (the cell of a foreign key) must not offer a row
// whose key would be kept as the key of another one: a column of SQLite with a type makes 5 of '05', and one of texts '5' of
// a 5. SQLite says it itself: the two columns are made again in a database in the memory, with their types and the
// collation, each key is written into both as a Save writes it, and the row it finds there must be its own. WHY not by the
// rules of its types: they were written down here three times, and each time an ordinary pair of types was missing.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::sqlite::{describe, is_strict_table, quote, saved_value};
use crate::{DbResult, ForeignKey};
use rusqlite::types::Value;
use rusqlite::{params, Connection, ErrorCode};
use std::ffi::CStr;

/// A key the list would offer
pub(crate) struct OfferedKey {
    /// The place of its row in the page
    pub row: usize,
    /// As the referenced column keeps it
    pub held: Value,
    /// As the page shows it, and gives it to a Save (CellEdit::value, CellEdit::is_text)
    pub shown: String,
    pub is_text: bool,
}

/// A column as its table declares it
struct Declared {
    type_name: String,
    collation: String,
    is_strict: bool,
}

impl Declared {
    fn read(conn: &Connection, database: &str, table: &str, column: &str) -> DbResult<Self> {
        let (type_name, collation, _, is_key, _) = conn
            .column_metadata(Some(database), table, column)
            .map_err(describe)?;
        let text = |value: Option<&CStr>| {
            value.map_or_else(String::new, |value| value.to_string_lossy().into_owned())
        };
        let type_name = text(type_name);
        // WHY: the rowid itself is compared as a number, whatever collation it declares, and that one may be of another
        // app (LOCALIZED of Android), which no other database can make a column with
        let is_rowid = is_key
            && type_name.eq_ignore_ascii_case("INTEGER")
            && is_rowid_table(conn, database, table)?;
        let collation = match is_rowid {
            true => String::new(),
            false => text(collation),
        };
        Ok(Self {
            type_name,
            collation,
            is_strict: is_strict_table(conn, database, table)?,
        })
    }

    /// A table with a column like this one, and the place of each row
    fn table_like(&self, name: &str) -> String {
        // WHY the quotes: a type is any text of the file (a STRICT table takes six words only, without them)
        let type_name = match self.type_name.is_empty() || self.is_strict {
            true => self.type_name.clone(),
            false => quote(&self.type_name),
        };
        let collation = match self.collation.is_empty() {
            true => String::new(),
            false => format!(" COLLATE {}", quote(&self.collation)),
        };
        let strict = if self.is_strict { " STRICT" } else { "" };
        format!(
            "CREATE TABLE {name} (place INTEGER PRIMARY KEY, held {type_name}{collation}){strict};"
        )
    }
}

/// Has the table rowids and one column in its primary key (so one INTEGER PRIMARY KEY is the rowid itself)?
fn is_rowid_table(conn: &Connection, database: &str, table: &str) -> DbResult<bool> {
    conn.query_row(
        "SELECT (SELECT count(*) FROM pragma_table_info(?1, ?2) WHERE pk > 0) = 1 \
         AND (SELECT wr FROM pragma_table_list(?1) WHERE schema = ?2) = 0",
        (table, database),
        |row| row.get(0),
    )
    .map_err(describe)
}

/// The rows the column of the key can not point at: their places in the page
pub(crate) fn find_unreached(
    conn: &Connection,
    key: &ForeignKey,
    offered: &[OfferedKey],
) -> DbResult<Vec<usize>> {
    let ([column], [referenced_column]) =
        (key.columns.as_slice(), key.referenced_columns.as_slice())
    else {
        return Ok(Vec::new());
    };
    let (own_database, database) = (&key.database, &key.referenced_database);
    let pointing = Declared::read(conn, own_database, &key.table, column)?;
    // WHY without its collation: a key is compared by the one of the column it points at, and an app may have its own
    // (LOCALIZED of Android), which no other database can make a column with
    let pointing = Declared {
        collation: String::new(),
        ..pointing
    };
    let referenced = Declared::read(conn, database, &key.referenced_table, referenced_column)?;
    let trial = Connection::open_in_memory().map_err(describe)?;
    let tables = referenced.table_like("referenced") + &pointing.table_like("pointing");
    trial.execute_batch(&tables).map_err(describe)?;
    let mut hold = trial
        .prepare("INSERT INTO referenced VALUES (?, ?)")
        .map_err(describe)?;
    let mut save = trial
        .prepare("INSERT INTO pointing VALUES (?, ?)")
        .map_err(describe)?;
    // WHY the +: the value is taken as it is kept, and the referenced column says how it is compared, as a key does
    let mut find = trial
        .prepare(
            "SELECT r.held = +p.held FROM referenced r JOIN pointing p USING (place) WHERE place = ?",
        )
        .map_err(describe)?;
    let mut unreached = Vec::new();
    for key in offered {
        let place = key.row as i64;
        let value = saved_value(&pointing.type_name, &key.shown, key.is_text);
        hold.execute(params![place, key.held]).map_err(describe)?;
        let is_own = match save.execute(params![place, value]) {
            Ok(_) => find
                .query_row([place], |row| row.get(0))
                .map_err(describe)?,
            // (a STRICT table refuses a text in a column of numbers)
            Err(rusqlite::Error::SqliteFailure(error, _))
                if error.code == ErrorCode::ConstraintViolation =>
            {
                false
            }
            Err(error) => return Err(describe(error)),
        };
        if !is_own {
            unreached.push(key.row);
        }
    }
    Ok(unreached)
}
