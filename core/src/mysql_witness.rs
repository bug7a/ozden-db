// Bismillah
//
// mysql_witness.rs - Ozden DB v0.4
// WAS THE SAVE WRITTEN? (doubt.rs asks it when the answer of the COMMIT was lost.) MySQL keeps no list of its ended
// transactions, so a row of the Save tells it: the row is read right before the Save and once more before its COMMIT,
// and after the loss it is either the one from before, or the one from after. WHY both: a trigger may give a new row
// another key, and a Save may delete a row and add one with the same key: a row that is there says nothing then.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::doubt::Answer;
use crate::mysql::{is_of_server, key_conditions, key_values, quote, read_term};
use crate::{CellEdit, TableEdits, TableInfo};
use mysql_async::prelude::Queryable;
use mysql_async::{Conn, Value};
use std::time::Duration;

/// How long the question waits for the server to end the transaction of the Save
const WAIT: Duration = Duration::from_secs(4);

/// What a row of the Save holds: None, it is not there
type State = Option<String>;

/// A row of the Save: the statement that reads what it holds in the columns the Save writes
#[derive(Clone, Debug)]
struct WatchedRow {
    sql: String,
    key: Vec<Value>,
}

impl WatchedRow {
    fn new(info: &TableInfo, key: &[Option<String>], written: &[CellEdit]) -> Self {
        // WHY a hash: a cell may hold megabytes
        let cells: String = info
            .columns
            .iter()
            .filter(|column| written.iter().any(|edit| edit.column == column.name))
            .map(|column| format!(", IFNULL(SHA2({}, 256), 'NULL')", read_term(column)))
            .collect();
        let sql = format!(
            "SELECT SHA2(CONCAT_WS(',', 'row'{cells}), 256) FROM {}.{} WHERE {} LIMIT 1",
            quote(&info.database),
            quote(&info.table),
            key_conditions(info).join(" AND ")
        );
        Self {
            sql,
            key: key_values(info, key),
        }
    }

    async fn read(&self, conn: &mut impl Queryable) -> mysql_async::Result<State> {
        conn.exec_first(&self.sql, self.key.clone()).await
    }
}

/// The last new, deleted and changed row of a Save as they were before it
pub(crate) struct BeforeSave(Vec<(WatchedRow, State)>);

impl BeforeSave {
    // WHY an error is not looked at: a row that can not be read tells nothing, and a lost connection is found by the
    // first statement of the Save
    pub(crate) async fn read(conn: &mut Conn, info: &TableInfo, edits: &TableEdits) -> Self {
        let mut rows = Vec::new();
        if let Some(key) = edits
            .inserts
            .last()
            .and_then(|values| given_key(info, values, None))
        {
            rows.push(WatchedRow::new(
                info,
                &key,
                &edits.inserts[edits.inserts.len() - 1],
            ));
        }
        if let Some(key) = edits.deletes.last() {
            rows.push(WatchedRow::new(info, key, &[]));
        }
        if let Some(change) = edits.updates.last() {
            rows.push(WatchedRow::new(info, &change.key, &change.values));
        }
        let mut read = Vec::new();
        for row in rows {
            if let Ok(state) = row.read(conn).await {
                read.push((row, state));
            }
        }
        Self(read)
    }

    /// The witness of the Save whose statements ran on conn, before its COMMIT. new_id: the number the server gave its
    /// last new row. Ok(None): no row can tell. Err: the connection was lost
    pub(crate) async fn find_witness(
        self,
        conn: &mut impl Queryable,
        info: &TableInfo,
        edits: &TableEdits,
        new_id: Option<u64>,
    ) -> mysql_async::Result<Option<Witness>> {
        let mut rows = self.0;
        if let Some(values) = edits.inserts.last() {
            if given_key(info, values, None).is_none() {
                if let Some(key) = given_key(info, values, new_id) {
                    // (its number is new: no row had it)
                    rows.insert(0, (WatchedRow::new(info, &key, values), None));
                }
            }
        }
        for (row, before) in rows {
            match row.read(conn).await {
                Ok(after) if after != before => return Ok(Some(Witness { row, before, after })),
                Ok(_) => {}
                Err(error) if is_of_server(&error) => {}
                Err(error) => return Err(error),
            }
        }
        Ok(None)
    }
}

/// A row that is another one after the Save than before it
#[derive(Clone, Debug)]
pub(crate) struct Witness {
    row: WatchedRow,
    before: State,
    after: State,
}

impl Witness {
    /// What the row says now, on another connection. None: the server does not say
    pub(crate) async fn ask(&self, conn: &mut Conn) -> Option<Answer> {
        let wait = format!("SET SESSION innodb_lock_wait_timeout = {}", WAIT.as_secs());
        conn.query_drop(wait).await.ok()?;
        // WHY LOCK IN SHARE MODE: while the server still ends the transaction its row is locked, so the answer waits for
        // the end of it (a plain SELECT would say what was there before)
        let locking = WatchedRow {
            sql: format!("{} LOCK IN SHARE MODE", self.row.sql),
            key: self.row.key.clone(),
        };
        let now = locking.read(conn).await.ok()?;
        Some(if now == self.after {
            Answer::Written
        } else if now == self.before {
            Answer::NotWritten
        } else {
            Answer::NotKnown
        })
    }
}

/// The key of a new row: each value the person gave, else the number the server gave it (None: not known)
fn given_key(
    info: &TableInfo,
    values: &[CellEdit],
    new_id: Option<u64>,
) -> Option<Vec<Option<String>>> {
    let value_of = |name: &String| {
        let given = values.iter().find(|edit| &edit.column == name);
        let is_auto = info
            .columns
            .iter()
            .any(|column| column.is_auto && &column.name == name);
        let number = new_id.filter(|_| is_auto).map(|id| id.to_string());
        given.and_then(|edit| edit.value.clone()).or(number)
    };
    let key: Vec<Option<String>> = info.key.iter().map(value_of).collect();
    key.iter().all(Option::is_some).then_some(key)
}
