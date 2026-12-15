// Bismillah
//
// random_stops/outside.rs - Ozden DB v0.4
// THE TABLE SEEN PAST THE APP: a connection of the library of the server (not of the driver under test) reads the rows,
// sees which statement runs now on the server, and tries to lock every row: a lock still held is a transaction a stop
// left open.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::{common, samples};
use mysql_async::prelude::Queryable;
use std::path::Path;
use std::time::Duration;
use tokio::sync::Mutex;

/// How long the try to lock every row waits for a lock another session holds
const LOCK_WAIT: Duration = Duration::from_secs(2);

pub enum Outside {
    MySql(Mutex<mysql_async::Conn>),
    Postgres(tokio_postgres::Client),
    Sqlite(Mutex<rusqlite::Connection>),
}

impl Outside {
    /// place: the database (MySQL) or the schema (PostgreSQL); file: the file of SQLite
    pub async fn open(kind: &str, place: &str, file: &Path) -> Self {
        let seconds = LOCK_WAIT.as_secs();
        match kind {
            "mysql" => {
                let server = common::settings();
                let options = mysql_async::OptsBuilder::default()
                    .ip_or_hostname(server.host)
                    .tcp_port(server.port)
                    .user(Some(server.user))
                    .db_name(Some(place));
                let mut conn = mysql_async::Conn::new(options).await.unwrap();
                let wait = format!("SET SESSION innodb_lock_wait_timeout = {seconds}");
                conn.query_drop(wait).await.unwrap();
                Outside::MySql(Mutex::new(conn))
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
                let set =
                    format!("SET search_path TO \"{place}\"; SET lock_timeout = '{seconds}s'");
                client.batch_execute(&set).await.unwrap();
                Outside::Postgres(client)
            }
            _ => {
                let conn = rusqlite::Connection::open(file).unwrap();
                conn.busy_timeout(LOCK_WAIT).unwrap();
                Outside::Sqlite(Mutex::new(conn))
            }
        }
    }

    /// The rows of the table: id and v
    pub async fn rows(&self) -> Result<Vec<(i64, i64)>, String> {
        const SQL: &str = "SELECT id, v FROM tasks ORDER BY id";
        match self {
            Outside::MySql(conn) => {
                let mut conn = conn.lock().await;
                conn.query::<(i64, i64), _>(SQL)
                    .await
                    .map_err(|error| error.to_string())
            }
            Outside::Postgres(client) => {
                let rows = client.query(SQL, &[]).await.map_err(|e| e.to_string())?;
                let pair = |row: &tokio_postgres::Row| {
                    (
                        i64::from(row.get::<_, i32>(0)),
                        i64::from(row.get::<_, i32>(1)),
                    )
                };
                Ok(rows.iter().map(pair).collect())
            }
            Outside::Sqlite(conn) => {
                let conn = conn.lock().await;
                let read = || -> rusqlite::Result<Vec<(i64, i64)>> {
                    let mut statement = conn.prepare(SQL)?;
                    let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
                    rows.collect()
                };
                read().map_err(|error| error.to_string())
            }
        }
    }

    /// true: a statement with this text in it runs now on the server (SQLite: never known)
    pub async fn runs(&self, text: &str) -> bool {
        match self {
            Outside::MySql(conn) => {
                let sql = format!(
                    "SELECT COUNT(*) FROM information_schema.PROCESSLIST \
                     WHERE ID <> CONNECTION_ID() AND INFO LIKE '%{text}%'"
                );
                let mut conn = conn.lock().await;
                let count = conn.query_first::<i64, _>(sql).await.unwrap();
                count.unwrap_or(0) > 0
            }
            Outside::Postgres(client) => {
                // (not the plan of the statement the driver asks first: it runs nothing)
                let sql = format!(
                    "SELECT count(*) FROM pg_stat_activity WHERE pid <> pg_backend_pid() \
                     AND state = 'active' AND query LIKE '%{text}%' AND query NOT LIKE 'EXPLAIN%'"
                );
                let row = client.query_one(&sql, &[]).await.unwrap();
                row.get::<_, i64>(0) > 0
            }
            Outside::Sqlite(_) => false,
        }
    }

    /// Err: a row is still locked by another session after LOCK_WAIT (a transaction is open there)
    pub async fn locks_every_row(&self) -> Result<(), String> {
        const SQL: &str = "SELECT id FROM tasks FOR UPDATE";
        let locked = match self {
            Outside::MySql(conn) => {
                let mut conn = conn.lock().await;
                conn.query_drop(SQL)
                    .await
                    .map_err(|error| error.to_string())
            }
            Outside::Postgres(client) => client.batch_execute(SQL).await.map_err(|e| e.to_string()),
            Outside::Sqlite(conn) => {
                let conn = conn.lock().await;
                let tried = conn.execute_batch("BEGIN IMMEDIATE; ROLLBACK");
                tried.map_err(|error| error.to_string())
            }
        };
        locked.map_err(|error| {
            format!(
                "a row is still locked {} s after the end: {error}",
                LOCK_WAIT.as_secs()
            )
        })
    }

    pub async fn end(self) {
        if let Outside::MySql(conn) = self {
            let _ = conn.into_inner().disconnect().await;
        }
    }
}
