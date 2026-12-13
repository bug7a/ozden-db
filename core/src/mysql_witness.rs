// Bismillah
//
// mysql_witness.rs - Ozden DB v0.4
// WAS THE SAVE WRITTEN? (doubt.rs asks it when the answer of the COMMIT was lost.) MySQL keeps no list of its ended
// transactions, so the rows of the Save tell it: they are read right before the Save and once more before its COMMIT,
// and after the loss each is either the one from before, or the one from after. WHY both: a trigger may give a new row
// another key, and a Save may delete a row and add one with the same key: a row that is there says nothing then. WHY more
// than one row: another session may have deleted a new one since, and it alone would say "not written". WHY every new row
// before "not written": the watched ones may be the ones that are gone (the jobs of a queue that were ready).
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
use mysql_async::{Conn, Row, Value};
use std::collections::HashSet;
use std::time::Duration;

/// How long the question waits for the server to end the transaction of the Save
const WAIT: Duration = Duration::from_secs(4);
/// How many rows of each kind (new, deleted, changed) are watched: as many of the first as of the last
const WATCHED_MAX: usize = 4;
/// How many new rows one question looks for
const NEW_KEYS_IN_ASK: usize = 500;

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

    /// The row of the key only when no other session holds it. WHY: while the server still ends the transaction of the Save
    /// its rows are locked, so the answer waits for the end of it (a plain SELECT would say what was there before)
    async fn read_locked(&self, conn: &mut Conn) -> mysql_async::Result<State> {
        let sql = format!("{} LOCK IN SHARE MODE", self.sql);
        conn.exec_first(sql, self.key.clone()).await
    }
}

/// What each row holds, in one question to the server
async fn read_all(
    conn: &mut impl Queryable,
    rows: &[WatchedRow],
) -> mysql_async::Result<Vec<State>> {
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    let parts: Vec<String> = rows.iter().map(|row| format!("({})", row.sql)).collect();
    let keys: Vec<Value> = rows.iter().flat_map(|row| row.key.clone()).collect();
    let read: Option<Row> = conn
        .exec_first(format!("SELECT {}", parts.join(", ")), keys)
        .await?;
    Ok((0..rows.len())
        .map(|place| read.as_ref().and_then(|row| row.get(place)).flatten())
        .collect())
}

/// The places of the items to watch in a list of so many
fn watched_places(count: usize) -> impl Iterator<Item = usize> {
    let half = WATCHED_MAX / 2;
    (0..count).filter(move |place| *place < half || *place + half >= count)
}

/// The rows of a Save whose keys are known before it, and what they held then
pub(crate) struct BeforeSave {
    rows: Vec<WatchedRow>,
    states: Vec<State>,
}

impl BeforeSave {
    // WHY an error is not looked at: a row that can not be read tells nothing, and a lost connection is found by the
    // first statement of the Save
    pub(crate) async fn read(conn: &mut Conn, info: &TableInfo, edits: &TableEdits) -> Self {
        let mut rows = Vec::new();
        for place in watched_places(edits.inserts.len()) {
            let values = &edits.inserts[place];
            if let Some(key) = given_key(info, values, None) {
                rows.push(WatchedRow::new(info, &key, values));
            }
        }
        for place in watched_places(edits.deletes.len()) {
            rows.push(WatchedRow::new(info, &edits.deletes[place], &[]));
        }
        for place in watched_places(edits.updates.len()) {
            let change = &edits.updates[place];
            rows.push(WatchedRow::new(info, &change.key, &change.values));
        }
        match read_all(conn, &rows).await {
            Ok(states) => Self { rows, states },
            Err(_) => Self {
                rows: Vec::new(),
                states: Vec::new(),
            },
        }
    }

    /// The witness of the Save whose statements ran on conn, before its COMMIT. new_ids: the numbers the server gave its
    /// new rows, in their order. Ok(None): no row can tell. Err: the connection was lost
    pub(crate) async fn find_witness(
        self,
        conn: &mut impl Queryable,
        info: &TableInfo,
        edits: &TableEdits,
        new_ids: &[Option<u64>],
    ) -> mysql_async::Result<Option<Witness>> {
        let Self {
            mut rows,
            mut states,
        } = self;
        for place in watched_places(edits.inserts.len()) {
            let values = &edits.inserts[place];
            if given_key(info, values, None).is_some() {
                continue;
            }
            let new_id = new_ids.get(place).copied().flatten();
            if let Some(key) = given_key(info, values, new_id) {
                // (its number is new: no row had it)
                rows.push(WatchedRow::new(info, &key, values));
                states.push(None);
            }
        }
        let after = match read_all(conn, &rows).await {
            Ok(after) => after,
            Err(error) if is_of_server(&error) => return Ok(None),
            Err(error) => return Err(error),
        };
        let seen: Vec<SeenRow> = rows
            .into_iter()
            .zip(states.into_iter().zip(after))
            .filter(|(_, (before, after))| before != after)
            .map(|(row, (before, after))| SeenRow { row, before, after })
            .collect();
        Ok((!seen.is_empty()).then(|| Witness {
            seen,
            others: other_new_rows(info, edits, new_ids),
        }))
    }
}

/// The questions that find a new row out of the watched ones. WHY not one whose key a row of the Save had before: the
/// key is there also when nothing was written
fn other_new_rows(
    info: &TableInfo,
    edits: &TableEdits,
    new_ids: &[Option<u64>],
) -> Vec<(String, Vec<Value>)> {
    let watched: HashSet<usize> = watched_places(edits.inserts.len()).collect();
    let had: HashSet<&Vec<Option<String>>> = edits
        .deletes
        .iter()
        .chain(edits.updates.iter().map(|change| &change.key))
        .collect();
    let keys: Vec<Vec<Option<String>>> = edits
        .inserts
        .iter()
        .enumerate()
        .filter(|(place, _)| !watched.contains(place))
        .filter_map(|(place, values)| {
            given_key(info, values, new_ids.get(place).copied().flatten())
        })
        .filter(|key| !had.contains(key))
        .collect();
    let condition = format!("({})", key_conditions(info).join(" AND "));
    keys.chunks(NEW_KEYS_IN_ASK)
        .map(|keys| {
            let sql = format!(
                "SELECT 1 FROM {}.{} WHERE {} LIMIT 1",
                quote(&info.database),
                quote(&info.table),
                vec![condition.as_str(); keys.len()].join(" OR ")
            );
            let values = keys.iter().flat_map(|key| key_values(info, key)).collect();
            (sql, values)
        })
        .collect()
}

/// A row that is another one after the Save than before it
#[derive(Clone, Debug)]
struct SeenRow {
    row: WatchedRow,
    before: State,
    after: State,
}

#[derive(Clone, Debug)]
pub(crate) struct Witness {
    /// The watched rows
    seen: Vec<SeenRow>,
    /// other_new_rows
    others: Vec<(String, Vec<Value>)>,
}

impl Witness {
    /// What the rows say now, on another connection. None: the server does not say
    pub(crate) async fn ask(&self, conn: &mut Conn) -> Option<Answer> {
        let wait = format!("SET SESSION innodb_lock_wait_timeout = {}", WAIT.as_secs());
        conn.query_drop(wait).await.ok()?;
        let (mut as_before, mut as_after) = (0, 0);
        for seen in &self.seen {
            let now = seen.row.read_locked(conn).await.ok()?;
            if now == seen.after {
                as_after += 1;
            } else if now == seen.before {
                as_before += 1;
            }
        }
        // WHY every row for "not written": one that is there, or is another one since, may be of this Save, and it would
        // be added a second time
        Some(if as_before == self.seen.len() {
            match self.finds_another(conn).await? {
                true => Answer::NotKnown,
                false => Answer::NotWritten,
            }
        } else if as_after > 0 && as_before == 0 {
            Answer::Written
        } else {
            Answer::NotKnown
        })
    }

    /// true: a new row out of the watched ones is there. None: the server does not say. WHY no lock here: the watched rows
    /// were read with one, so the transaction of the Save has ended
    async fn finds_another(&self, conn: &mut Conn) -> Option<bool> {
        for (sql, keys) in &self.others {
            let found: Option<u8> = conn.exec_first(sql, keys.clone()).await.ok()?;
            if found.is_some() {
                return Some(true);
            }
        }
        Some(false)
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
