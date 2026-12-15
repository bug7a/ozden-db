// Bismillah
//
// postgres.rs - Ozden DB v0.4
// THE DRIVER OF POSTGRESQL, through tokio-postgres (pure Rust; TLS with rustls). A connection opens one database
// (another database is another connection); the tree shows its schemas where MySQL shows its databases, so the
// "database" of a page, a Save or a run is a schema here. The tree, the pages and the Saves take a connection of a
// small pool; each run of the SQL tab without a session, each export and each import opens its own; each session of
// an SQL tab keeps its own.
// A value reaches the page as the text the server writes: a page casts its columns to text (through the extended
// protocol, so the condition of the rows can never start a second statement), and the SQL tab runs its statements
// one by one with the simple query, which answers in text. A value goes to the server as a text too (the text format
// of a parameter): the server reads it as it reads a literal of the type of its column.
// PostgreSQL has no safe updates: before an UPDATE or a DELETE runs, EXPLAIN says how it finds its rows (with the
// scans of a whole table turned off, so an index is used whenever one can be); a scan of the whole table is asked.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::databases::{DatabaseChange, DatabaseContent};
use crate::doubt::{Answer, Doubts, SaveError, IMPORT_IN_DOUBT_TEXT, NOT_SAVED_TEXT};
use crate::dump::{DatabaseExport, DatabaseExported, DumpWriter, Progress};
use crate::export::export_columns;
use crate::filter::{read_filter, write_filter};
use crate::grid::{
    binary_cell, checked_cell, column_values_of, cut_cell, export_key, known_total, listed_column,
    make_order, make_where, order_column, page_sql_text, read_only_reason, takes_file,
    value_filter, values_sql, waits_of, Running, EXPORT_IN_TRANSACTION_TEXT, EXPORT_LOST_TEXT,
    NOT_ALONE_TEXT, PREVIEW_BYTES, WAITS_ASK_LIMIT,
};
use crate::mysql_sessions::{say_new_session, LOST_IN_RUN_TEXT, LOST_TEXT};
use crate::pg_databases::{self, read_content};
use crate::pg_dump;
use crate::pg_restore;
use crate::pg_save::{
    cell_select, import_rows, make_statements, params_of, save_sql, was_committed,
    write_statements, TransactionId,
};
use crate::pg_schema::{
    is_compared_type, read_database_foreign_keys, read_foreign_keys, read_numbers_sql,
    read_own_sequences, read_structure, row_filter, run_change, statements_of, value_condition,
    OwnSequence, PostgresDialect,
};
use crate::pg_sql::{
    analyzed_statement, check_condition, first_word, one_statement, split_statements,
};
use crate::read_only::check_statement;
use crate::restore::{DatabaseImport, DatabaseImported};
use crate::tunnel::Tunnel;
use crate::{
    CellRequest, CellValue, ColumnInfo, ColumnValues, ConnectionSettings, CsvImport, DbResult,
    Driver, ExportFormat, ExportWriter, Exported, FilterColumn, FilterRow, FilterText, PageRequest,
    QueryResult, QueryRun, SchemaChange, SqlDialect, SqlNames, TableColumn, TableEdits, TableInfo,
    TablePage, TableStructure, TreeNode, ValuesRequest, COLUMN_NAMES_MAX, PAGE_LIMIT_MAX,
    QUERY_ROW_LIMIT,
};
use async_trait::async_trait;
use futures::StreamExt;
use serde_json::Value as Json;
use std::collections::{HashMap, HashSet};
use std::io::{BufRead, Write};
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio_postgres::config::SslMode;
use tokio_postgres::error::SqlState;
use tokio_postgres::tls::MakeTlsConnect;
use tokio_postgres::types::Type;
use tokio_postgres::{
    AsyncMessage, CancelToken, Client, Config, Connection, NoTls, Row, SimpleQueryMessage, Socket,
};
use tokio_postgres_rustls::MakeRustlsConnect;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
// The connections of the pool kept open between their uses
const MAX_IDLE: usize = 4;
// The notices a connection keeps until a run reads them (a connection of the pool never reads them)
const MAX_NOTICES: usize = 100;
const TUNNEL_HOST: &str = "127.0.0.1";
// The database and the user of a connection that names none (as psql would choose for "postgres")
const DEFAULT_DATABASE: &str = "postgres";
const DEFAULT_USER: &str = "postgres";
const APP_NAME: &str = "Ozden DB";
const PUBLIC: &str = "public";
// WHY UPDATE, DELETE and WITH: the statements that change the rows of a table they find (WITH ... DELETE)
const FINDING_WORDS: &[&str] = &["UPDATE", "DELETE", "WITH"];
// The statements that end a transaction to keep its changes (PREPARE TRANSACTION)
const COMMIT_WORDS: &[&str] = &["COMMIT", "END", "PREPARE"];
// The statements whose columns are read before they run (their types: a number, a date, bytes)
const ROW_WORDS: &[&str] = &["SELECT", "WITH", "TABLE", "VALUES", "("];
// The nodes of a plan between a change and the scan of its own table (the parts of a partitioned table)
const PASSING_NODES: &[&str] = &["Append", "Merge Append", "Result", "Materialize"];
const SUB_PLANS: &[&str] = &["InitPlan", "SubPlan"];
const EXPORT_CURSOR: &str = "ozden_db_export";
// The start of the names of the values of a page (value_0, value_1...)
const VALUE_NAME: &str = "value_";
// The relations whose rows have a place of their own (ctid): tables, partitioned tables, materialized views
const STORED_KINDS: &[&str] = &["r", "p", "m"];
// A page read without an order gives the rows as they are stored. WHY: a scan of a big table begins where the one before
// it stopped (synchronize_seqscans), and the workers of a parallel scan give their rows as they come, so a row came
// on two pages and another on none
const STORED_ORDER_SETTINGS: &str = "SET LOCAL synchronize_seqscans = off; \
     SET LOCAL max_parallel_workers_per_gather = 0; SET LOCAL enable_indexonlyscan = off";
const EVERY_ROW_TEXT: &str =
    "This UPDATE or DELETE reads its whole table (no WHERE on a column with an index): \
     it may change every row of its table.";
// A read-only connection: every transaction of its sessions (a statement alone is one too) is refused by the server
// when it writes
const READ_ONLY_SESSION: &str = "SET default_transaction_read_only = on";
const LEFT_OPEN_TEXT: &str =
    "The run left a transaction open (BEGIN without COMMIT): Ozden DB took it back, so \
     its changes are not saved. Write COMMIT in the same run to keep them.";

const NOT_COMMITTED_TEXT: &str =
    "COMMIT saved nothing: an error had stopped the transaction, so PostgreSQL rolled the transaction back. None of \
     its changes are in the database.";
const REST_NOT_RUN_TEXT: &str = " The statements after it did not run.";

type Notices = Arc<Mutex<Vec<String>>>;

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// A connection, and the notices of the server on it (the warnings of a statement)
pub(crate) struct Conn {
    pub(crate) client: Client,
    notices: Notices,
    /// The process id of the server for it (0: it did not say)
    pid: i32,
}

impl Conn {
    fn take_notices(&self) -> Vec<String> {
        std::mem::take(&mut *lock(&self.notices))
    }

    fn stopper(&self) -> Stopper {
        Stopper {
            token: self.client.cancel_token(),
            pid: self.pid,
        }
    }
}

/// What stops the query of a connection, and its process id. WHY the id: the end of the connection asks the server
/// which of its queries waits for a lock of another one (pg_blocking_pids)
#[derive(Clone)]
struct Stopper {
    token: CancelToken,
    pid: i32,
}

/// The TLS of a connection: the certificate of the server must name the host of the settings, also through an SSH
/// tunnel (where the connection goes to 127.0.0.1)
#[derive(Clone)]
struct NamedTls {
    inner: MakeRustlsConnect,
    name: Option<String>,
}

impl<S> MakeTlsConnect<S> for NamedTls
where
    MakeRustlsConnect: MakeTlsConnect<S>,
{
    type Stream = <MakeRustlsConnect as MakeTlsConnect<S>>::Stream;
    type TlsConnect = <MakeRustlsConnect as MakeTlsConnect<S>>::TlsConnect;
    type Error = <MakeRustlsConnect as MakeTlsConnect<S>>::Error;

    fn make_tls_connect(&mut self, domain: &str) -> Result<Self::TlsConnect, Self::Error> {
        let name = self.name.clone().unwrap_or_else(|| domain.to_string());
        self.inner.make_tls_connect(&name)
    }
}

/// Where and how a new connection of this driver connects
#[derive(Clone)]
struct Target {
    config: Config,
    tls: Option<NamedTls>,
    is_read_only: bool,
}

/// The connections of the tree, the pages and the Saves: one is taken for a work and given back after it
struct Pool {
    target: Target,
    idle: Mutex<Vec<Conn>>,
}

impl Pool {
    async fn get(&self) -> DbResult<Conn> {
        loop {
            let conn = lock(&self.idle).pop();
            match conn {
                Some(conn) if !conn.client.is_closed() => return Ok(conn),
                Some(_) => continue,
                None => return open_conn(&self.target).await,
            }
        }
    }

    // WHY after an error too: a work of the pool leaves no transaction open (a Save that failed is taken back)
    fn put(&self, conn: Conn) {
        if conn.client.is_closed() {
            return;
        }
        conn.take_notices();
        let mut idle = lock(&self.idle);
        if idle.len() < MAX_IDLE {
            idle.push(conn);
        }
    }
}

/// A session of an SQL tab: its connection (None until its first run, or after it was lost)
#[derive(Default)]
struct Session {
    conn: Option<Conn>,
    in_transaction: bool,
    /// Its connection was lost, and no run has said it yet (the new one may not open at the first try)
    is_lost: bool,
}

type Slot = Arc<tokio::sync::Mutex<Session>>;

pub struct PostgresDriver {
    pool: Pool,
    version: String,
    sessions: Mutex<HashMap<String, Slot>>,
    // What stops the query that runs now in each session ("": a run_query)
    running: Running<Stopper>,
    doubts: Doubts<TransactionId>,
    // WHY kept: the connections reach the server through it while the driver lives
    _tunnel: Option<Tunnel>,
}

impl PostgresDriver {
    pub async fn connect(
        settings: &ConnectionSettings,
        password: Option<String>,
        tunnel: Option<Tunnel>,
    ) -> DbResult<Self> {
        let target = make_target(settings, password, tunnel.as_ref().map(Tunnel::local_port))?;
        let conn = open_conn(&target).await?;
        let version = read_version(&conn.client).await?;
        Ok(Self {
            pool: Pool {
                target,
                idle: Mutex::new(vec![conn]),
            },
            version,
            sessions: Mutex::default(),
            running: Running::default(),
            doubts: Doubts::default(),
            _tunnel: tunnel,
        })
    }

    /// Asks the server on a new connection whether a transaction was committed (None: it does not say)
    async fn ask_committed(&self, id: TransactionId) -> Option<Answer> {
        let conn = open_conn(&self.pool.target).await.ok()?;
        was_committed(&conn.client, &id).await.map(Answer::from)
    }

    fn slot(&self, session: &str) -> Slot {
        lock(&self.sessions)
            .entry(session.to_string())
            .or_default()
            .clone()
    }

    /// The statements of sql on conn, one by one, as run_query and run_in_session run them; an error of the server
    /// is in the run
    async fn run_on(
        &self,
        conn: &Conn,
        session: &str,
        schema: &str,
        sql: &str,
        allow_every_row: bool,
    ) -> QueryRun {
        let mut run = QueryRun::default();
        // WHY from here: a Stop must end the run also while the plan of a statement waits for a lock
        self.running.start(session, conn.stopper());
        set_search_path(conn, schema).await;
        let statements = split_statements(sql);
        let is_alone = statements.len() == 1;
        let last_place = statements.len().saturating_sub(1);
        let started = Instant::now();
        for (place, statement) in statements.into_iter().enumerate() {
            if let Err(refused) = self.keep_lock(conn, statement).await {
                run.error = Some(refused);
                break;
            }
            let is_stopped = self.running.check(session).is_err();
            let is_asked =
                !is_stopped && !allow_every_row && may_change_every_row(conn, statement).await;
            if let Err(stopped) = self.running.check(session) {
                run.error = Some(stopped);
                break;
            }
            if is_asked {
                run.every_row = is_alone;
                run.error = Some(if is_alone {
                    EVERY_ROW_TEXT.to_string()
                } else {
                    format!("{EVERY_ROW_TEXT}{NOT_ALONE_TEXT}")
                });
                break;
            }
            let saves_nothing = is_failed_commit(conn, statement).await;
            conn.take_notices();
            let result = run_statement(conn, statement).await;
            run.warnings = conn.take_notices();
            match result {
                Ok(mut result) => {
                    result.warnings = run.warnings.len().min(u16::MAX as usize) as u16;
                    run.results.push(result);
                    if saves_nothing {
                        // WHY the run ends: the statements after a COMMIT count on its changes (a DELETE of the rows
                        // the transaction copied)
                        let rest = if place < last_place {
                            REST_NOT_RUN_TEXT
                        } else {
                            ""
                        };
                        run.notice = Some(format!("{NOT_COMMITTED_TEXT}{rest}"));
                        break;
                    }
                }
                Err(error) => {
                    run.error = Some(error);
                    break;
                }
            }
        }
        self.running.end(session);
        run.millis = started.elapsed().as_millis() as u64;
        run
    }

    /// Err: the connection is read only, and the statement is not one it runs
    async fn keep_lock(&self, conn: &Conn, statement: &str) -> DbResult<()> {
        if !self.pool.target.is_read_only {
            return Ok(());
        }
        check_statement(&first_word(statement), statement)?;
        // WHY before each statement: set_config() in a SELECT changes it for the next one. An error: the transaction
        // failed, so the server runs nothing but its end
        let _ = conn.client.batch_execute(READ_ONLY_SESSION).await;
        Ok(())
    }

    /// run_in_session on its session, opened first when it is not (or was lost)
    async fn run_in_slot(
        &self,
        held: &mut Session,
        session: &str,
        database: &str,
        sql: &str,
        allow_every_row: bool,
    ) -> DbResult<QueryRun> {
        let is_closed = held
            .conn
            .as_ref()
            .is_some_and(|conn| conn.client.is_closed());
        if is_closed {
            held.conn = None;
            held.is_lost = !held.in_transaction;
            if std::mem::take(&mut held.in_transaction) {
                return Ok(QueryRun {
                    error: Some(LOST_TEXT.to_string()),
                    ..QueryRun::default()
                });
            }
        }
        if held.conn.is_none() {
            match open_conn(&self.pool.target).await {
                Ok(conn) => held.conn = Some(conn),
                Err(error) => {
                    return Ok(QueryRun {
                        error: Some(error),
                        ..QueryRun::default()
                    })
                }
            }
        }
        let Some(conn) = held.conn.as_ref() else {
            return Err("The session of this tab could not be opened.".to_string());
        };
        let mut run = self
            .run_on(conn, session, database, sql, allow_every_row)
            .await;
        if held.is_lost && say_new_session(&mut run) {
            held.is_lost = false;
        }
        if conn.client.is_closed() {
            run.notice = Some(LOST_IN_RUN_TEXT.to_string());
            run.answer_lost = true;
            *held = Session::default();
            return Ok(run);
        }
        held.in_transaction = is_in_transaction(&conn.client).await;
        run.in_transaction = held.in_transaction;
        Ok(run)
    }

    fn cancel_tls(&self) -> Option<NamedTls> {
        self.pool.target.tls.clone()
    }

    /// Which running query waits for a lock another one holds: (its key, the key of the holder). None are known when the
    /// server does not say it in WAITS_ASK_LIMIT
    async fn lock_waits(&self) -> Vec<(String, String)> {
        let stoppers = self.running.stoppers().into_iter();
        let keys: HashMap<i32, String> = stoppers
            .filter(|(_, stopper)| stopper.pid != 0)
            .map(|(key, stopper)| (stopper.pid, key))
            .collect();
        if keys.len() < 2 {
            return Vec::new();
        }
        let pids: Vec<String> = keys.keys().map(i32::to_string).collect();
        let sql = format!(
            "SELECT waiter, holder FROM unnest(ARRAY[{}]::int4[]) AS waiter, \
             unnest(pg_blocking_pids(waiter)) AS holder",
            pids.join(", ")
        );
        let asked = async {
            let conn = self.pool.get().await.ok()?;
            let answers = conn.client.simple_query(&sql).await.ok();
            self.pool.put(conn);
            answers
        };
        let Ok(Some(answers)) = tokio::time::timeout(WAITS_ASK_LIMIT, asked).await else {
            return Vec::new();
        };
        let pair = |message: &SimpleQueryMessage| match message {
            SimpleQueryMessage::Row(row) => {
                Some((row.get(0)?.parse().ok()?, row.get(1)?.parse().ok()?))
            }
            _ => None,
        };
        waits_of(&keys, answers.iter().filter_map(pair))
    }
}

/// tunnel_port: the port of 127.0.0.1 of an SSH tunnel (None: straight to the host and port of the settings)
fn make_target(
    settings: &ConnectionSettings,
    password: Option<String>,
    tunnel_port: Option<u16>,
) -> DbResult<Target> {
    if settings.host.trim().is_empty() {
        return Err("Write the host of the server.".to_string());
    }
    let (host, port) = match tunnel_port {
        Some(port) => (TUNNEL_HOST.to_string(), port),
        None => (settings.host.trim().to_string(), settings.port),
    };
    let user = non_empty(&settings.user, DEFAULT_USER);
    let database = non_empty(&settings.database, DEFAULT_DATABASE);
    let mut config = Config::new();
    config
        .host(&host)
        .port(port)
        .user(user)
        .dbname(database)
        .application_name(APP_NAME)
        .connect_timeout(CONNECT_TIMEOUT);
    if let Some(password) = password.filter(|password| !password.is_empty()) {
        config.password(password);
    }
    let tls = if settings.use_tls {
        config.ssl_mode(SslMode::Require);
        // WHY the name: through a tunnel the server is reached at 127.0.0.1, but its certificate names its host
        let name = tunnel_port.map(|_| settings.host.trim().to_string());
        Some(NamedTls {
            inner: MakeRustlsConnect::new(tls_config()?),
            name,
        })
    } else {
        config.ssl_mode(SslMode::Disable);
        None
    };
    Ok(Target {
        config,
        tls,
        is_read_only: settings.read_only,
    })
}

fn non_empty<'a>(text: &'a str, default: &'a str) -> &'a str {
    if text.trim().is_empty() {
        default
    } else {
        text.trim()
    }
}

// WHY the roots of webpki-roots: the same certificates as the TLS of MySQL (mysql_async), on every system
fn tls_config() -> DbResult<rustls::ClientConfig> {
    let mut roots = rustls::RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    // WHY ring (rustls marks it old: it has no post-quantum key exchange): the TLS of MySQL uses it too, and
    // aws-lc-rs needs CMake to build
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    Ok(rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|error| error.to_string())?
        .with_root_certificates(roots)
        .with_no_client_auth())
}

async fn open_conn(target: &Target) -> DbResult<Conn> {
    let mut conn = connect_client(target).await?;
    if target.is_read_only {
        conn.client
            .batch_execute(READ_ONLY_SESSION)
            .await
            .map_err(describe)?;
    }
    // (a server that does not say it: its queries are cancelled all at once)
    let pid = conn.client.simple_query("SELECT pg_backend_pid()").await;
    conn.pid = pid
        .ok()
        .and_then(|answers| first_value(&answers))
        .and_then(|pid| pid.parse().ok())
        .unwrap_or(0);
    Ok(conn)
}

async fn connect_client(target: &Target) -> DbResult<Conn> {
    let notices = Notices::default();
    let connecting = async {
        match &target.tls {
            None => {
                let connected = match target.config.connect(NoTls).await {
                    Err(error) if is_reset(&error) => target.config.connect(NoTls).await,
                    connected => connected,
                };
                let (client, connection) = connected.map_err(describe)?;
                spawn_connection(connection, notices.clone());
                Ok::<Client, String>(client)
            }
            Some(tls) => {
                let connected = match target.config.connect(tls.clone()).await {
                    Err(error) if is_reset(&error) => target.config.connect(tls.clone()).await,
                    connected => connected,
                };
                let (client, connection) = connected.map_err(describe)?;
                spawn_connection(connection, notices.clone());
                Ok(client)
            }
        }
    };
    match tokio::time::timeout(CONNECT_TIMEOUT, connecting).await {
        Ok(client) => Ok(Conn {
            client: client?,
            notices,
            pid: 0,
        }),
        Err(_) => Err(format!(
            "The server did not answer in {} s.",
            CONNECT_TIMEOUT.as_secs()
        )),
    }
}

/// Was the connection reset by the server? WHY it is tried once more: PostgreSQL on Windows may end a connection it
/// refuses (a database that is not there) with a reset before its error is read, and the second answer says why
fn is_reset(error: &tokio_postgres::Error) -> bool {
    let mut source = std::error::Error::source(error);
    while let Some(cause) = source {
        if let Some(io) = cause.downcast_ref::<std::io::Error>() {
            return io.kind() == std::io::ErrorKind::ConnectionReset;
        }
        source = cause.source();
    }
    false
}

/// The connection works on a task of its own; its notices are kept for the run that reads them
fn spawn_connection<T>(mut connection: Connection<Socket, T>, notices: Notices)
where
    T: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    tokio::spawn(async move {
        loop {
            match std::future::poll_fn(|context| connection.poll_message(context)).await {
                Some(Ok(AsyncMessage::Notice(notice))) => {
                    let mut kept = lock(&notices);
                    if kept.len() < MAX_NOTICES {
                        kept.push(format!("{}: {}", notice.severity(), notice.message()));
                    }
                }
                Some(Ok(_)) => {}
                Some(Err(_)) | None => break,
            }
        }
    });
}

/// The error of the server as the person reads it: "ERROR 42703: column "emial" does not exist", with its detail
/// and its hint
pub(crate) fn describe(error: tokio_postgres::Error) -> String {
    let Some(server) = error.as_db_error() else {
        return match std::error::Error::source(&error) {
            Some(source) if !error.to_string().contains(&source.to_string()) => {
                format!("{error}: {source}")
            }
            _ => error.to_string(),
        };
    };
    let mut text = format!(
        "{} {}: {}",
        server.severity(),
        server.code().code(),
        server.message()
    );
    if let Some(detail) = server.detail() {
        text.push_str(&format!("\nDetail: {detail}"));
    }
    if let Some(hint) = server.hint() {
        text.push_str(&format!("\nHint: {hint}"));
    }
    text
}

async fn read_version(client: &Client) -> DbResult<String> {
    let messages = client
        .simple_query("SHOW server_version")
        .await
        .map_err(describe)?;
    let version = messages.iter().find_map(|message| match message {
        SimpleQueryMessage::Row(row) => row.get(0).map(str::to_string),
        _ => None,
    });
    // WHY the first word: "18.7 (Homebrew)", "16.4 (Debian 16.4-1.pgdg120+1)"
    Ok(version
        .unwrap_or_default()
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .to_string())
}

/// "name" with its double quotes written twice
pub(crate) fn quote(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

/// "schema"."table"
pub(crate) fn table_name(info: &TableInfo) -> String {
    format!("{}.{}", quote(&info.database), quote(&info.table))
}

/// A table or a view of a schema
pub(crate) struct Relation {
    pub(crate) oid: u32,
    /// "table" or "view"
    pub(crate) kind: String,
    /// The relkind of PostgreSQL: r a table, p a partitioned table, f a foreign table, v a view, m a materialized view
    pub(crate) relkind: String,
}

pub(crate) async fn find_relation(
    client: &Client,
    schema: &str,
    table: &str,
) -> DbResult<Relation> {
    let row = client
        .query_opt(
            "SELECT c.oid, c.relkind::text FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace \
             WHERE n.nspname = $1 AND c.relname = $2 AND c.relkind IN ('r', 'p', 'f', 'v', 'm')",
            &[&schema, &table],
        )
        .await
        .map_err(describe)?;
    let Some(row) = row else {
        return Err(format!("There is no table {schema}.{table}."));
    };
    let relkind: String = row.get(1);
    let kind = if relkind == "v" || relkind == "m" {
        "view"
    } else {
        "table"
    };
    Ok(Relation {
        oid: row.get(0),
        kind: kind.to_string(),
        relkind,
    })
}

/// A column as the catalog of PostgreSQL has it
pub(crate) struct PgColumn {
    pub(crate) name: String,
    /// As format_type writes it: "character varying(80)", "numeric(12,2)", "integer[]"
    pub(crate) type_name: String,
    /// The type under a domain (type_name when it is none)
    pub(crate) base_type: String,
    pub(crate) is_nullable: bool,
    /// The expression of its default (None: no default)
    pub(crate) default_expr: Option<String>,
    /// "a" always, "d" by default, "": not an identity
    pub(crate) identity: String,
    /// "s" stored, "v" virtual, "": not generated
    pub(crate) generated: String,
    pub(crate) comment: String,
    /// A collation that is not the one of its type ("" when it is)
    pub(crate) collation: String,
    pub(crate) kind: String,
    /// The labels of an ENUM type (or of a domain over one), in their order; empty for other types
    pub(crate) choices: Vec<String>,
}

impl PgColumn {
    pub(crate) fn is_serial(&self) -> bool {
        self.default_expr
            .as_deref()
            .is_some_and(|expression| expression.starts_with("nextval("))
    }

    pub(crate) fn is_auto(&self) -> bool {
        !self.identity.is_empty() || !self.generated.is_empty() || self.is_serial()
    }
}

/// The type under a domain, as format_type writes it (a domain may stand on another one); the type itself when it is no
/// domain. oid, typmod: the expressions of the type
pub(crate) fn base_type_sql(oid: &str, typmod: &str) -> String {
    format!(
        "(WITH RECURSIVE base(type_oid, typmod, step) AS (\
            SELECT {oid}, {typmod}, 0 \
            UNION ALL \
            SELECT d.typbasetype, d.typtypmod, base.step + 1 FROM base \
            JOIN pg_type d ON d.oid = base.type_oid AND d.typtype = 'd') \
          SELECT format_type(type_oid, typmod) FROM base ORDER BY step DESC LIMIT 1)"
    )
}

pub(crate) async fn read_columns(client: &Client, oid: u32) -> DbResult<Vec<PgColumn>> {
    let base_type = base_type_sql("a.atttypid", "a.atttypmod");
    let rows = client
        .query(
            &format!("SELECT a.attname::text, format_type(a.atttypid, a.atttypmod), NOT a.attnotnull, \
                    pg_get_expr(d.adbin, d.adrelid), a.attidentity::text, a.attgenerated::text, \
                    COALESCE(b.typname, t.typname)::text, COALESCE(b.typcategory, t.typcategory)::text, \
                    COALESCE(col_description(a.attrelid, a.attnum), ''), \
                    CASE WHEN a.attcollation <> 0 AND a.attcollation <> t.typcollation \
                         THEN (SELECT quote_ident(cn.nspname) || '.' || quote_ident(co.collname) FROM pg_collation co \
                               JOIN pg_namespace cn ON cn.oid = co.collnamespace WHERE co.oid = a.attcollation) \
                         ELSE '' END, \
                    ARRAY(SELECT e.enumlabel::text FROM pg_enum e \
                          WHERE e.enumtypid = COALESCE(b.oid, t.oid) ORDER BY e.enumsortorder), \
                    {base_type} \
             FROM pg_attribute a \
             JOIN pg_type t ON t.oid = a.atttypid \
             LEFT JOIN pg_type b ON t.typtype = 'd' AND b.oid = t.typbasetype \
             LEFT JOIN pg_attrdef d ON d.adrelid = a.attrelid AND d.adnum = a.attnum \
             WHERE a.attrelid = $1 AND a.attnum > 0 AND NOT a.attisdropped \
             ORDER BY a.attnum"),
            &[&oid],
        )
        .await
        .map_err(describe)?;
    Ok(rows
        .iter()
        .map(|row| {
            let base_type: String = row.get(6);
            let category: String = row.get(7);
            PgColumn {
                name: row.get(0),
                type_name: row.get(1),
                is_nullable: row.get(2),
                default_expr: row.get(3),
                identity: row.get(4),
                generated: row.get(5),
                comment: row.get(8),
                collation: row.get(9),
                kind: kind_of_type(&base_type, &category).to_string(),
                choices: row.get(10),
                base_type: row.get(11),
            }
        })
        .collect())
}

/// How the page shows a value of a type (its name, or the category of PostgreSQL: N a number, D a date, T a time span)
fn kind_of_type(type_name: &str, category: &str) -> &'static str {
    match type_name {
        "bytea" => "binary",
        "json" | "jsonb" => "json",
        _ => match category {
            "N" => "number",
            "D" | "T" => "date",
            _ => "text",
        },
    }
}

/// The columns of the primary key. WHY indnkeyatts: the columns of PRIMARY KEY (...) INCLUDE (...) come after them in
/// the index, they are not of the key (and may be NULL)
pub(crate) async fn read_primary_key(client: &Client, oid: u32) -> DbResult<Vec<String>> {
    let rows = client
        .query(
            "SELECT a.attname::text FROM pg_index i \
             CROSS JOIN LATERAL unnest(i.indkey::int2[]) WITH ORDINALITY AS k(attnum, place) \
             JOIN pg_attribute a ON a.attrelid = i.indrelid AND a.attnum = k.attnum \
             WHERE i.indrelid = $1 AND i.indisprimary AND k.place <= i.indnkeyatts ORDER BY k.place",
            &[&oid],
        )
        .await
        .map_err(describe)?;
    Ok(rows.iter().map(|row| row.get(0)).collect())
}

pub(crate) async fn read_table_info(
    client: &Client,
    schema: &str,
    table: &str,
) -> DbResult<TableInfo> {
    let relation = find_relation(client, schema, table).await?;
    let pg_columns = read_columns(client, relation.oid).await?;
    let key = read_primary_key(client, relation.oid).await?;
    let (foreign_keys, referenced_by) = read_foreign_keys(client, relation.oid).await?;
    let columns: Vec<ColumnInfo> = pg_columns
        .iter()
        .map(|column| ColumnInfo {
            name: column.name.clone(),
            kind: column.kind.clone(),
            type_name: column.type_name.clone(),
            base_type: (column.base_type != column.type_name).then(|| column.base_type.clone()),
            is_key: key.contains(&column.name),
            is_nullable: column.is_nullable,
            // WHY not of a generated column: its expression is kept where a default is
            default_value: column
                .default_expr
                .clone()
                .filter(|_| column.generated.is_empty()),
            is_auto: column.is_auto(),
            is_generated: !column.generated.is_empty(),
            choices: column.choices.clone(),
        })
        .collect();
    let reason = read_only_reason(&relation.kind, &key, &columns);
    Ok(TableInfo {
        database: schema.to_string(),
        table: table.to_string(),
        kind: relation.kind,
        columns,
        key,
        can_edit: reason.is_empty(),
        read_only_reason: reason,
        engine: String::new(),
        is_transactional: true,
        kept_by_triggers: Vec::new(),
        foreign_keys,
        referenced_by,
    })
}

pub(crate) fn quoted_names(columns: &[ColumnInfo]) -> Vec<String> {
    columns.iter().map(|column| quote(&column.name)).collect()
}

/// "SELECT "a"::text AS "value_0", ... FROM "schema"."table" WHERE (...) ORDER BY ...": every value as its text.
/// columns: the ones of info that are read
// WHY a name of its own for each value: a value keeps the name of its column ("id"::text is named id), and ORDER BY
// "id" would then sort the texts of the result (1, 10, 100, 1000, 2...), not the column of the table
fn make_select_sql(request: &PageRequest, info: &TableInfo, read: &[ColumnInfo]) -> String {
    let terms: Vec<String> = read.iter().map(|column| quote(&column.name)).collect();
    select_sql(request, info, &table_name(info), &terms, &[])
}

/// Every row of a table, for the file of a whole database. is_partitioned: its rows are in its partitions; else the ones
/// of the tables that inherit from it are not its own, and are left out. without: the partitions whose rows are left out
pub(crate) fn make_dump_sql(
    info: &TableInfo,
    read: &[ColumnInfo],
    is_partitioned: bool,
    without: &[u32],
) -> String {
    let terms: Vec<String> = read.iter().map(|column| quote(&column.name)).collect();
    let only = if is_partitioned { "" } else { "ONLY " };
    let source = format!("{only}{}", table_name(info));
    let mut request = PageRequest::whole(&info.database, &info.table);
    if !without.is_empty() {
        let oids: Vec<String> = without.iter().map(u32::to_string).collect();
        request.filter = format!("tableoid <> ALL ('{{{}}}'::oid[])", oids.join(","));
    }
    select_sql(&request, info, &source, &terms, &[])
}

/// The select of a page: the values of the columns, then the size of each one that is cut (takes_file): a page reads
/// only its first bytes, all that it shows of it
// WHY: a table of files (photos, PDFs) would send every file of the page, hundreds of megabytes
fn make_page_sql(request: &PageRequest, info: &TableInfo, ties: &[String]) -> String {
    let mut terms: Vec<String> = info
        .columns
        .iter()
        .map(|column| match takes_file(column) {
            // WHY encode: the text of a bytea is another one when the server writes it as escapes (bytea_output)
            true => format!(
                "encode(substring({} from 1 for {PREVIEW_BYTES}), 'hex')",
                quote(&column.name)
            ),
            false => quote(&column.name),
        })
        .collect();
    let sizes = info.columns.iter().filter(|column| takes_file(column));
    terms.extend(sizes.map(|column| format!("octet_length({})", quote(&column.name))));
    select_sql(request, info, &table_name(info), &terms, ties)
}

/// The SELECT of terms, each one as its text, from the rows of source (the table) the condition takes, in the order of the request (ties:
/// read_ties)
fn select_sql(
    request: &PageRequest,
    info: &TableInfo,
    source: &str,
    terms: &[String],
    ties: &[String],
) -> String {
    let names: HashSet<&str> = info
        .columns
        .iter()
        .map(|column| column.name.as_str())
        .collect();
    let columns: Vec<String> = terms
        .iter()
        .enumerate()
        .map(|(place, term)| {
            let mut value_name = format!("{VALUE_NAME}{place}");
            while names.contains(value_name.as_str()) {
                value_name.push('_');
            }
            format!("{term}::text AS {}", quote(&value_name))
        })
        .collect();
    format!(
        "SELECT {} FROM {}{}{}",
        columns.join(", "),
        source,
        make_where(&request.filter),
        make_order(request, info, order_term, ties)
    )
}

/// The terms that give the rows of a table with no key one order on all its pages (make_order): their place in the
/// table; for a view or a foreign table, which have no such place, a hash of the row. WHY: the server keeps no order
/// between equal values of the chosen column, so a row came on two pages and another on none. [] without a chosen
/// column and a condition (STORED_ORDER_SETTINGS), and for a view without a chosen column (it may have its own order)
async fn read_ties(
    client: &Client,
    request: &PageRequest,
    info: &TableInfo,
) -> DbResult<Vec<String>> {
    let is_ordered = !order_column(request, info).is_empty();
    let has_filter = !request.filter.trim().is_empty();
    if !info.key.is_empty() || !(is_ordered || has_filter) {
        return Ok(Vec::new());
    }
    let relation = find_relation(client, &info.database, &info.table).await?;
    // WHY tableoid too: the partitions of a table count their places apart
    if STORED_KINDS.contains(&relation.relkind.as_str()) {
        return Ok(vec!["tableoid".to_string(), "ctid".to_string()]);
    }
    if !is_ordered {
        return Ok(Vec::new());
    }
    let row = quoted_names(&info.columns).join(", ");
    Ok(vec![format!("hashtextextended(ROW({row})::text, 0)")])
}

// The types PostgreSQL can not order (no btree operator class), an array of them too: a page orders them by their text
const UNORDERED_TYPES: &[&str] = &[
    "json", "xml", "point", "line", "lseg", "box", "path", "polygon", "circle",
];

/// A column in the ORDER BY of a page: its name, or its text for a type PostgreSQL can not order (it would refuse
/// the page)
fn order_term(column: &ColumnInfo) -> String {
    let element_type = column.type_name.trim_end_matches("[]");
    if UNORDERED_TYPES.contains(&element_type) {
        return format!("{}::text", quote(&column.name));
    }
    quote(&column.name)
}

/// A cell of a value the server wrote as text; bytea is written as \x and its hex, or with escapes (bytea_bytes)
fn to_cell(text: Option<&str>, kind: &str) -> CellValue {
    match text {
        None => CellValue::Null,
        Some(text) if kind == "binary" => match bytea_bytes(text) {
            Some(bytes) => binary_cell(&bytes),
            None => CellValue::Text(text.to_string()),
        },
        Some(text) => CellValue::Text(text.to_string()),
    }
}

/// The bytes of a bytea as the server writes it: "\x0a1b..." (hex, the default) or with escapes (bytea_output =
/// escape: "\\" for a backslash, "\ooo" in octal for a byte that is not a printable ASCII letter). None for another
/// text. WHY both: a SET of the session (an old client asks for escape) changes the text of the same bytes
pub(crate) fn bytea_bytes(text: &str) -> Option<Vec<u8>> {
    match text.strip_prefix("\\x") {
        Some(hex) => hex_bytes(hex),
        None => escaped_bytes(text),
    }
}

/// The bytes of a hex text ("0a1b"); None for an odd length or a letter that is not hex
fn hex_bytes(hex: &str) -> Option<Vec<u8>> {
    if !hex.len().is_multiple_of(2) {
        return None;
    }
    (0..hex.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(hex.get(at..at + 2)?, 16).ok())
        .collect()
}

/// The bytes of the escape output of bytea; None for a backslash that is not "\\" or three octal digits
fn escaped_bytes(text: &str) -> Option<Vec<u8>> {
    let letters = text.as_bytes();
    let mut bytes = Vec::with_capacity(letters.len());
    let mut at = 0;
    while at < letters.len() {
        if letters[at] != b'\\' {
            bytes.push(letters[at]);
            at += 1;
            continue;
        }
        if letters.get(at + 1) == Some(&b'\\') {
            bytes.push(b'\\');
            at += 2;
            continue;
        }
        let octal = letters.get(at + 1..at + 4)?;
        if !octal.iter().all(|digit| (b'0'..=b'7').contains(digit)) {
            return None;
        }
        let value = octal
            .iter()
            .fold(0u16, |sum, digit| sum * 8 + u16::from(digit - b'0'));
        bytes.push(u8::try_from(value).ok()?);
        at += 4;
    }
    Some(bytes)
}

/// The cells of a row of make_page_sql
fn page_cells(row: &Row, info: &TableInfo) -> Vec<CellValue> {
    let mut size_place = info.columns.len();
    info.columns
        .iter()
        .enumerate()
        .map(|(place, column)| {
            let text = row.get::<_, Option<&str>>(place);
            if !takes_file(column) {
                return to_cell(text, &column.kind);
            }
            let size = row.get::<_, Option<&str>>(size_place);
            size_place += 1;
            let first = text.and_then(|hex| bytea_bytes(&format!("\\x{hex}")));
            cut_cell(first.as_deref(), size.and_then(|size| size.parse().ok()))
        })
        .collect()
}

/// A page of a table; check_stop before each statement
async fn read_page(
    client: &Client,
    request: &PageRequest,
    check_stop: &(dyn Fn() -> DbResult<()> + Sync),
) -> DbResult<TablePage> {
    let info = read_table_info(client, &request.database, &request.table).await?;
    let ties = read_ties(client, request, &info).await?;
    if !info.key.is_empty() || !ties.is_empty() {
        return read_page_rows(client, request, info, &ties, check_stop).await;
    }
    client
        .batch_execute(&format!("BEGIN READ ONLY; {STORED_ORDER_SETTINGS}"))
        .await
        .map_err(describe)?;
    let page = read_page_rows(client, request, info, &ties, check_stop).await;
    // WHY again: a Stop that reaches the server after its statement ended stops the ROLLBACK, and the connection goes
    // back to the pool
    if client.batch_execute("ROLLBACK").await.is_err() {
        let _ = client.batch_execute("ROLLBACK").await;
    }
    page
}

/// The values of a column for the list of a condition
async fn read_column_values(
    client: &Client,
    request: &ValuesRequest,
    driver: &PostgresDriver,
) -> DbResult<ColumnValues> {
    let info = read_table_info(client, &request.database, &request.table).await?;
    let column = listed_column(&info, request)?;
    let search = driver.search_filter(std::slice::from_ref(&column.name), &request.search)?;
    let name = quote(&column.name);
    // WHY the text of the others: an array, a point or an enum of its own is asked by its text (value_condition)
    let term = match is_compared_type(&column.type_name) {
        true => name.clone(),
        false => format!("{name}::text"),
    };
    let sql = values_sql(&term, &table_name(&info), &search, request);
    // WHY around it: the values are ordered as what they are (2 before 10), and come as their texts
    let sql = format!("SELECT found.value::text FROM ({sql}) AS found(value)");
    let rows = client.query(&sql, &[]).await.map_err(describe)?;
    let values = rows
        .iter()
        .map(|row| to_cell(row.get::<_, Option<&str>>(0), &column.kind))
        .collect();
    Ok(column_values_of(values, request))
}

async fn read_page_rows(
    client: &Client,
    request: &PageRequest,
    info: TableInfo,
    ties: &[String],
    check_stop: &(dyn Fn() -> DbResult<()> + Sync),
) -> DbResult<TablePage> {
    let started = Instant::now();
    let limit = request.limit.min(PAGE_LIMIT_MAX);
    let sql = format!(
        "{} LIMIT {limit} OFFSET {}",
        make_page_sql(request, &info, ties),
        request.offset
    );
    // WHY query, not simple_query: the extended protocol runs one statement, whatever the condition holds
    check_stop()?;
    let rows = client.query(&sql, &[]).await.map_err(describe)?;
    let cells: Vec<Vec<CellValue>> = rows.iter().map(|row| page_cells(row, &info)).collect();
    let total = match known_total(request, cells.len(), limit) {
        Some(total) => total,
        None => {
            check_stop()?;
            let count_sql = format!(
                "SELECT count(*) FROM {}{}",
                table_name(&info),
                make_where(&request.filter)
            );
            let counted: i64 = client
                .query_one(&count_sql, &[])
                .await
                .map_err(describe)?
                .get(0);
            counted.max(0) as u64
        }
    };
    let order_by = order_column(request, &info).to_string();
    Ok(TablePage {
        info,
        rows: cells,
        total,
        offset: request.offset,
        order_by,
        millis: started.elapsed().as_millis() as u64,
        number_texts: Vec::new(),
        unreached: Vec::new(),
    })
}

/// The relations (c) a schema shows: not the partitions, whose rows are the rows of their table, but the ones whose table is
/// in another schema: without them, a schema that holds their rows would look empty
pub(crate) const SHOWN_RELATION: &str =
    "(NOT c.relispartition OR NOT EXISTS (SELECT 1 FROM pg_inherits i JOIN pg_class p ON p.oid = i.inhparent \
        WHERE i.inhrelid = c.oid AND p.relnamespace = c.relnamespace))";

async fn read_database_columns(client: &Client, schema: &str) -> DbResult<Vec<TableColumn>> {
    let rows = client
        .query(
            &format!(
                "SELECT c.relname::text, a.attname::text, format_type(a.atttypid, a.atttypmod) \
             FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace \
             JOIN pg_attribute a ON a.attrelid = c.oid \
             WHERE n.nspname = $1 AND c.relkind IN ('r', 'p', 'f', 'v', 'm') AND {SHOWN_RELATION} \
               AND a.attnum > 0 AND NOT a.attisdropped \
             ORDER BY c.relname, a.attnum LIMIT $2"
            ),
            &[&schema, &(COLUMN_NAMES_MAX as i64)],
        )
        .await
        .map_err(describe)?;
    Ok(rows
        .iter()
        .map(|row| TableColumn {
            table: row.get(0),
            name: row.get(1),
            type_name: row.get(2),
        })
        .collect())
}

/// The schema of the names a run does not qualify, then public (its functions and types); "": as the session has it.
/// WHY its error is not read: SET fails only in a transaction that failed, and the run must still reach its ROLLBACK.
async fn set_search_path(conn: &Conn, schema: &str) {
    if schema.is_empty() {
        return;
    }
    let path = if schema == PUBLIC {
        quote(PUBLIC)
    } else {
        format!("{}, {}", quote(schema), quote(PUBLIC))
    };
    let _ = conn
        .client
        .batch_execute(&format!("SET search_path TO {path}"))
        .await;
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum TransactionState {
    Closed,
    Open,
    /// An error stopped it: the server takes no more statement in it, and its COMMIT is a ROLLBACK
    Failed,
}

/// Whether a transaction is open on the connection. WHY a savepoint: PostgreSQL makes one only in a transaction, and
/// says so; None: the connection did not answer.
async fn transaction_state(client: &Client) -> Option<TransactionState> {
    let mut made = client.batch_execute("SAVEPOINT ozden_db_probe").await;
    // WHY asked again: a Stop that reaches the server after its statement ended stops this one
    if made.as_ref().err().and_then(|error| error.code()) == Some(&SqlState::QUERY_CANCELED) {
        made = client.batch_execute("SAVEPOINT ozden_db_probe").await;
    }
    match made {
        Ok(()) => {
            let _ = client
                .batch_execute("RELEASE SAVEPOINT ozden_db_probe")
                .await;
            Some(TransactionState::Open)
        }
        Err(error) => match error.code() {
            Some(code) if *code == SqlState::NO_ACTIVE_SQL_TRANSACTION => {
                Some(TransactionState::Closed)
            }
            Some(code) if *code == SqlState::IN_FAILED_SQL_TRANSACTION => {
                Some(TransactionState::Failed)
            }
            _ => None,
        },
    }
}

/// true: a transaction is open on the connection (also one that failed)
async fn is_in_transaction(client: &Client) -> bool {
    matches!(
        transaction_state(client).await,
        Some(TransactionState::Open | TransactionState::Failed)
    )
}

/// true: statement is a COMMIT of a transaction an error stopped. WHY asked before it runs: PostgreSQL rolls such a
/// transaction back and answers with no error, only with another word (ROLLBACK), which tokio-postgres does not give.
async fn is_failed_commit(conn: &Conn, statement: &str) -> bool {
    let word = first_word(statement).to_uppercase();
    COMMIT_WORDS.contains(&word.as_str())
        && transaction_state(&conn.client).await == Some(TransactionState::Failed)
}

/// true: an UPDATE or a DELETE (or a WITH that holds one) reads its whole table to find its rows. Its plan is asked
/// with the scans of a whole table turned off, in a transaction (or a savepoint) that is taken back at once.
async fn may_change_every_row(conn: &Conn, statement: &str) -> bool {
    // WHY: EXPLAIN ANALYZE runs the statement it plans
    let statement = analyzed_statement(statement).unwrap_or(statement);
    let word = first_word(statement);
    if !FINDING_WORDS.contains(&word.as_str()) {
        return false;
    }
    let client = &conn.client;
    let in_transaction = is_in_transaction(client).await;
    let (open, close) = if in_transaction {
        (
            "SAVEPOINT ozden_db_plan",
            "ROLLBACK TO SAVEPOINT ozden_db_plan; RELEASE SAVEPOINT ozden_db_plan",
        )
    } else {
        ("BEGIN", "ROLLBACK")
    };
    let opened = client
        .batch_execute(&format!("{open}; SET LOCAL enable_seqscan = off"))
        .await;
    let plan = match opened {
        Ok(()) => client
            .simple_query(&format!("EXPLAIN (FORMAT JSON) {statement}"))
            .await
            .ok(),
        Err(_) => None,
    };
    let _ = client.batch_execute(close).await;
    conn.take_notices();
    // WHY false on an error: the statement runs, and its own error says what is wrong
    let Some(text) = plan.and_then(|messages| first_value(&messages)) else {
        return false;
    };
    serde_json::from_str::<Json>(&text).is_ok_and(|json| plan_scans_whole_table(&json))
}

fn first_value(messages: &[SimpleQueryMessage]) -> Option<String> {
    messages.iter().find_map(|message| match message {
        SimpleQueryMessage::Row(row) => row.get(0).map(str::to_string),
        _ => None,
    })
}

fn node_type(node: &Json) -> &str {
    node["Node Type"].as_str().unwrap_or_default()
}

fn child_plans(node: &Json) -> impl Iterator<Item = &Json> {
    node["Plans"].as_array().into_iter().flatten()
}

/// The plan of EXPLAIN (FORMAT JSON) has a change (ModifyTable) whose own table is read by a Seq Scan
pub(crate) fn plan_scans_whole_table(plan: &Json) -> bool {
    let roots: Vec<&Json> = match plan.as_array() {
        Some(items) => items.iter().map(|item| &item["Plan"]).collect(),
        None => vec![&plan["Plan"]],
    };
    roots.into_iter().any(has_whole_scan)
}

fn has_whole_scan(node: &Json) -> bool {
    if node_type(node) == "ModifyTable" {
        let target = node["Relation Name"].as_str().unwrap_or_default();
        if child_plans(node).any(|child| scans_target(child, target, true)) {
            return true;
        }
    }
    child_plans(node).any(has_whole_scan)
}

/// direct: only the nodes of PASSING_NODES are between the change and this node (a Seq Scan there reads a part of
/// the table being changed, whatever its name)
fn scans_target(node: &Json, target: &str, direct: bool) -> bool {
    let relationship = node["Parent Relationship"].as_str().unwrap_or_default();
    if SUB_PLANS.contains(&relationship) {
        return false;
    }
    let kind = node_type(node);
    if kind == "Seq Scan" {
        return direct || node["Relation Name"].as_str() == Some(target);
    }
    let passes = direct && PASSING_NODES.contains(&kind);
    child_plans(node).any(|child| scans_target(child, target, passes))
}

/// The types of the columns of a statement that gives rows, read before it runs (None: it gives none, or they can
/// not be read). Err: the error of the statement (it would fail the same way when it runs).
async fn result_types(conn: &Conn, statement: &str) -> DbResult<Option<Vec<Type>>> {
    let word = first_word(statement).to_uppercase();
    if !ROW_WORDS.contains(&word.as_str()) {
        return Ok(None);
    }
    let prepared = conn.client.prepare(statement).await.map_err(describe)?;
    Ok(Some(
        prepared
            .columns()
            .iter()
            .map(|column| column.type_().clone())
            .collect(),
    ))
}

fn column_of_result(name: &str, type_of: Option<&Type>) -> ColumnInfo {
    let type_name = type_of
        .map(|item| item.name().to_string())
        .unwrap_or_default();
    let kind = match type_name.as_str() {
        "bytea" => "binary",
        "json" | "jsonb" => "json",
        "int2" | "int4" | "int8" | "numeric" | "float4" | "float8" | "money" | "oid" => "number",
        "date" | "time" | "timetz" | "timestamp" | "timestamptz" | "interval" => "date",
        _ => "text",
    };
    ColumnInfo {
        name: name.to_string(),
        kind: kind.to_string(),
        type_name,
        base_type: None,
        is_key: false,
        is_nullable: true,
        default_value: None,
        is_auto: false,
        is_generated: false,
        choices: Vec::new(),
    }
}

/// One statement with the simple query (every value as its text): its rows (the first QUERY_ROW_LIMIT kept, all of
/// them counted) or the count of the rows it changed
async fn run_statement(conn: &Conn, statement: &str) -> DbResult<QueryResult> {
    let types = result_types(conn, statement).await?.unwrap_or_default();
    let stream = conn
        .client
        .simple_query_raw(statement)
        .await
        .map_err(describe)?;
    futures::pin_mut!(stream);
    let mut result = QueryResult {
        has_rows: false,
        columns: Vec::new(),
        rows: Vec::new(),
        row_count: 0,
        affected_rows: 0,
        last_insert_id: None,
        warnings: 0,
    };
    while let Some(message) = stream.next().await {
        match message.map_err(describe)? {
            SimpleQueryMessage::RowDescription(columns) => {
                result.has_rows = true;
                result.columns = columns
                    .iter()
                    .enumerate()
                    .map(|(place, column)| column_of_result(column.name(), types.get(place)))
                    .collect();
            }
            SimpleQueryMessage::Row(row) => {
                result.row_count += 1;
                if result.rows.len() < QUERY_ROW_LIMIT {
                    let cells = result
                        .columns
                        .iter()
                        .enumerate()
                        .map(|(place, column)| to_cell(row.get(place), &column.kind))
                        .collect();
                    result.rows.push(cells);
                }
            }
            SimpleQueryMessage::CommandComplete(count) if !result.has_rows => {
                result.affected_rows = count;
            }
            _ => {}
        }
    }
    Ok(result)
}

/// A transaction a run without a session left open is taken back (as MySQL does when its connection goes back to
/// the pool); the text says so
async fn take_back_open_transaction(conn: &Conn) -> Option<String> {
    if !is_in_transaction(&conn.client).await {
        return None;
    }
    let _ = conn.client.batch_execute("ROLLBACK").await;
    Some(LEFT_OPEN_TEXT.to_string())
}

/// The rows of the cursor EXPORT_CURSOR into the file, one by one as the server sends them
async fn write_cursor(
    conn: &Conn,
    columns: &[ColumnInfo],
    names: SqlNames,
    format: ExportFormat,
    out: &mut (dyn Write + Send),
) -> DbResult<Exported> {
    let mut writer = ExportWriter::start(out, format, columns, names)?;
    write_fetched(conn, columns, &mut writer).await?;
    writer.finish()
}

/// The rows of select into the file of a whole database (the caller has a transaction open); returns their count
pub(crate) async fn write_dump_rows(
    conn: &Conn,
    select: &str,
    columns: &[ColumnInfo],
    names: SqlNames,
    file: &mut DumpWriter<'_>,
) -> DbResult<u64> {
    declare_cursor(conn, select).await?;
    let mut writer = ExportWriter::part(file, columns, names);
    write_fetched(conn, columns, &mut writer).await?;
    let exported = writer.finish()?;
    conn.client
        .batch_execute(&format!("CLOSE {EXPORT_CURSOR}"))
        .await
        .map_err(describe)?;
    Ok(exported.rows)
}

async fn declare_cursor(conn: &Conn, select: &str) -> DbResult<()> {
    conn.client
        .execute(
            &format!("DECLARE {EXPORT_CURSOR} NO SCROLL CURSOR FOR {select}"),
            &[],
        )
        .await
        .map(drop)
        .map_err(describe)
}

async fn write_fetched(
    conn: &Conn,
    columns: &[ColumnInfo],
    writer: &mut ExportWriter<'_>,
) -> DbResult<()> {
    let stream = conn
        .client
        .simple_query_raw(&format!("FETCH ALL FROM {EXPORT_CURSOR}"))
        .await
        .map_err(describe)?;
    futures::pin_mut!(stream);
    while let Some(message) = stream.next().await {
        let SimpleQueryMessage::Row(row) = message.map_err(describe)? else {
            continue;
        };
        let values: Vec<Option<Vec<u8>>> = columns
            .iter()
            .enumerate()
            .map(|(place, column)| {
                row.get(place).map(|text| match column.kind.as_str() {
                    "binary" => bytea_bytes(text).unwrap_or_else(|| text.as_bytes().to_vec()),
                    _ => text.as_bytes().to_vec(),
                })
            })
            .collect();
        let refs: Vec<Option<&[u8]>> = values.iter().map(|value| value.as_deref()).collect();
        writer.write_row(&refs)?;
    }
    Ok(())
}

/// The settings of an export, for the transaction only (SET LOCAL). WHY: a SET of the SQL tab (its session exports
/// a query) or of the database or the role changes the text of a value: DateStyle 'SQL, DMY' writes 3 April as
/// 03/04/2026 (read as 4 March where the order is MDY), bytea_output escape writes other letters, extra_float_digits
/// 0 cuts a float. ISO dates, hex bytes, every digit of a float and the default intervals read the same everywhere
pub(crate) const SAME_TEXT_IN_ANY_SESSION: &str =
    "SET LOCAL DateStyle = 'ISO'; SET LOCAL IntervalStyle = 'postgres'; \
     SET LOCAL bytea_output = 'hex'; SET LOCAL extra_float_digits = 3";

/// Runs select in a read-only transaction through a cursor (declared with the extended protocol: one statement) and
/// writes its rows, then the next numbers of sequences (the ones of the table the file makes; [] for none)
async fn export_select(
    conn: &Conn,
    select: &str,
    columns: &[ColumnInfo],
    mut names: SqlNames,
    sequences: &[OwnSequence],
    format: ExportFormat,
    out: &mut (dyn Write + Send),
) -> DbResult<Exported> {
    conn.client
        .batch_execute("BEGIN READ ONLY")
        .await
        .map_err(describe)?;
    let written = async {
        conn.client
            .batch_execute(SAME_TEXT_IN_ANY_SESSION)
            .await
            .map_err(describe)?;
        declare_cursor(conn, select).await?;
        // WHY after the cursor: a number given while the file is written is then never below the rows it has
        names.after_rows = read_numbers_sql(&conn.client, &names.table, sequences).await?;
        write_cursor(conn, columns, names, format, out).await
    }
    .await;
    let _ = conn.client.batch_execute("ROLLBACK").await;
    written
}

/// export_query on conn: in a transaction that can not change data (export_select)
async fn export_read_only(
    conn: &Conn,
    database: &str,
    statement: &str,
    format: ExportFormat,
    out: &mut (dyn Write + Send),
) -> DbResult<Exported> {
    set_search_path(conn, database).await;
    let prepared = conn.client.prepare(statement).await.map_err(describe)?;
    let columns: Vec<ColumnInfo> = prepared
        .columns()
        .iter()
        .map(|column| column_of_result(column.name(), Some(column.type_())))
        .collect();
    let names = SqlNames {
        table: table_of_result(&conn.client, prepared.columns()).await,
        columns: quoted_names(&columns),
        source: "a query".to_string(),
        dialect: SqlDialect::Postgres,
        overrides_identity: false,
        structure: String::new(),
        after_rows: String::new(),
    };
    export_select(conn, statement, &columns, names, &[], format, out).await
}

/// The table of the columns of a result ("result" when they come from more than one, or from none)
async fn table_of_result(client: &Client, columns: &[tokio_postgres::Column]) -> String {
    let first = columns.first().and_then(tokio_postgres::Column::table_oid);
    let is_one_table = columns.iter().all(|column| column.table_oid() == first);
    let (Some(oid), true) = (first, is_one_table) else {
        return quote("result");
    };
    let row = client
        .query_opt(
            "SELECT n.nspname::text, c.relname::text FROM pg_class c \
             JOIN pg_namespace n ON n.oid = c.relnamespace WHERE c.oid = $1",
            &[&oid],
        )
        .await;
    match row {
        Ok(Some(row)) => format!(
            "{}.{}",
            quote(&row.get::<_, String>(0)),
            quote(&row.get::<_, String>(1))
        ),
        _ => quote("result"),
    }
}

#[async_trait]
impl Driver for PostgresDriver {
    fn server_version(&self) -> String {
        self.version.clone()
    }

    async fn children(&self, path: &[String]) -> DbResult<Vec<TreeNode>> {
        let conn = self.pool.get().await?;
        let nodes = match path {
            [] => conn
                .client
                .query(
                    "SELECT nspname::text FROM pg_namespace \
                     WHERE nspname NOT LIKE 'pg\\_%' AND nspname <> 'information_schema' ORDER BY nspname",
                    &[],
                )
                .await
                .map(|rows| {
                    rows.iter()
                        .map(|row| TreeNode {
                            name: row.get(0),
                            kind: "database".to_string(),
                            has_children: true,
                        })
                        .collect()
                }),
            [schema] => conn
                .client
                .query(
                    &format!("SELECT c.relname::text, c.relkind::text FROM pg_class c \
                     JOIN pg_namespace n ON n.oid = c.relnamespace \
                     WHERE n.nspname = $1 AND c.relkind IN ('r', 'p', 'f', 'v', 'm') AND {SHOWN_RELATION} \
                     ORDER BY c.relname"),
                    &[schema],
                )
                .await
                .map(|rows| {
                    rows.iter()
                        .map(|row| {
                            let relkind: String = row.get(1);
                            let kind = if relkind == "v" || relkind == "m" {
                                "view"
                            } else {
                                "table"
                            };
                            TreeNode {
                                name: row.get(0),
                                kind: kind.to_string(),
                                has_children: false,
                            }
                        })
                        .collect()
                }),
            _ => Ok(Vec::new()),
        };
        self.pool.put(conn);
        nodes.map_err(describe)
    }

    async fn table_info(&self, database: &str, table: &str) -> DbResult<TableInfo> {
        let conn = self.pool.get().await?;
        let info = read_table_info(&conn.client, database, table).await;
        self.pool.put(conn);
        info
    }

    fn row_filter(&self, columns: &[String], values: &[CellValue]) -> DbResult<String> {
        row_filter(columns, values)
    }

    fn search_filter(&self, columns: &[String], text: &str) -> DbResult<String> {
        let term = |column: &str| format!("{}::text", quote(column));
        crate::grid::search_filter(
            columns,
            text,
            term,
            "ILIKE",
            crate::pg_schema::value_literal,
        )
    }

    fn value_filter(
        &self,
        filter: &str,
        column: &str,
        type_name: &str,
        value: &CellValue,
    ) -> DbResult<String> {
        value_filter(
            filter,
            &quote(column),
            value,
            || value_condition(column, type_name, value),
            crate::pg_sql::without_line_comments,
        )
    }

    fn filter_text(&self, columns: &[FilterColumn], rows: &[FilterRow]) -> FilterText {
        write_filter(&PostgresDialect, columns, rows)
    }

    fn filter_rows(&self, columns: &[FilterColumn], filter: &str) -> Vec<FilterRow> {
        read_filter(&PostgresDialect, columns, filter)
    }

    async fn column_values(&self, request: &ValuesRequest) -> DbResult<ColumnValues> {
        let conn = self.pool.get().await?;
        let key = &request.cancel_key;
        self.running.start(key, conn.stopper());
        let read = read_column_values(&conn.client, request, self).await;
        self.running.end(key);
        self.pool.put(conn);
        read
    }

    async fn database_foreign_keys(&self, database: &str) -> DbResult<Vec<crate::ForeignKey>> {
        let conn = self.pool.get().await?;
        let keys = read_database_foreign_keys(&conn.client, database).await;
        self.pool.put(conn);
        keys
    }

    async fn page_sql(&self, request: &PageRequest) -> DbResult<String> {
        check_condition(&request.filter)?;
        let info = self.table_info(&request.database, &request.table).await?;
        let conn = self.pool.get().await?;
        let ties = read_ties(&conn.client, request, &info).await;
        self.pool.put(conn);
        Ok(page_sql_text(
            request,
            &info,
            &table_name(&info),
            order_term,
            &ties?,
        ))
    }

    async fn database_columns(&self, database: &str) -> DbResult<Vec<TableColumn>> {
        let conn = self.pool.get().await?;
        let columns = read_database_columns(&conn.client, database).await;
        self.pool.put(conn);
        columns
    }

    async fn table_structure(&self, database: &str, table: &str) -> DbResult<TableStructure> {
        let conn = self.pool.get().await?;
        let structure = read_structure(&conn.client, database, table).await;
        self.pool.put(conn);
        structure
    }

    async fn table_page(&self, request: &PageRequest) -> DbResult<TablePage> {
        check_condition(&request.filter)?;
        let conn = self.pool.get().await?;
        let key = &request.cancel_key;
        let has_key = !key.is_empty();
        if has_key {
            self.running.start(key, conn.stopper());
        }
        let check_stop = || match has_key {
            true => self.running.check(key),
            false => Ok(()),
        };
        let page = read_page(&conn.client, request, &check_stop).await;
        if has_key {
            self.running.end(key);
        }
        self.pool.put(conn);
        page
    }

    async fn save_changes(&self, database: &str, table: &str, edits: &TableEdits) -> DbResult<u64> {
        let ask = |id| self.ask_committed(id);
        let is_written = self
            .doubts
            .is_written_already(database, table, edits, ask)
            .await?;
        if is_written {
            return Ok(edits.count() as u64);
        }
        let mut conn = self.pool.get().await?;
        let saved = async {
            let info = read_table_info(&conn.client, database, table).await?;
            if !info.can_edit {
                return Err(SaveError::Failed(info.read_only_reason));
            }
            edits.check_key(&info)?;
            let statements = make_statements(&info, edits)?;
            write_statements(&mut conn.client, &statements).await
        }
        .await;
        self.pool.put(conn);
        match saved {
            Ok(()) => Ok(edits.count() as u64),
            Err(SaveError::Failed(error)) => Err(error),
            Err(SaveError::NoAnswer(witness)) => {
                let is_written = self
                    .doubts
                    .settle(database, table, edits, witness, ask)
                    .await?;
                match is_written {
                    true => Ok(edits.count() as u64),
                    false => Err(NOT_SAVED_TEXT.to_string()),
                }
            }
        }
    }

    async fn cell_bytes(
        &self,
        database: &str,
        table: &str,
        cell: &CellRequest,
    ) -> DbResult<Vec<u8>> {
        let conn = self.pool.get().await?;
        let read = async {
            let info = read_table_info(&conn.client, database, table).await?;
            let (sql, values) = cell_select(&info, cell)?;
            let rows = conn
                .client
                .query(sql.as_str(), &params_of(&values))
                .await
                .map_err(describe)?;
            let cells = rows
                .iter()
                .map(|row| row.try_get::<_, Option<Vec<u8>>>(0).map_err(describe))
                .collect::<DbResult<Vec<_>>>()?;
            checked_cell(&info, cell, cells)
        }
        .await;
        self.pool.put(conn);
        read
    }

    async fn save_sql(&self, database: &str, table: &str, edits: &TableEdits) -> DbResult<String> {
        let conn = self.pool.get().await?;
        let text = async {
            let info = read_table_info(&conn.client, database, table).await?;
            if !info.can_edit {
                return Err(info.read_only_reason);
            }
            save_sql(&info, edits)
        }
        .await;
        self.pool.put(conn);
        text
    }

    async fn run_query(
        &self,
        database: &str,
        sql: &str,
        allow_every_row: bool,
    ) -> DbResult<QueryRun> {
        // WHY a connection of its own: a SET or a temporary table of the run must not reach the pool
        let conn = open_conn(&self.pool.target).await?;
        let mut run = self.run_on(&conn, "", database, sql, allow_every_row).await;
        if let Some(left_open) = take_back_open_transaction(&conn).await {
            run.notice = Some(left_open);
        }
        Ok(run)
    }

    async fn run_in_session(
        &self,
        session: &str,
        database: &str,
        sql: &str,
        allow_every_row: bool,
    ) -> DbResult<QueryRun> {
        let slot = self.slot(session);
        let mut held = slot.lock().await;
        self.running.wait(session);
        let run = self
            .run_in_slot(&mut held, session, database, sql, allow_every_row)
            .await;
        self.running.end(session);
        run
    }

    async fn close_session(&self, session: &str) {
        let Some(slot) = lock(&self.sessions).remove(session) else {
            return;
        };
        // WHY stopped first: its run holds the session until it ends
        let _ = self.cancel_query(session).await;
        let mut held = slot.lock().await;
        // WHY a closed connection is enough: the server takes back a transaction still open in it
        held.conn = None;
        held.in_transaction = false;
    }

    async fn schema_sql(
        &self,
        database: &str,
        table: &str,
        change: &SchemaChange,
    ) -> DbResult<String> {
        let conn = self.pool.get().await?;
        let statements = statements_of(&conn.client, database, table, change).await;
        self.pool.put(conn);
        Ok(statements?
            .iter()
            .map(|statement| format!("{statement};"))
            .collect::<Vec<_>>()
            .join("\n"))
    }

    async fn change_schema(
        &self,
        database: &str,
        table: &str,
        change: &SchemaChange,
    ) -> DbResult<()> {
        let mut conn = self.pool.get().await?;
        let changed = run_change(&mut conn.client, database, table, change).await;
        self.pool.put(conn);
        changed
    }

    async fn database_content(&self, database: &str) -> DbResult<DatabaseContent> {
        let conn = self.pool.get().await?;
        let content = read_content(&conn.client, database).await;
        self.pool.put(conn);
        content
    }

    fn database_sql(&self, database: &str, change: DatabaseChange) -> DbResult<String> {
        pg_databases::statement_of(database, change)
    }

    async fn change_database(&self, database: &str, change: DatabaseChange) -> DbResult<()> {
        let mut conn = self.pool.get().await?;
        let changed = pg_databases::run_change(&mut conn.client, database, change).await;
        self.pool.put(conn);
        changed
    }

    async fn export_database(
        &self,
        request: &DatabaseExport,
        progress: &Progress,
        out: &mut (dyn Write + Send),
    ) -> DbResult<DatabaseExported> {
        let conn = open_conn(&self.pool.target).await?;
        let key = &request.cancel_key;
        self.running.start(key, conn.stopper());
        let exported = pg_dump::export_database(&conn, &self.version, request, progress, out).await;
        self.running.end(key);
        progress.end(exported)
    }

    async fn import_database(
        &self,
        request: &DatabaseImport,
        file: &Path,
        progress: &Progress,
    ) -> DbResult<DatabaseImported> {
        let opened = progress.end(pg_restore::open_file(file, progress))?;
        let conn = open_conn(&self.pool.target).await?;
        let key = &request.cancel_key;
        self.running.start(key, conn.stopper());
        let imported = pg_restore::import_file(&conn.client, &request.database, opened).await;
        self.running.end(key);
        progress.end(imported)
    }

    async fn export_table(
        &self,
        request: &PageRequest,
        format: ExportFormat,
        out: &mut (dyn Write + Send),
    ) -> DbResult<Exported> {
        check_condition(&request.filter)?;
        let conn = open_conn(&self.pool.target).await?;
        let info = read_table_info(&conn.client, &request.database, &request.table).await?;
        let columns = export_columns(&info, format);
        let select = make_select_sql(request, &info, &columns);
        let relation = find_relation(&conn.client, &request.database, &request.table).await?;
        let mut sequences = read_own_sequences(&conn.client, relation.oid).await?;
        let overrides_identity = sequences.iter().any(OwnSequence::is_always);
        // WHY none for the rows alone: they go into a table that is there, and its numbers may be further on
        if format != ExportFormat::SqlWithStructure {
            sequences.clear();
        }
        let names = SqlNames {
            table: table_name(&info),
            columns: quoted_names(&columns),
            source: table_name(&info),
            dialect: SqlDialect::Postgres,
            overrides_identity,
            structure: self.export_structure(request, format).await?,
            after_rows: String::new(),
        };
        export_select(&conn, &select, &columns, names, &sequences, format, out).await
    }

    async fn import_csv(
        &self,
        import: &CsvImport,
        input: &mut (dyn BufRead + Send),
    ) -> DbResult<u64> {
        let mut conn = open_conn(&self.pool.target).await?;
        let info = read_table_info(&conn.client, &import.database, &import.table).await?;
        match import_rows(&mut conn.client, &info, import, input).await {
            Ok(count) => Ok(count),
            Err(SaveError::Failed(error)) => Err(error),
            Err(SaveError::NoAnswer(_)) => Err(IMPORT_IN_DOUBT_TEXT.to_string()),
        }
    }

    async fn export_query(
        &self,
        session: &str,
        database: &str,
        sql: &str,
        format: ExportFormat,
        out: &mut (dyn Write + Send),
    ) -> DbResult<Exported> {
        let statement = one_statement(sql)?;
        if session.is_empty() {
            let conn = open_conn(&self.pool.target).await?;
            return export_read_only(&conn, database, statement, format, out).await;
        }
        let slot = self.slot(session);
        let held = slot.lock().await;
        // WHY refused: the end of the export would roll the open one back
        if held.in_transaction {
            return Err(EXPORT_IN_TRANSACTION_TEXT.to_string());
        }
        let conn = held
            .conn
            .as_ref()
            .filter(|conn| !conn.client.is_closed())
            .ok_or(EXPORT_LOST_TEXT)?;
        let key = export_key(session);
        self.running.start(&key, conn.stopper());
        let exported = export_read_only(conn, database, statement, format, out).await;
        self.running.end(&key);
        conn.take_notices();
        exported
    }

    async fn cancel_query(&self, session: &str) -> DbResult<bool> {
        let token = match self.running.stop(session) {
            None => return Ok(false),
            // (its connection is not open yet: the run sees the mark)
            Some(None) => return Ok(true),
            Some(Some(stopper)) => stopper.token,
        };
        let cancel = async || match self.cancel_tls() {
            Some(tls) => token.cancel_query(tls).await,
            None => token.cancel_query(NoTls).await,
        };
        cancel().await.map_err(describe)?;
        let mut sent = 1;
        while self.running.must_cancel_again(session, sent).await {
            // (an error: the connection of the query is gone, and the query with it)
            let _ = cancel().await;
            sent += 1;
        }
        Ok(true)
    }

    async fn close(&self) {
        // WHY cancel_query(): one cancel may come between two statements of a script, which would be written to its end.
        // WHY all stopped at once: a script must not go on while the cancel of another one is on its way
        let sessions = self.running.stop_all();
        let waits = self.lock_waits().await;
        self.running
            .cancel_all(&sessions, &waits, |session| self.cancel_query(session))
            .await;
        let slots: Vec<Slot> = lock(&self.sessions).drain().map(|(_, slot)| slot).collect();
        for slot in slots {
            slot.lock().await.conn = None;
        }
        lock(&self.pool.idle).clear();
    }
}

#[cfg(test)]
mod tests {
    use super::{bytea_bytes, kind_of_type, plan_scans_whole_table};
    use serde_json::json;

    #[test]
    fn a_plan_that_reads_the_whole_table_is_asked() {
        let seq = json!([{ "Plan": { "Node Type": "ModifyTable", "Relation Name": "customers",
            "Plans": [{ "Node Type": "Seq Scan", "Relation Name": "customers" }] } }]);
        assert!(plan_scans_whole_table(&seq));
        let index = json!([{ "Plan": { "Node Type": "ModifyTable", "Relation Name": "customers",
            "Plans": [{ "Node Type": "Index Scan", "Relation Name": "customers" }] } }]);
        assert!(!plan_scans_whole_table(&index));
        // WHY not asked: the other table of the FROM is read whole, the changed one by its index
        let join = json!([{ "Plan": { "Node Type": "ModifyTable", "Relation Name": "orders",
            "Plans": [{ "Node Type": "Nested Loop", "Plans": [
                { "Node Type": "Seq Scan", "Relation Name": "cities" },
                { "Node Type": "Index Scan", "Relation Name": "orders" }] }] } }]);
        assert!(!plan_scans_whole_table(&join));
        let parts = json!([{ "Plan": { "Node Type": "ModifyTable", "Relation Name": "logs",
            "Plans": [{ "Node Type": "Append", "Plans": [
                { "Node Type": "Seq Scan", "Relation Name": "logs_2026" }] }] } }]);
        assert!(plan_scans_whole_table(&parts));
        let in_with = json!([{ "Plan": { "Node Type": "CTE Scan", "Plans": [
            { "Node Type": "ModifyTable", "Relation Name": "t", "Parent Relationship": "InitPlan",
              "Plans": [{ "Node Type": "Seq Scan", "Relation Name": "t" }] }] } }]);
        assert!(plan_scans_whole_table(&in_with));
        let select = json!([{ "Plan": { "Node Type": "Seq Scan", "Relation Name": "t" } }]);
        assert!(!plan_scans_whole_table(&select));
    }

    #[test]
    fn the_values_and_their_kinds() {
        assert_eq!(
            bytea_bytes("\\x89504e47"),
            Some(vec![0x89, 0x50, 0x4e, 0x47])
        );
        assert_eq!(bytea_bytes("\\x"), Some(Vec::new()));
        assert_eq!(bytea_bytes("plain"), Some(b"plain".to_vec()));
        assert_eq!(
            bytea_bytes("\\000\\377\\\\a"),
            Some(vec![0, 255, b'\\', b'a'])
        );
        assert_eq!(bytea_bytes("\\400"), None);
        assert_eq!(bytea_bytes("\\+12"), None);
        assert_eq!(bytea_bytes("a\\"), None);
        assert_eq!(bytea_bytes("\\x8"), None);
        assert_eq!(kind_of_type("int4", "N"), "number");
        assert_eq!(kind_of_type("timestamptz", "D"), "date");
        assert_eq!(kind_of_type("interval", "T"), "date");
        assert_eq!(kind_of_type("jsonb", "U"), "json");
        assert_eq!(kind_of_type("bytea", "U"), "binary");
        assert_eq!(kind_of_type("bool", "B"), "text");
        assert_eq!(kind_of_type("_int4", "A"), "text");
    }
}
