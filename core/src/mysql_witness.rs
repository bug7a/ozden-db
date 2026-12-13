// Bismillah
//
// mysql_witness.rs - Ozden DB v0.4
// WAS THE SAVE WRITTEN? (doubt.rs asks it when the answer of the COMMIT was lost.) MySQL keeps no list of its ended
// transactions, so the rows of the Save tell it: they are read right before the Save and once more before its COMMIT,
// and after the loss each is either the one from before, or the one from after. WHY both: a trigger may give a new row
// another key, and a Save may delete a row and add one with the same key: a row that is there says nothing then. WHY more
// than one row: another session may have deleted a new one since, and it alone would say "not written". WHY every new row
// before "not written": the watched ones may be the ones that are gone (the jobs of a queue that were ready). One that can
// not be looked for (a trigger gave it another key, or a default did) leaves the question open.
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
type Key = Vec<Option<String>>;

/// A row of the Save: the statement that reads what it holds in the columns the Save writes
#[derive(Clone, Debug)]
struct WatchedRow {
    sql: String,
    key: Vec<Value>,
    /// The new row it is: its place among them
    insert: Option<usize>,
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
            insert: None,
        }
    }

    fn of_insert(
        info: &TableInfo,
        edits: &TableEdits,
        place: usize,
        new_id: Option<u64>,
    ) -> Option<Self> {
        let values = &edits.inserts[place];
        let key = given_key(info, values, new_id)?;
        let row = Self::new(info, &key, values);
        Some(Self {
            insert: Some(place),
            ..row
        })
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
            rows.extend(WatchedRow::of_insert(info, edits, place, None));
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
            if rows.iter().any(|row| row.insert == Some(place)) {
                continue;
            }
            let new_id = new_ids.get(place).copied().flatten();
            if let Some(row) = WatchedRow::of_insert(info, edits, place, new_id) {
                // (its number is new: no row had it)
                rows.push(row);
                states.push(None);
            }
        }
        let Some(after) = if_server_says(read_all(conn, &rows).await)? else {
            return Ok(None);
        };
        let had = keys_before(edits);
        let reuses_key = |place: usize| {
            given_key(info, &edits.inserts[place], None).is_some_and(|key| had.contains(&key))
        };
        let are_watched_there = watched_places(edits.inserts.len()).all(|place| {
            let found = rows.iter().position(|row| row.insert == Some(place));
            // (a row that was there before under this key is not the new one)
            found.is_some_and(|at| {
                after[at].is_some() && (after[at] != states[at] || reuses_key(place))
            })
        });
        let others = unwatched_keys(info, edits, new_ids);
        let are_others_there = match &others {
            Some(keys) => if_server_says(count_rows(conn, &questions(info, keys)).await)?
                .is_some_and(|count| count == keys.len() as u64),
            None => false,
        };
        let seen: Vec<SeenRow> = rows
            .into_iter()
            .zip(states.into_iter().zip(after))
            .filter(|(_, (before, after))| before != after)
            .map(|(row, (before, after))| SeenRow { row, before, after })
            .collect();
        // WHY not a key a row of the Save had before: it is there also when nothing was written
        let others: Vec<Key> = others
            .unwrap_or_default()
            .into_iter()
            .filter(|key| !had.contains(key))
            .collect();
        let mut others = questions(info, &others);
        others.extend(questions_by_number(info, edits, new_ids));
        Ok((!seen.is_empty()).then_some(Witness {
            seen,
            others,
            knows_every_row: are_watched_there && are_others_there,
        }))
    }
}

/// None: the server answered with an error. Err: the connection was lost
fn if_server_says<T>(read: mysql_async::Result<T>) -> mysql_async::Result<Option<T>> {
    match read {
        Ok(read) => Ok(Some(read)),
        Err(error) if is_of_server(&error) => Ok(None),
        Err(error) => Err(error),
    }
}

/// The keys of the rows the Save deletes or changes, as they were before it
fn keys_before(edits: &TableEdits) -> HashSet<&Key> {
    let changed = edits.updates.iter().map(|change| &change.key);
    edits.deletes.iter().chain(changed).collect()
}

/// The keys of the new rows out of the watched ones. None: one of them is not known
fn unwatched_keys(
    info: &TableInfo,
    edits: &TableEdits,
    new_ids: &[Option<u64>],
) -> Option<Vec<Key>> {
    let watched: HashSet<usize> = watched_places(edits.inserts.len()).collect();
    edits
        .inserts
        .iter()
        .enumerate()
        .filter(|(place, _)| !watched.contains(place))
        .map(|(place, values)| given_key(info, values, new_ids.get(place).copied().flatten()))
        .collect()
}

/// A question to the server and its values
type Question = (String, Vec<Value>);

/// How many of the rows with these keys are there
fn questions(info: &TableInfo, keys: &[Key]) -> Vec<Question> {
    let condition = format!("({})", key_conditions(info).join(" AND "));
    keys.chunks(NEW_KEYS_IN_ASK)
        .map(|keys| {
            let sql = format!(
                "SELECT COUNT(*) FROM {}.{} WHERE {}",
                quote(&info.database),
                quote(&info.table),
                vec![condition.as_str(); keys.len()].join(" OR ")
            );
            let values = keys.iter().flat_map(|key| key_values(info, key)).collect();
            (sql, values)
        })
        .collect()
}

/// How many rows have the number of a new row. WHY when the key is more than the number, or another column: a job taken
/// from a queue while the Save waits has another key (its state), and the same number
fn questions_by_number(
    info: &TableInfo,
    edits: &TableEdits,
    new_ids: &[Option<u64>],
) -> Vec<Question> {
    let number = info.columns.iter().find(|column| column.is_auto);
    let Some(number) = number.filter(|number| info.key != [number.name.as_str()]) else {
        return Vec::new();
    };
    // WHY the written ones too: the server tells nothing of a 0 or a negative one
    let written = edits.inserts.iter().flatten();
    let written = written
        .filter(|edit| edit.column == number.name)
        .filter_map(|edit| whole_number(edit.value.as_deref()?));
    let given = new_ids.iter().copied().flatten().map(Value::from);
    let numbers: Vec<Value> = given.chain(written.map(Value::from)).collect();
    numbers
        .chunks(NEW_KEYS_IN_ASK)
        .map(|numbers| {
            let sql = format!(
                "SELECT COUNT(*) FROM {}.{} WHERE {} IN ({})",
                quote(&info.database),
                quote(&info.table),
                quote(&number.name),
                vec!["?"; numbers.len()].join(", ")
            );
            (sql, numbers.to_vec())
        })
        .collect()
}

/// A number the person wrote: "-5", "0", and "0.0" or "-5e0", which a column of whole numbers takes too. None: one past the
/// 64 bits with a sign (the server gives it back: new_ids)
fn whole_number(text: &str) -> Option<i64> {
    let text = text.trim();
    text.parse().ok().or_else(|| {
        let number: f64 = text.parse().ok()?;
        let is_whole = number.fract() == 0.0 && number.abs() < i64::MAX as f64;
        is_whole.then_some(number as i64)
    })
}

async fn count_rows(conn: &mut impl Queryable, questions: &[Question]) -> mysql_async::Result<u64> {
    let mut count = 0;
    for (sql, values) in questions {
        let found: Option<u64> = conn.exec_first(sql, values.clone()).await?;
        count += found.unwrap_or_default();
    }
    Ok(count)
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
    /// The other new rows, and every one by its number
    others: Vec<Question>,
    /// false: a new row has a key no one knows, so it may be there when no other one is
    knows_every_row: bool,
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
        // WHY no lock for the others: the watched rows were read with one, so the transaction of the Save has ended
        Some(if as_before == self.seen.len() {
            match self.knows_every_row && count_rows(conn, &self.others).await.ok()? == 0 {
                true => Answer::NotWritten,
                false => Answer::NotKnown,
            }
        } else if as_after > 0 && as_before == 0 {
            Answer::Written
        } else {
            Answer::NotKnown
        })
    }
}

/// The key of a new row: each value the person gave, else the number the server gave it (None: not known)
fn given_key(info: &TableInfo, values: &[CellEdit], new_id: Option<u64>) -> Option<Key> {
    let value_of = |name: &String| {
        let given = values.iter().find(|edit| &edit.column == name);
        let is_auto = info
            .columns
            .iter()
            .any(|column| column.is_auto && &column.name == name);
        let number = new_id.filter(|_| is_auto).map(|id| id.to_string());
        given.and_then(|edit| edit.value.clone()).or(number)
    };
    let key: Key = info.key.iter().map(value_of).collect();
    key.iter().all(Option::is_some).then_some(key)
}
