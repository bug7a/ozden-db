// Bismillah
//
// random_session/twin.rs - Ozden DB v0.4
// THE TWIN OF THE TAB: the library of each server with no code of the app between. It runs one statement at a time, and it
// looks from outside: the rows another connection sees, and whether a transaction is open in a session.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::script::TABLES;
use crate::{common, samples};
use mysql_async::prelude::Queryable;
use rusqlite::types::ValueRef;
use std::path::PathBuf;
use tokio::sync::Mutex;
use tokio_postgres::SimpleQueryMessage;

pub struct Answer {
    /// None: a statement that gives no rows
    pub rows: Option<Vec<Vec<Option<String>>>>,
    pub affected: u64,
}

// WHY a lock: a library asks for the connection as &mut, and the one outside is only looked through
pub enum Twin {
    MySql(Mutex<mysql_async::Conn>),
    Postgres(tokio_postgres::Client),
    /// The twin's file and the one of the app
    Sqlite(Box<[Mutex<rusqlite::Connection>; 2]>),
}

impl Twin {
    /// files: the file of the app and the one of the twin (SQLite)
    pub async fn open(kind: &str, place: &str, files: &[PathBuf]) -> Self {
        match kind {
            "mysql" => {
                let server = common::settings();
                let options = mysql_async::OptsBuilder::default()
                    .ip_or_hostname(server.host)
                    .tcp_port(server.port)
                    .user(Some(server.user))
                    // (the app counts the rows an UPDATE finds, as the other kinds do)
                    .client_found_rows(true)
                    .db_name(Some(place));
                let conn = mysql_async::Conn::new(options).await.unwrap();
                Twin::MySql(Mutex::new(conn))
            }
            "postgres" => {
                let server = samples::postgres_settings();
                let (client, connection) = tokio_postgres::Config::new()
                    .host(&server.host)
                    .port(server.port)
                    .user(&server.user)
                    .dbname("ozden_test")
                    .connect(tokio_postgres::NoTls)
                    .await
                    .unwrap();
                tokio::spawn(connection);
                // WHY a short wait: a TRUNCATE of an open transaction holds its table, and who looks from outside says so
                let path = format!("SET search_path TO \"{place}\"; SET lock_timeout = '100ms'");
                client.batch_execute(&path).await.unwrap();
                Twin::Postgres(client)
            }
            _ => {
                let open = |file: &PathBuf| Mutex::new(rusqlite::Connection::open(file).unwrap());
                Twin::Sqlite(Box::new([open(&files[1]), open(&files[0])]))
            }
        }
    }

    pub async fn run(&self, sql: &str) -> Result<Answer, String> {
        match self {
            Twin::MySql(conn) => run_mysql(&mut *conn.lock().await, sql).await,
            Twin::Postgres(client) => run_postgres(client, sql).await,
            Twin::Sqlite(files) => {
                run_sqlite(&*files[0].lock().await, sql).map_err(|error| error.to_string())
            }
        }
    }

    /// The rows of every table, as this connection sees them
    pub async fn look(&self, place: &str, is_ours: bool) -> Vec<String> {
        let mut seen = Vec::new();
        for table in TABLES {
            let quote = if matches!(self, Twin::MySql(_)) {
                '`'
            } else {
                '"'
            };
            let sql =
                format!("SELECT * FROM {quote}{place}{quote}.{quote}{table}{quote} ORDER BY 1, 2");
            let found = match self {
                Twin::Sqlite(files) if is_ours => {
                    run_sqlite(&*files[1].lock().await, &sql).map_err(|error| error.to_string())
                }
                _ => self.run(&sql).await,
            };
            seen.push(match found {
                Ok(answer) => format!("{table}: {:?}", answer.rows.unwrap()),
                Err(error) if error.contains("lock timeout") => format!("{table}: held"),
                Err(_) => format!("{table}: none"),
            });
        }
        seen
    }

    /// Whether a transaction is open in the session of that number, by the server. None: it does not say
    // WHY not innodb_trx for MySQL: the server keeps its rows for 0.1 s, so it tells of the run before
    pub async fn is_open_of(&self, number: &str) -> Option<bool> {
        let (sql, open) = match self {
            Twin::MySql(_) => (
                format!(
                    "SELECT e.state FROM performance_schema.events_transactions_current e \
                     JOIN performance_schema.threads t USING (thread_id) WHERE t.processlist_id = {number}"
                ),
                "ACTIVE",
            ),
            Twin::Postgres(_) => (
                format!("SELECT state FROM pg_stat_activity WHERE pid = {number}"),
                "idle in transaction",
            ),
            Twin::Sqlite(..) => return None,
        };
        let rows = self.run(&sql).await.unwrap().rows.unwrap();
        let state = rows.first()?.first()?.clone()?;
        Some(state.starts_with(open))
    }

    /// PostgreSQL: an error has stopped the open transaction, so its COMMIT will save nothing
    pub async fn is_failed(&self) -> bool {
        let Twin::Postgres(client) = self else {
            return false;
        };
        let asked = client.simple_query("SELECT 1").await;
        asked.is_err_and(|error| error.code().is_some_and(|code| code.code() == "25P02"))
    }

    /// The same of this connection (SQLite, MariaDB: a library or a server that says it only of its own)
    pub async fn is_open(&self) -> Option<bool> {
        match self {
            Twin::Sqlite(files) => Some(!files[0].lock().await.is_autocommit()),
            Twin::MySql(_) => {
                let asked = self.run("SELECT @@in_transaction").await.ok()?;
                Some(asked.rows?[0][0].as_deref() == Some("1"))
            }
            Twin::Postgres(_) => None,
        }
    }

    pub async fn end(self) {
        if let Twin::MySql(conn) = self {
            conn.into_inner().disconnect().await.unwrap();
        }
    }
}

async fn run_mysql(conn: &mut mysql_async::Conn, sql: &str) -> Result<Answer, String> {
    let mut result = conn.query_iter(sql).await.map_err(|e| e.to_string())?;
    let has_rows = !result.columns_ref().is_empty();
    let affected = result.affected_rows();
    let rows: Vec<mysql_async::Row> = result.collect().await.map_err(|e| e.to_string())?;
    result.drop_result().await.map_err(|e| e.to_string())?;
    let text = |value: mysql_async::Value| match value {
        mysql_async::Value::NULL => None,
        mysql_async::Value::Bytes(bytes) => Some(String::from_utf8(bytes).unwrap()),
        other => Some(format!("{other:?}")),
    };
    let rows = rows
        .into_iter()
        .map(|row| row.unwrap().into_iter().map(text).collect())
        .collect();
    Ok(Answer {
        rows: has_rows.then_some(rows),
        affected,
    })
}

async fn run_postgres(client: &tokio_postgres::Client, sql: &str) -> Result<Answer, String> {
    let messages = client
        .simple_query(sql)
        .await
        .map_err(|error| format!("{:?}", error.as_db_error()))?;
    let mut answer = Answer {
        rows: None,
        affected: 0,
    };
    for message in messages {
        match message {
            SimpleQueryMessage::RowDescription(_) => answer.rows = Some(Vec::new()),
            SimpleQueryMessage::Row(row) => {
                let cells = (0..row.len()).map(|at| row.get(at).map(str::to_string));
                answer.rows.get_or_insert_default().push(cells.collect());
            }
            SimpleQueryMessage::CommandComplete(count) => answer.affected = count,
            _ => {}
        }
    }
    Ok(answer)
}

fn run_sqlite(conn: &rusqlite::Connection, sql: &str) -> rusqlite::Result<Answer> {
    let mut statement = conn.prepare(sql)?;
    let columns = statement.column_count();
    let mut found = Vec::new();
    let mut rows = statement.raw_query();
    while let Some(row) = rows.next()? {
        let cells = (0..columns).map(|at| match row.get_ref_unwrap(at) {
            ValueRef::Null => None,
            ValueRef::Integer(number) => Some(number.to_string()),
            ValueRef::Text(bytes) => Some(String::from_utf8_lossy(bytes).to_string()),
            other => Some(format!("{other:?}")),
        });
        found.push(cells.collect());
    }
    Ok(Answer {
        rows: (columns > 0).then_some(found),
        affected: conn.changes(),
    })
}
