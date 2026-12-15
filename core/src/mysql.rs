// Bismillah
//
// mysql.rs - Ozden DB v0.3
// THE DRIVER OF MYSQL (and MariaDB): a pool of connections of mysql_async. The rows are read with the text protocol,
// so every value is the text the server wrote (see CellValue). The edits of a table (changed cells, new rows,
// deleted rows) are written in one transaction, each row found by its primary key.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::databases::{DatabaseChange, DatabaseContent};
use crate::doubt::{Answer, Doubts, SaveError, NOT_SAVED_TEXT};
use crate::dump::{DatabaseExport, DatabaseExported, DumpContent, Progress, STOPPED_TEXT};
use crate::export::export_columns;
use crate::filter::{read_filter, write_filter};
use crate::grid::{
    binary_cell, cell_sql, changed_text, check_editable, checked_cell, column_values_of, cut_cell,
    deleted_changed_text, describe_row, export_key, fill_marks, known_total, listed_column,
    make_order, make_where, order_column, page_sql_text, read_only_reason, row_gone_text,
    save_sql_text, shown_bytes, takes_file, value_filter, values_sql, waits_of, Running,
    EXPORT_IN_TRANSACTION_TEXT, EXPORT_LOST_TEXT, NOT_ADDED_TEXT, NOT_ALONE_TEXT, PREVIEW_BYTES,
    SAVE_PART_WRITTEN, WAITS_ASK_LIMIT,
};
use crate::mysql_databases::{self, read_content};
use crate::mysql_dump;
use crate::mysql_exact::{
    as_sent_text, float_as_double, float_text, forget, is_float_type, prepare_exact,
};
use crate::mysql_import::import_rows;
use crate::mysql_kept::made_text;
use crate::mysql_links::{
    literal_of, read_database_foreign_keys, read_foreign_keys, row_filter, value_condition,
    MySqlDialect,
};
use crate::mysql_moments::{check_moments, check_no_moment, file_term, query_in_utc, InUtc};
use crate::mysql_restore;
use crate::mysql_schema::{
    definition_of, is_mariadb_json, read_mariadb_check, statement_of, ColumnRow, SchemaContext,
};
use crate::mysql_sessions::{
    answers, end_session, make_ready, read_state, say_new_session, told_state, QuerySessions,
    LOST_IN_RUN_TEXT,
};
use crate::mysql_sql::Script;
use crate::mysql_type::TypeCheck;
use crate::mysql_witness::{BeforeSave, Witness};
use crate::read_only::{check_statement, READ_ONLY_TEXT};
use crate::restore::{DatabaseImport, DatabaseImported};
use crate::sql::first_word;
use crate::written::Keeper;
use crate::{
    check_condition, one_statement, CellEdit, CellRequest, CellValue, ColumnDetail, ColumnInfo,
    ColumnValues, ConnectionSettings, CsvImport, DbResult, Driver, ExportFormat, ExportWriter,
    Exported, FilterColumn, FilterRow, FilterText, IndexInfo, PageRequest, QueryResult, QueryRun,
    RowChange, SchemaChange, SqlDialect, SqlNames, TableColumn, TableEdits, TableInfo, TablePage,
    TableStructure, TreeNode, Tunnel, ValuesRequest, COLUMN_NAMES_MAX, PAGE_LIMIT_MAX,
    QUERY_ROW_LIMIT,
};
use async_trait::async_trait;
use futures::future::join_all;
use mysql_async::consts::ColumnType;
use mysql_async::prelude::*;
use mysql_async::{
    Column, Conn, Opts, OptsBuilder, Pool, PoolConstraints, PoolOpts, SslOpts, Statement, TxOpts,
    Value,
};
use std::collections::HashMap;
use std::future::Future;
use std::io::{BufRead, Write};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering as AtomicOrdering};
use std::time::{Duration, Instant};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// How long the pool keeps a connection nobody uses. WHY: without it every request of the window logs in again (a page
/// of rows more than once), slow on a server far away
const IDLE_TIME: Duration = Duration::from_secs(30);
// WHY 4: a query that runs and the pages of tables at the same time (a cancel opens a connection of its own)
const MAX_CONNECTIONS: usize = 4;
// The character set number of the bytes (not a text) in the columns of a result
const BINARY_CHARSET: u16 = 63;
// Where the driver finds an SSH tunnel (tunnel.rs listens there)
const TUNNEL_HOST: &str = "127.0.0.1";
// The engines that take a whole transaction back (MyISAM, MEMORY, ARCHIVE, CSV... write each statement at once)
pub(crate) const TRANSACTIONAL_ENGINES: &[&str] =
    &["innodb", "ndbcluster", "ndb", "rocksdb", "tokudb"];
// WHY strict for a Save: a server without a strict mode (sql_mode = '', common on shared hosting) writes 0 for "abc"
// in a number or cuts a long text, with only a warning; the grid must refuse such a value, not change it
const STRICT_SESSION: &str =
    "SET SESSION sql_mode = IF(@@SESSION.sql_mode = '', 'STRICT_ALL_TABLES', \
     CONCAT(@@SESSION.sql_mode, ',STRICT_ALL_TABLES'))";
// WHY for every write of the app: a 0 given to an AUTO_INCREMENT column (a new row, a line of a file, a column that
// becomes AUTO_INCREMENT) would be the next number, another id than the one given; NULL and a column with no value
// still get the next number. A dump of mysqldump sets it too.
const KEEP_ZERO_SESSION: &str =
    "SET SESSION sql_mode = CONCAT(@@SESSION.sql_mode, ',NO_AUTO_VALUE_ON_ZERO')";
// The error of sql_safe_updates: an UPDATE or a DELETE without a key in its WHERE and without a LIMIT
const SAFE_UPDATE_ERROR: u16 = 1175;
// How long a change of the structure waits for a table another session uses, and the error of a wait that ended
const LOCK_WAIT_S: u32 = 5;
const LOCK_WAIT_ERROR: u16 = 1205;
// The error of a KILL whose connection is gone, and its query with it (a closed tab ended it first)
const NO_SUCH_THREAD_ERROR: u16 = 1094;
pub(crate) const LOCKED_TEXT: &str =
    "Another session uses it (a transaction it has not ended): Ozden DB waited 5 s, \
     and nothing is changed. End that transaction, then try again.";
// The waits for a lock by the id of a connection, in one round trip. MySQL 8: the rows of InnoDB and the tables (a metadata
// lock) from performance_schema, as they are now. WHY not the sys schema: its view of the rows joins INNODB_TRX, a copy
// InnoDB makes again only after 100 ms without a read (another close, a tool that watches the server), so a wait that
// began since was not in it. MariaDB and MySQL 5.7 have only information_schema, with that copy. A server that says
// nothing, or a user who may not read them, leaves no order: the queries are cancelled all at once
const MYSQL_LOCK_WAITS_SQL: &str = "SELECT waiting.PROCESSLIST_ID, holding.PROCESSLIST_ID \
     FROM performance_schema.data_lock_waits wait \
     JOIN performance_schema.threads waiting ON waiting.THREAD_ID = wait.REQUESTING_THREAD_ID \
     JOIN performance_schema.threads holding ON holding.THREAD_ID = wait.BLOCKING_THREAD_ID \
     UNION ALL SELECT waiting.PROCESSLIST_ID, holding.PROCESSLIST_ID \
     FROM performance_schema.metadata_locks pending \
     JOIN performance_schema.metadata_locks granted ON granted.OBJECT_TYPE = pending.OBJECT_TYPE \
     AND granted.OBJECT_SCHEMA = pending.OBJECT_SCHEMA AND granted.OBJECT_NAME = pending.OBJECT_NAME \
     AND granted.LOCK_STATUS = 'GRANTED' AND granted.OWNER_THREAD_ID <> pending.OWNER_THREAD_ID \
     JOIN performance_schema.threads waiting ON waiting.THREAD_ID = pending.OWNER_THREAD_ID \
     JOIN performance_schema.threads holding ON holding.THREAD_ID = granted.OWNER_THREAD_ID \
     WHERE pending.LOCK_STATUS = 'PENDING' AND pending.OBJECT_TYPE = 'TABLE'";
const INFORMATION_SCHEMA_LOCK_WAITS_SQL: &str =
    "SELECT waiting.trx_mysql_thread_id, holding.trx_mysql_thread_id \
     FROM information_schema.INNODB_LOCK_WAITS wait \
     JOIN information_schema.INNODB_TRX waiting ON waiting.trx_id = wait.requesting_trx_id \
     JOIN information_schema.INNODB_TRX holding ON holding.trx_id = wait.blocking_trx_id";
// The start of the version of MySQL 5.7, whose lock waits are in information_schema
const MYSQL_5_START: &str = "5.";
// What a KILL of a close says when no connection of the close is open (it opens one of its own then)
const NO_CLOSING_CONNECTION_TEXT: &str = "No connection of the close is open.";

// WHY its own text: the statement that ran when Stop came ended (a SLEEP with no error), the ones after it were not sent
const STOPPED_BEFORE_TEXT: &str = "The query was stopped: the statements after it were not run.";
// WHY our own text: the one of the server tells to change a setting of MySQL Workbench
const EVERY_ROW_TEXT: &str =
    "Error 1175 (HY000): This UPDATE or DELETE has no WHERE on a key column and no LIMIT: \
     it may change every row of its table.";
// A read-only connection: every transaction of its sessions (a statement alone is one too) is refused by the server
// when it writes
const READ_ONLY_SESSION: &str = "SET SESSION TRANSACTION READ ONLY";
const LEFT_OPEN_TEXT: &str = "The run left a transaction open (START TRANSACTION, or autocommit = 0, without \
     COMMIT): Ozden DB took it back, so its changes are not saved. Write COMMIT in the same run to keep them.";

const NUMBER_TYPES: &[&str] = &[
    "tinyint",
    "smallint",
    "mediumint",
    "int",
    "integer",
    "bigint",
    "decimal",
    "numeric",
    "float",
    "double",
    "real",
    "year",
];
/// The texts a list of values has only up to LISTED_BYTES_MAX. WHY: the sort of MySQL has no room for a longer one ("Out
/// of sort memory"), and nobody finds one in a list
const LONG_TEXTS: &[&str] = &["mediumtext", "longtext"];
const LISTED_BYTES_MAX: usize = 65_535;
const DATE_TYPES: &[&str] = &["date", "datetime", "timestamp", "time"];
const BINARY_TYPES: &[&str] = &[
    "binary",
    "varbinary",
    "tinyblob",
    "blob",
    "mediumblob",
    "longblob",
    "bit",
    "geometry",
    "point",
    "linestring",
    "polygon",
    "multipoint",
    "multilinestring",
    "multipolygon",
    "geometrycollection",
    "geomcollection",
];

/// The connections the close of a connection asks on and sends its KILLs on: opened at once, each taken for one statement
/// and given back. WHY shared: a login may take seconds (an SSH tunnel, a slow TLS), and a server near its quota of
/// connections may have room for one more only: the question takes the first one that opens, and no KILL waits for a
/// login of its own
struct Closing {
    free: std::sync::Mutex<Vec<Conn>>,
    /// The logins not ended and the connections taken: while there is one, take() waits for it
    coming: AtomicUsize,
    changed: tokio::sync::Notify,
}

impl Closing {
    fn new(logins: usize) -> Self {
        Self {
            free: std::sync::Mutex::default(),
            coming: AtomicUsize::new(logins),
            changed: tokio::sync::Notify::new(),
        }
    }

    fn free(&self) -> std::sync::MutexGuard<'_, Vec<Conn>> {
        self.free
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// A free connection as soon as there is one (None: none is open, and none will be)
    async fn take(&self) -> Option<Conn> {
        loop {
            let changed = self.changed.notified();
            tokio::pin!(changed);
            // (before the look: a connection given back right after it wakes this take)
            changed.as_mut().enable();
            if let Some(conn) = self.free().pop() {
                self.coming.fetch_add(1, AtomicOrdering::SeqCst);
                return Some(conn);
            }
            if self.coming.load(AtomicOrdering::SeqCst) == 0 {
                return None;
            }
            changed.await;
        }
    }

    /// A login or a taken connection has ended (None: no connection comes of it)
    fn give_back(&self, conn: Option<Conn>) {
        if let Some(conn) = conn {
            self.free().push(conn);
        }
        self.coming.fetch_sub(1, AtomicOrdering::SeqCst);
        self.changed.notify_waiters();
    }

    /// One statement on a free connection
    async fn send(&self, sql: &str) -> mysql_async::Result<()> {
        let Some(mut conn) = self.take().await else {
            return Err(mysql_async::Error::Other(NO_CLOSING_CONNECTION_TEXT.into()));
        };
        let sent = conn.query_drop(sql).await;
        // (a connection that failed is not given out again)
        let is_usable = matches!(&sent, Ok(()) | Err(mysql_async::Error::Server(_)));
        self.give_back(is_usable.then_some(conn));
        sent
    }

    fn take_all(&self) -> Vec<Conn> {
        std::mem::take(&mut *self.free())
    }
}

pub struct MySqlDriver {
    pool: Pool,
    // The options of the pool: a session of an SQL tab opens its own connection with them
    opts: Opts,
    version: String,
    is_read_only: bool,
    // The connection id of the query that runs now in each session ("": a run_query): cancel_query() stops it with
    // KILL QUERY
    running_queries: Running<u32>,
    sessions: QuerySessions,
    doubts: Doubts<Witness>,
    // WHY kept: the connections of the pool reach the server through it while the driver lives
    _tunnel: Option<Tunnel>,
}

impl MySqlDriver {
    pub async fn connect(
        settings: &ConnectionSettings,
        password: Option<String>,
        tunnel: Option<Tunnel>,
    ) -> DbResult<Self> {
        let local_port = tunnel.as_ref().map(Tunnel::local_port);
        let opts = Opts::from(make_options(settings, password, local_port));
        let pool = Pool::new(opts.clone());
        let mut conn = get_conn(&pool).await?;
        let version: Option<String> = conn
            .query_first("SELECT VERSION()")
            .await
            .map_err(describe)?;
        drop(conn);
        Ok(Self {
            pool,
            opts,
            version: version.unwrap_or_default(),
            is_read_only: settings.read_only,
            running_queries: Running::default(),
            sessions: QuerySessions::default(),
            doubts: Doubts::default(),
            _tunnel: tunnel,
        })
    }

    async fn ask_witness(&self, witness: Witness) -> Option<Answer> {
        let mut conn = open_alone(&self.opts).await.ok()?;
        let answer = witness.ask(&mut conn).await;
        let _ = conn.disconnect().await;
        answer
    }

    fn keeper(&self) -> Keeper {
        Keeper::MySql {
            is_mariadb: self.is_mariadb(),
        }
    }

    /// Drops the new database of an import that did not end. The answer: the error, and what became of the database
    // WHY a new connection: the one of the import may be lost
    async fn drop_half(&self, database: &str, error: String) -> String {
        let dropped = match open_alone(&self.opts).await {
            Ok(mut conn) => {
                let dropped = conn
                    .query_drop(format!("DROP DATABASE {}", quote(database)))
                    .await
                    .map_err(describe);
                let _ = conn.disconnect().await;
                dropped
            }
            Err(reason) => Err(reason),
        };
        match dropped {
            Ok(()) if error == STOPPED_TEXT => error,
            Ok(()) => format!("{error}\n\nThe new database {database} was removed again: nothing is imported."),
            Err(reason) => format!(
                "{error}\n\nThe new database {database} has only a part of the file, and it could not be removed \
                 ({reason}). Drop it."
            ),
        }
    }

    /// The database the connection opens with ("": none)
    fn own_database(&self) -> &str {
        self.opts.db_name().unwrap_or_default()
    }

    fn is_mariadb(&self) -> bool {
        self.version.to_lowercase().contains("mariadb")
    }

    /// The names of the columns an index of a change may have (empty: the change makes none). WHY before the connection of
    /// the change is taken: a function that holds one and waits for a second one stands still when the pool has no more
    async fn index_columns(
        &self,
        database: &str,
        table: &str,
        change: &SchemaChange,
    ) -> DbResult<Vec<String>> {
        if !matches!(change, SchemaChange::AddIndex { .. }) {
            return Ok(Vec::new());
        }
        let info = self.table_info(database, table).await?;
        Ok(info.columns.into_iter().map(|column| column.name).collect())
    }

    /// The check of a new type of a column (None: the change gives none that could lose something)
    async fn type_check_for(
        &self,
        database: &str,
        table: &str,
        change: &SchemaChange,
    ) -> DbResult<Option<TypeCheck>> {
        let SchemaChange::ChangeColumn { name, column } = change else {
            return Ok(None);
        };
        let structure = self.table_structure(database, table).await?;
        let Some(old) = structure.columns.into_iter().find(|old| &old.name == name) else {
            return Err(format!("The table has no column \"{name}\"."));
        };
        match old.definition {
            Some(definition) => {
                TypeCheck::of(database, table, &definition, column, self.is_mariadb())
            }
            None => Err(old.locked_reason),
        }
    }

    /// The statements of sql on conn, as run_query and run_in_session run them; an error of the server is in the run
    async fn run_on(
        &self,
        conn: &mut Conn,
        session: &str,
        database: &str,
        sql: &str,
        allow_every_row: bool,
    ) -> QueryRun {
        let mut run = empty_run();
        self.running_queries.start(session, conn.id());
        let prepared = prepare_run(conn, database, allow_every_row, self.is_read_only).await;
        // WHY here: a Stop may have come while the connection was opened
        if let Err(error) = self.running_queries.check(session).and(prepared) {
            self.running_queries.end(session);
            run.error = Some(error);
            return run;
        }
        let started = Instant::now();
        let script = self.run_script(conn, session, sql).await;
        self.running_queries.end(session);
        run.millis = started.elapsed().as_millis() as u64;
        run.warnings = match (&script.error, script.results.last()) {
            (None, Some(last)) if last.warnings > 0 => read_warnings(conn).await,
            _ => Vec::new(),
        };
        run.every_row = script.every_row;
        run.error = script.error;
        run.results = script.results;
        run
    }

    /// Err: the connection is read only, and the statement is not one it runs
    fn check_lock(&self, statement: &str) -> DbResult<()> {
        if !self.is_read_only {
            return Ok(());
        }
        // WHY: the server runs the code in a /*! comment, also after a ";" in it, which this app reads as a comment
        if statement.contains("/*!") || statement.contains("/*M!") {
            return Err(format!(
                "{READ_ONLY_TEXT}: a statement with a /*! comment (code the server runs) is not run."
            ));
        }
        check_statement(&first_word(statement), statement)
    }

    /// Which running query waits for a lock another one holds: (its key, the key of the holder). None are known when the
    /// server does not say it in WAITS_ASK_LIMIT
    async fn lock_waits(
        &self,
        closing: &Closing,
        running: &[(String, u32)],
    ) -> Vec<(String, String)> {
        let keys: HashMap<u64, String> = running
            .iter()
            .map(|(key, id)| (u64::from(*id), key.clone()))
            .collect();
        let sql = match self.is_mariadb() || self.version.starts_with(MYSQL_5_START) {
            true => INFORMATION_SCHEMA_LOCK_WAITS_SQL,
            false => MYSQL_LOCK_WAITS_SQL,
        };
        let Some(mut conn) = closing.take().await else {
            return Vec::new();
        };
        let asked = conn.query::<(Option<u64>, Option<u64>), _>(sql);
        let asked = tokio::time::timeout(WAITS_ASK_LIMIT, asked).await;
        // (an answer cut by the limit leaves the connection in the middle of it: it is not used again)
        let is_usable = matches!(&asked, Ok(Ok(_)) | Ok(Err(mysql_async::Error::Server(_))));
        closing.give_back(is_usable.then_some(conn));
        let Ok(Ok(ids)) = asked else {
            return Vec::new();
        };
        let known = ids
            .into_iter()
            .filter_map(|(waiter, holder)| Some((waiter?, holder?)));
        waits_of(&keys, known)
    }

    /// The cancels of a close of several queries in their order (cancel_all): the logins of their KILLs open at once, the
    /// question who waits for whom takes the first that opens, and the KILLs share them
    async fn cancel_in_order(&self, queries: &[String], running: &[(String, u32)]) {
        let closing = Closing::new(running.len());
        let login = || async { closing.give_back(open_alone(&self.opts).await.ok()) };
        let logins = join_all(running.iter().map(|_| login()));
        let cancels = async {
            let waits = self.lock_waits(&closing, running).await;
            let cancel = |query| self.cancel_on(query, Some(&closing));
            self.running_queries
                .cancel_all(queries, &waits, cancel)
                .await;
        };
        // WHY the logins do not hold the close: one still on its way when the KILLs are done is not needed
        let logging_in = async {
            logins.await;
            std::future::pending::<()>().await
        };
        tokio::select! {
            () = cancels => {}
            () = logging_in => {}
        }
        for conn in closing.take_all() {
            let _ = conn.disconnect().await;
        }
    }

    /// cancel_query(), its KILL sent on a connection of the close when there is one (else on one of its own)
    async fn cancel_on(&self, session: &str, closing: Option<&Closing>) -> DbResult<bool> {
        let connection_id = match self.running_queries.stop(session) {
            None => return Ok(false),
            // (its connection is not open yet: the run sees the mark)
            Some(None) => return Ok(true),
            Some(Some(id)) => id,
        };
        if let Some(closing) = closing {
            let send = |sql: String| async move { closing.send(&sql).await };
            if self.kill_query(session, connection_id, send).await.is_ok() {
                return Ok(true);
            }
            // (no connection of the close could send it: one of its own, as a Stop)
        }
        // WHY a connection outside the pool: pages of tables that are read for long may fill it, and the KILL would wait
        // behind them (the end of the app gives its servers a few seconds)
        let conn = tokio::sync::Mutex::new(open_alone(&self.opts).await?);
        let send = |sql: String| {
            let conn = &conn;
            async move { conn.lock().await.query_drop(sql).await }
        };
        let killed = self.kill_query(session, connection_id, send).await;
        let _ = conn.into_inner().disconnect().await;
        killed.map(|()| true)
    }

    /// KILL QUERY of the query of key, sent again while it runs on (must_cancel_again); send: one statement on a
    /// connection
    async fn kill_query<Sent: Future<Output = mysql_async::Result<()>>>(
        &self,
        key: &str,
        connection_id: u32,
        send: impl Fn(String) -> Sent,
    ) -> DbResult<()> {
        let cancel = format!("KILL QUERY {connection_id}");
        match send(cancel.clone()).await {
            Ok(()) => {}
            // WHY no error: the query is stopped, with its connection
            Err(mysql_async::Error::Server(server)) if server.code == NO_SUCH_THREAD_ERROR => {
                return Ok(())
            }
            Err(error) => return Err(describe(error)),
        }
        let mut sent = 1;
        while self.running_queries.must_cancel_again(key, sent).await {
            // (an error: the connection of the query is gone, and the query with it)
            let _ = send(cancel.clone()).await;
            sent += 1;
        }
        Ok(())
    }

    /// The statements of sql one by one, as the mysql client sends them. WHY not the whole text at once: a Stop
    /// (KILL QUERY) of a SLEEP ends it with no error, and the server would run the statements after it; here the
    /// next one is not sent. DELIMITER is read here too
    async fn run_script(&self, conn: &mut Conn, session: &str, sql: &str) -> ScriptRun {
        let mut script = Script::new(sql);
        // WHY only with a backslash in the text: it is the one letter the mode of the session reads otherwise
        let reads_mode = sql.contains('\\');
        let mut backslashes = !reads_mode || session_reads_backslashes(conn).await;
        let mut ran = 0;
        let mut results = Vec::new();
        loop {
            let statement = match script.next_statement(backslashes) {
                Ok(Some(statement)) => statement,
                Ok(None) => return ScriptRun::of(results, None, false),
                Err(error) => return ScriptRun::of(results, Some(error), false),
            };
            if ran > 0 && self.running_queries.check(session).is_err() {
                return ScriptRun::of(results, Some(STOPPED_BEFORE_TEXT.to_string()), false);
            }
            if let Err(refused) = self.check_lock(statement) {
                return ScriptRun::of(results, Some(refused), false);
            }
            ran += 1;
            let (mut read, error) = read_results(conn, statement).await;
            results.append(&mut read);
            if let Some(error) = error {
                let is_alone = ran == 1 && results.is_empty() && !script.has_more(backslashes);
                return ScriptRun::of_error(results, error, is_alone);
            }
            if reads_mode && statement.to_ascii_lowercase().contains("sql_mode") {
                backslashes = session_reads_backslashes(conn).await;
            }
        }
    }
}

/// What the statements of a run gave: their results, the error that stopped them, the every-row ask
struct ScriptRun {
    results: Vec<QueryResult>,
    error: Option<String>,
    every_row: bool,
}

impl ScriptRun {
    fn of(results: Vec<QueryResult>, error: Option<String>, every_row: bool) -> Self {
        Self {
            results,
            error,
            every_row,
        }
    }

    /// is_alone: the statement that failed is the one statement of the run (only it can be asked about)
    fn of_error(results: Vec<QueryResult>, error: mysql_async::Error, is_alone: bool) -> Self {
        let stopped_at_every_row = matches!(&error, mysql_async::Error::Server(server) if server.code == SAFE_UPDATE_ERROR);
        if stopped_at_every_row && is_alone {
            return Self::of(results, Some(EVERY_ROW_TEXT.to_string()), true);
        }
        if stopped_at_every_row {
            return Self::of(
                results,
                Some(format!("{EVERY_ROW_TEXT}{NOT_ALONE_TEXT}")),
                false,
            );
        }
        Self::of(results, Some(describe(error)), false)
    }
}

/// false: the session has NO_BACKSLASH_ESCAPES (a mode that can not be read keeps the default of the server, true)
async fn session_reads_backslashes(conn: &mut Conn) -> bool {
    read_session_mode(conn)
        .await
        .map_or(true, |mode| reads_backslashes(&mode))
}

fn empty_run() -> QueryRun {
    QueryRun {
        results: Vec::new(),
        error: None,
        millis: 0,
        every_row: false,
        warnings: Vec::new(),
        notice: None,
        answer_lost: false,
        session_note: None,
        in_transaction: false,
    }
}

/// The database of a run, and the safe updates of the server for it
async fn prepare_run(
    conn: &mut Conn,
    database: &str,
    allow_every_row: bool,
    is_read_only: bool,
) -> DbResult<()> {
    // WHY again: make_options sets it on a new connection; a function the run before called may have changed it
    if is_read_only {
        conn.query_drop(READ_ONLY_SESSION).await.map_err(describe)?;
    }
    if !database.is_empty() {
        conn.query_drop(format!("USE {}", quote(database)))
            .await
            .map_err(describe)?;
    }
    // WHY safe updates: a DELETE without its WHERE, or a part of a statement run by mistake, would change a whole
    // table at once; the server knows which statements may do it, and the person is asked first
    let safe_updates = if allow_every_row { 0 } else { 1 };
    conn.query_drop(format!("SET SESSION sql_safe_updates = {safe_updates}"))
        .await
        .map_err(describe)
}

/// tunnel_port: the port of 127.0.0.1 of an SSH tunnel (None: straight to the host and port of the settings)
fn make_options(
    settings: &ConnectionSettings,
    password: Option<String>,
    tunnel_port: Option<u16>,
) -> OptsBuilder {
    let constraints = PoolConstraints::new(0, MAX_CONNECTIONS).unwrap_or_default();
    let (host, port) = match tunnel_port {
        Some(port) => (TUNNEL_HOST.to_string(), port),
        None => (settings.host.clone(), settings.port),
    };
    let mut options = OptsBuilder::default()
        .ip_or_hostname(host)
        .tcp_port(port)
        .user(Some(settings.user.clone()))
        .pass(password)
        // WHY: an UPDATE that writes the value a cell already has still counts its row (save_changes wants 1)
        .client_found_rows(true)
        // WHY: on "localhost" the pool would move to the socket of the server, which may be another server's
        .prefer_socket(false)
        .pool_opts(
            PoolOpts::default()
                .with_constraints(constraints)
                .with_inactive_connection_ttl(IDLE_TIME),
        );
    if !settings.database.is_empty() {
        options = options.db_name(Some(settings.database.clone()));
    }
    if settings.use_tls {
        // WHY the name: through a tunnel the server is reached at 127.0.0.1, but its certificate names its host
        let name = settings.host.clone();
        let tls = match tunnel_port {
            Some(_) => SslOpts::default().with_danger_tls_hostname_override(Some(name)),
            None => SslOpts::default(),
        };
        options = options.ssl_opts(tls);
    }
    if settings.read_only {
        // WHY setup, not init: the pool resets a connection that comes back, and the reset opens its lock
        options = options.setup(vec![READ_ONLY_SESSION]);
    }
    options
}

async fn get_conn(pool: &Pool) -> DbResult<Conn> {
    in_time(pool.get_conn()).await
}

/// The statement of a change, written for the sql_mode of the session that runs it. columns: index_columns()
async fn statement_for(
    conn: &mut Conn,
    database: &str,
    table: &str,
    change: &SchemaChange,
    session_mode: &str,
    columns: &[String],
) -> DbResult<String> {
    crate::uses::check_mysql(conn, database, table, change).await?;
    let context = SchemaContext {
        backslashes: reads_backslashes(session_mode),
        columns,
    };
    statement_of(database, table, change, &context)
}

/// A connection outside the pool
async fn open_alone(opts: &Opts) -> DbResult<Conn> {
    in_time(Conn::new(opts.clone())).await
}

async fn in_time(opened: impl Future<Output = mysql_async::Result<Conn>>) -> DbResult<Conn> {
    match tokio::time::timeout(CONNECT_TIMEOUT, opened).await {
        Ok(result) => result.map_err(describe),
        Err(_) => Err(format!(
            "The server did not answer in {} s.",
            CONNECT_TIMEOUT.as_secs()
        )),
    }
}

/// Runs a change of the structure, with a short wait for the tables it needs
pub(crate) async fn wait_shortly(conn: &mut Conn, sql: &str) -> DbResult<()> {
    limit_wait(conn).await?;
    let done = conn.query_drop(sql).await;
    free_wait(conn).await;
    done.map_err(|error| match is_lock_wait(&error) {
        true => LOCKED_TEXT.to_string(),
        false => describe(error),
    })
}

/// The next statements wait only shortly for a table another session holds (free_wait() after them). WHY: the wait of the
/// server is a year, and while a change waits every reader of the table waits behind it (a transaction left open in an SQL
/// tab is enough)
pub(crate) async fn limit_wait(conn: &mut Conn) -> DbResult<()> {
    conn.query_drop(format!("SET SESSION lock_wait_timeout = {LOCK_WAIT_S}"))
        .await
        .map_err(describe)
}

pub(crate) async fn free_wait(conn: &mut Conn) {
    let _ = conn
        .query_drop("SET SESSION lock_wait_timeout = DEFAULT")
        .await;
}

pub(crate) fn is_lock_wait(error: &mysql_async::Error) -> bool {
    matches!(error, mysql_async::Error::Server(server) if server.code == LOCK_WAIT_ERROR)
}

/// The error of the server as the person reads it: "Error 1054 (42S22): Unknown column ..."
pub(crate) fn describe(error: mysql_async::Error) -> String {
    match error {
        mysql_async::Error::Server(server) => {
            format!(
                "Error {} ({}): {}",
                server.code, server.state, server.message
            )
        }
        other => other.to_string(),
    }
}

/// A name of a database, a table or a column in backticks (a backtick in it is written twice)
pub(crate) fn quote(name: &str) -> String {
    format!("`{}`", name.replace('`', "``"))
}

/// The values of "enum('new','it''s')" as the server writes them in COLUMN_TYPE: ["new", "it's"] (a quote in a
/// value is written twice)
pub(crate) fn enum_values(column_type: &str) -> Vec<String> {
    let Some(start) = column_type.find('(') else {
        return Vec::new();
    };
    let mut values = Vec::new();
    let mut letters = column_type[start + 1..].chars().peekable();
    while let Some(letter) = letters.next() {
        if letter != '\'' {
            continue;
        }
        let mut value = String::new();
        while let Some(inner) = letters.next() {
            if inner != '\'' {
                value.push(inner);
            } else if letters.peek() == Some(&'\'') {
                value.push('\'');
                letters.next();
            } else {
                break;
            }
        }
        values.push(value);
    }
    values
}

fn kind_of_type(data_type: &str) -> &'static str {
    let data_type = data_type.to_lowercase();
    if NUMBER_TYPES.contains(&data_type.as_str()) {
        return "number";
    }
    if DATE_TYPES.contains(&data_type.as_str()) {
        return "date";
    }
    if BINARY_TYPES.contains(&data_type.as_str()) {
        return "binary";
    }
    if data_type == "json" {
        return "json";
    }
    "text"
}

/// The kind of a column of a result (the server gives a type and a character set, not the name of the type)
fn kind_of_column(column: &Column) -> &'static str {
    match column.column_type() {
        ColumnType::MYSQL_TYPE_DECIMAL
        | ColumnType::MYSQL_TYPE_NEWDECIMAL
        | ColumnType::MYSQL_TYPE_TINY
        | ColumnType::MYSQL_TYPE_SHORT
        | ColumnType::MYSQL_TYPE_LONG
        | ColumnType::MYSQL_TYPE_INT24
        | ColumnType::MYSQL_TYPE_LONGLONG
        | ColumnType::MYSQL_TYPE_FLOAT
        | ColumnType::MYSQL_TYPE_DOUBLE
        | ColumnType::MYSQL_TYPE_YEAR => "number",
        ColumnType::MYSQL_TYPE_DATE
        | ColumnType::MYSQL_TYPE_NEWDATE
        | ColumnType::MYSQL_TYPE_DATETIME
        | ColumnType::MYSQL_TYPE_DATETIME2
        | ColumnType::MYSQL_TYPE_TIMESTAMP
        | ColumnType::MYSQL_TYPE_TIMESTAMP2
        | ColumnType::MYSQL_TYPE_TIME
        | ColumnType::MYSQL_TYPE_TIME2 => "date",
        ColumnType::MYSQL_TYPE_JSON => "json",
        ColumnType::MYSQL_TYPE_BIT | ColumnType::MYSQL_TYPE_GEOMETRY => "binary",
        // WHY the character set: a BLOB and a TEXT, a VARBINARY and a VARCHAR have the same type in a result
        _ if column.character_set() == BINARY_CHARSET => "binary",
        _ => "text",
    }
}

fn column_of_result(column: &Column) -> ColumnInfo {
    ColumnInfo {
        name: column.name_str().to_string(),
        kind: kind_of_column(column).to_string(),
        type_name: format!("{:?}", column.column_type())
            .trim_start_matches("MYSQL_TYPE_")
            .to_lowercase(),
        base_type: None,
        is_key: false,
        is_nullable: true,
        default_value: None,
        is_auto: false,
        is_generated: false,
        choices: Vec::new(),
    }
}

fn to_cell(value: Value, is_binary: bool) -> CellValue {
    match value {
        Value::NULL => CellValue::Null,
        Value::Bytes(bytes) if is_binary => binary_cell(&bytes),
        Value::Bytes(bytes) => match String::from_utf8(bytes) {
            Ok(text) => CellValue::Text(text),
            Err(error) => binary_cell(error.as_bytes()),
        },
        // WHY: the text protocol sends only bytes; a number or a date of the binary protocol is written by the library
        other => CellValue::Text(other.as_sql(true).trim_matches('\'').to_string()),
    }
}

fn to_value(text: &Option<String>) -> Value {
    match text {
        None => Value::NULL,
        Some(text) => Value::Bytes(text.clone().into_bytes()),
    }
}

/// Reads the statements of sql one after the other (the text protocol). An error keeps the results before it.
async fn read_results(
    conn: &mut Conn,
    sql: &str,
) -> (Vec<QueryResult>, Option<mysql_async::Error>) {
    if let Some(statement) = prepare_exact(conn, sql).await {
        let read = read_exact_rows(conn, statement.clone()).await;
        forget(conn, statement).await;
        return match read {
            Ok(result) => (vec![result], None),
            Err(error) => (Vec::new(), Some(error)),
        };
    }
    let mut results = Vec::new();
    let mut result = match conn.query_iter(sql).await {
        Ok(result) => result,
        Err(error) => return (results, Some(error)),
    };
    loop {
        let columns = result
            .columns()
            .map(|columns| columns.to_vec())
            .unwrap_or_default();
        let read = if columns.is_empty() {
            let changed = QueryResult {
                has_rows: false,
                columns: Vec::new(),
                rows: Vec::new(),
                row_count: 0,
                affected_rows: result.affected_rows(),
                last_insert_id: result.last_insert_id(),
                warnings: result.warnings(),
            };
            // WHY next(): it moves to the next statement (a statement without rows has no row to read)
            result.next().await.map(|_| changed)
        } else {
            read_rows(&mut result, &columns).await
        };
        match read {
            Ok(one) => results.push(one),
            Err(error) => return (results, Some(error)),
        }
        if result.is_empty() {
            // WHY next() once more: the error of a later statement waits in the result, and is_empty() does not see it
            let error = result.next().await.err();
            return (results, error);
        }
    }
}

/// The warnings of the last statement: "Warning 1265: Data truncated for column 'n' at row 1"
async fn read_warnings(conn: &mut Conn) -> Vec<String> {
    let rows: Vec<(String, u32, String)> = conn.query("SHOW WARNINGS").await.unwrap_or_default();
    rows.into_iter()
        .map(|(level, code, message)| format!("{level} {code}: {message}"))
        .collect()
}

/// A transaction the run left open is taken back here, and said, so a change is never thought saved when it is not
/// (the connection goes back to the pool, which would take it back without a word)
async fn take_back_open_transaction(conn: &mut Conn) -> Option<String> {
    if !read_state(conn).await?.in_transaction {
        return None;
    }
    let _ = conn.query_drop("ROLLBACK").await;
    Some(LEFT_OPEN_TEXT.to_string())
}

/// false: a backslash in a text of a statement is a backslash
fn reads_backslashes(session_mode: &str) -> bool {
    !session_mode.to_uppercase().contains("NO_BACKSLASH_ESCAPES")
}

async fn read_session_mode(conn: &mut Conn) -> DbResult<String> {
    let mode: Option<String> = conn
        .query_first("SELECT @@SESSION.sql_mode")
        .await
        .map_err(describe)?;
    Ok(mode.unwrap_or_default())
}

/// The CHECK of each column of a table that has one, on MariaDB: (the column, its clause). MariaDB names the CHECK of a
/// column after it and keeps a JSON column as a LONGTEXT with CHECK (json_valid(`name`)). MySQL keeps every CHECK on
/// its table (a change of a column does not lose it): nothing is read there.
async fn read_column_checks(
    conn: &mut Conn,
    is_mariadb: bool,
    database: &str,
    table: &str,
) -> DbResult<Vec<(String, String)>> {
    if !is_mariadb {
        return Ok(Vec::new());
    }
    conn.exec(
        "SELECT CONSTRAINT_NAME, CHECK_CLAUSE FROM information_schema.CHECK_CONSTRAINTS \
         WHERE CONSTRAINT_SCHEMA = ? AND TABLE_NAME = ?",
        (database, table),
    )
    .await
    .map_err(describe)
}

/// The indexes of a table, the primary key first
async fn read_indexes(conn: &mut Conn, database: &str, table: &str) -> DbResult<Vec<IndexInfo>> {
    type IndexRow = (String, i64, Option<String>, Option<i64>, String);
    let rows: Vec<IndexRow> = conn
        .exec(
            "SELECT INDEX_NAME, NON_UNIQUE, COLUMN_NAME, SUB_PART, INDEX_TYPE FROM information_schema.STATISTICS \
             WHERE TABLE_SCHEMA = ? AND TABLE_NAME = ? ORDER BY INDEX_NAME <> 'PRIMARY', INDEX_NAME, SEQ_IN_INDEX",
            (database, table),
        )
        .await
        .map_err(describe)?;
    let mut indexes: Vec<IndexInfo> = Vec::new();
    for (name, non_unique, column, sub_part, index_type) in rows {
        let part = match (column, sub_part) {
            (Some(column), Some(length)) => format!("{column}({length})"),
            (Some(column), None) => column,
            (None, _) => "(expression)".to_string(),
        };
        match indexes.last_mut() {
            Some(last) if last.name == name => last.columns.push(part),
            _ => indexes.push(IndexInfo {
                name,
                columns: vec![part],
                is_unique: non_unique == 0,
                index_type,
            }),
        }
    }
    Ok(indexes)
}

/// The rows of a statement with a FLOAT in them (prepare_exact)
async fn read_exact_rows(
    conn: &mut Conn,
    statement: Statement,
) -> Result<QueryResult, mysql_async::Error> {
    let mut result = conn.exec_iter(statement, ()).await?;
    let columns = result
        .columns()
        .map(|columns| columns.to_vec())
        .unwrap_or_default();
    read_rows(&mut result, &columns).await
}

async fn read_rows<P: Protocol>(
    result: &mut mysql_async::QueryResult<'_, '_, P>,
    columns: &[Column],
) -> Result<QueryResult, mysql_async::Error> {
    let is_binary: Vec<bool> = columns
        .iter()
        .map(|column| kind_of_column(column) == "binary")
        .collect();
    let mut rows = Vec::new();
    let mut row_count: u64 = 0;
    while let Some(row) = result.next().await? {
        row_count += 1;
        if rows.len() < QUERY_ROW_LIMIT {
            rows.push(row_to_cells(row, columns, &is_binary));
        }
    }
    Ok(QueryResult {
        has_rows: true,
        columns: columns.iter().map(column_of_result).collect(),
        rows,
        row_count,
        affected_rows: 0,
        last_insert_id: None,
        // WHY after the rows: the warnings come in the packet that ends them
        warnings: result.warnings(),
    })
}

fn row_to_cells(row: mysql_async::Row, columns: &[Column], is_binary: &[bool]) -> Vec<CellValue> {
    row.unwrap()
        .into_iter()
        .zip(columns.iter().zip(is_binary))
        .map(|(value, (column, is_binary))| to_cell(as_sent_text(value, column), *is_binary))
        .collect()
}

/// "SELECT `a`, LEFT(`b`, 16), LENGTH(`b`) FROM `db`.`table` WHERE (...) ORDER BY ... LIMIT ... OFFSET ...": the
/// values of the columns, then the size of each one that is cut (is_cut)
fn make_page_sql(request: &PageRequest, info: &TableInfo, ties: &[String]) -> String {
    let mut terms: Vec<String> = info
        .columns
        .iter()
        .map(|column| match is_cut(column) {
            true => format!("LEFT({}, {PREVIEW_BYTES})", quote(&column.name)),
            false => read_term(column),
        })
        .collect();
    let sizes = info.columns.iter().filter(|column| is_cut(column));
    terms.extend(sizes.map(|column| format!("LENGTH({})", quote(&column.name))));
    let mut sql = select_sql(request, info, &terms, ties);
    let limit = request.limit.clamp(1, PAGE_LIMIT_MAX);
    sql.push_str(&format!(" LIMIT {limit} OFFSET {}", request.offset));
    sql
}

/// The terms that give the rows of a table with no key one order on all its pages (make_order). WHY: the server keeps
/// no order between equal values of the chosen column, so a row came on two pages and another on none. Without a chosen
/// column the rows are read as they are stored, always the same; only a condition on a table with an index may be read
/// by the index for one page and as stored for another
async fn read_ties(
    conn: &mut Conn,
    request: &PageRequest,
    info: &TableInfo,
) -> DbResult<Vec<String>> {
    if !info.key.is_empty() {
        return Ok(Vec::new());
    }
    if !order_column(request, info).is_empty() {
        return Ok(row_terms(info));
    }
    // WHY not a view: an order would take the place of the one the view has
    if info.kind != "table" || request.filter.trim().is_empty() {
        return Ok(Vec::new());
    }
    let index: Option<String> = conn
        .exec_first(
            "SELECT INDEX_NAME FROM information_schema.STATISTICS WHERE TABLE_SCHEMA = ? AND TABLE_NAME = ? LIMIT 1",
            (&info.database, &info.table),
        )
        .await
        .map_err(describe)?;
    Ok(index.map(|_| row_terms(info)).unwrap_or_default())
}

/// Every value of a row in the order: the numbers and the dates, then the other ones as one hash. WHY a hash: the
/// server compares only the first 1024 bytes of a text and takes "a" for "A", and a row of long texts does not fit its
/// sort buffer (Error 1038). Rows equal in every value are the same row for a page
fn row_terms(info: &TableInfo) -> Vec<String> {
    let is_short = |column: &&ColumnInfo| column.kind == "number" || column.kind == "date";
    let (short, long): (Vec<&ColumnInfo>, Vec<&ColumnInfo>) =
        info.columns.iter().partition(is_short);
    let mut terms: Vec<String> = short.iter().map(|column| quote(&column.name)).collect();
    if !long.is_empty() {
        let hashes: Vec<String> = long
            .iter()
            .map(|column| format!("IFNULL(MD5({}), '')", quote(&column.name)))
            .collect();
        terms.push(format!("MD5(CONCAT_WS(',', {}))", hashes.join(", ")));
    }
    terms
}

/// true: a page reads only the first bytes of the column and its size, all that it shows of it
// WHY: a table of files (photos, PDFs) would send every file of the page, hundreds of megabytes
fn is_cut(column: &ColumnInfo) -> bool {
    takes_file(column)
}

/// true: a FLOAT of 4 bytes with no digits of its own (FLOAT(M,D) writes its D digits, a FLOAT(25..53) is a DOUBLE).
/// WHY: the text protocol writes it with 6 digits: 16777217 came as 16777200, 1.2345679 as 1.23457, and the grid, a
/// copy, a Save of the row and an export gave that other number
pub(crate) fn is_short_float(column: &ColumnInfo) -> bool {
    let type_name = column.type_name.to_lowercase();
    type_name == "float" || type_name.starts_with("float ")
}

/// The term of a column in a SELECT that reads its values: a FLOAT as a DOUBLE (every digit; shortest_float writes it)
pub(crate) fn read_term(column: &ColumnInfo) -> String {
    match is_short_float(column) {
        true => format!("({} * 1E0)", quote(&column.name)),
        false => quote(&column.name),
    }
}

/// The term of a column whose values are listed, each once. WHY a day as its text: DISTINCT of MySQL drops 2026-00-00,
/// a day an old table may hold
fn list_term(column: &ColumnInfo) -> String {
    let type_name = column.type_name.to_lowercase();
    let is_day = ["date", "timestamp"]
        .iter()
        .any(|day| type_name.starts_with(day));
    match is_day {
        true => format!("CAST({} AS CHAR)", quote(&column.name)),
        false => read_term(column),
    }
}

/// The condition of the values a list offers: search, and no text over LISTED_BYTES_MAX
fn list_condition(column: &ColumnInfo, search: String) -> String {
    let type_name = column.type_name.to_lowercase();
    if !LONG_TEXTS.iter().any(|long| type_name.starts_with(long)) {
        return search;
    }
    let is_short = format!("LENGTH({}) <= {LISTED_BYTES_MAX}", quote(&column.name));
    match search.is_empty() {
        true => is_short,
        false => format!("{is_short} AND ({search})"),
    }
}

/// "1.2345678806304932" (a FLOAT read as a DOUBLE) as the shortest text of the same FLOAT ("1.2345679"); None for a
/// text that is not a number
pub(crate) fn shortest_float(text: &str) -> Option<String> {
    // WHY as f32: the DOUBLE of a FLOAT is that FLOAT exactly, and the shortest text of an f32 gives it back
    let value = text.trim().parse::<f64>().ok()? as f32;
    value.is_finite().then(|| float_text(value))
}

/// The cell of a value of column read by read_term
fn read_cell(value: Value, column: &ColumnInfo) -> CellValue {
    let cell = to_cell(value, column.kind == "binary");
    if !is_short_float(column) {
        return cell;
    }
    let CellValue::Text(text) = &cell else {
        return cell;
    };
    match shortest_float(text) {
        Some(short) => CellValue::Text(short),
        None => cell,
    }
}

/// The cells of a row of make_page_sql
fn page_cells(row: mysql_async::Row, info: &TableInfo) -> Vec<CellValue> {
    let mut values = row.unwrap();
    let mut sizes = values.split_off(info.columns.len()).into_iter();
    info.columns
        .iter()
        .zip(values)
        .map(|(column, value)| {
            if !is_cut(column) {
                return read_cell(value, column);
            }
            let size = sizes.next().and_then(bytes_of);
            let count = size
                .and_then(|text| String::from_utf8(text).ok())
                .and_then(|text| text.parse().ok());
            cut_cell(bytes_of(value).as_deref(), count)
        })
        .collect()
}

/// The rows of a page and the count of the rows of its condition (not counted again when the page knows it);
/// check_stop before each statement
async fn read_page_rows(
    conn: &mut Conn,
    sql: &str,
    request: &PageRequest,
    info: &TableInfo,
    check_stop: &(dyn Fn() -> DbResult<()> + Sync),
) -> DbResult<(Vec<Vec<CellValue>>, u64)> {
    check_stop()?;
    let found: Vec<mysql_async::Row> = conn.query(sql).await.map_err(describe)?;
    let rows: Vec<Vec<CellValue>> = found.into_iter().map(|row| page_cells(row, info)).collect();
    let limit = request.limit.clamp(1, PAGE_LIMIT_MAX);
    if let Some(total) = known_total(request, rows.len(), limit) {
        return Ok((rows, total));
    }
    check_stop()?;
    let count_sql = format!(
        "SELECT COUNT(*) FROM {}.{}{}",
        quote(&info.database),
        quote(&info.table),
        make_where(&request.filter)
    );
    let counted: Option<u64> = conn.query_first(count_sql).await.map_err(describe)?;
    Ok((rows, counted.unwrap_or(0)))
}

/// "SELECT `a`, `b` FROM `db`.`table` WHERE (...) ORDER BY ...": all the rows of the condition (an export).
/// columns: the ones of info that are read
pub(crate) fn make_select_sql(
    request: &PageRequest,
    info: &TableInfo,
    columns: &[ColumnInfo],
) -> String {
    let terms: Vec<String> = columns.iter().map(read_term).collect();
    select_sql(request, info, &terms, &[])
}

/// The SELECT of terms from the rows of the condition, in the order of the request (ties: read_ties)
fn select_sql(
    request: &PageRequest,
    info: &TableInfo,
    terms: &[String],
    ties: &[String],
) -> String {
    let mut sql = format!(
        "SELECT {} FROM {}.{}{}",
        terms.join(", "),
        quote(&info.database),
        quote(&info.table),
        make_where(&request.filter)
    );
    sql.push_str(&make_order(
        request,
        info,
        |column| quote(&column.name),
        ties,
    ));
    sql
}

/// EXTRA of a generated column: "VIRTUAL GENERATED", "STORED GENERATED" ("DEFAULT_GENERATED" is a default that is an
/// expression)
fn is_generated(extra: &str) -> bool {
    let words = extra.to_uppercase();
    words.contains("VIRTUAL GENERATED") || words.contains("STORED GENERATED")
}

pub(crate) fn quoted_names(columns: &[ColumnInfo]) -> Vec<String> {
    columns.iter().map(|column| quote(&column.name)).collect()
}

/// Writes the rows of a result one by one, as their bytes came (the cells of the page keep only 16 bytes of a binary);
/// floats: the places of the columns read by read_term as a FLOAT ([] for a result of a query)
pub(crate) async fn write_rows<P: Protocol>(
    result: &mut mysql_async::QueryResult<'_, '_, P>,
    writer: &mut ExportWriter<'_>,
    floats: &[bool],
) -> DbResult<()> {
    let columns = result
        .columns()
        .map(|columns| columns.to_vec())
        .unwrap_or_default();
    while let Some(row) = result.next().await.map_err(describe)? {
        let values: Vec<Option<Vec<u8>>> = row
            .unwrap()
            .into_iter()
            .zip(&columns)
            .map(|(value, column)| as_sent_text(value, column))
            .enumerate()
            .map(|(place, value)| match floats.get(place) {
                Some(true) => bytes_of(value).map(float_bytes),
                _ => bytes_of(value),
            })
            .collect();
        let cells: Vec<Option<&[u8]>> = values.iter().map(|value| value.as_deref()).collect();
        check_moments(&cells)?;
        writer.write_row(&cells)?;
    }
    Ok(())
}

/// The bytes of shortest_float, or bytes as they are when they are not a number
fn float_bytes(bytes: Vec<u8>) -> Vec<u8> {
    let short = std::str::from_utf8(&bytes).ok().and_then(shortest_float);
    short.map_or(bytes, String::into_bytes)
}

fn bytes_of(value: Value) -> Option<Vec<u8>> {
    match value {
        Value::NULL => None,
        Value::Bytes(bytes) => Some(bytes),
        // WHY: the text protocol sends only bytes; a number or a date of the binary protocol is written by the library
        other => Some(other.as_sql(true).trim_matches('\'').as_bytes().to_vec()),
    }
}

/// export_query on conn: in a transaction that can not change data
async fn export_read_only(
    conn: &mut Conn,
    database: &str,
    statement: &str,
    format: ExportFormat,
    out: &mut (dyn Write + Send),
) -> DbResult<Exported> {
    if !database.is_empty() {
        conn.query_drop(format!("USE {}", quote(database)))
            .await
            .map_err(describe)?;
    }
    conn.query_drop("START TRANSACTION READ ONLY")
        .await
        .map_err(describe)?;
    let exported = export_result(conn, statement, format, out).await;
    let _ = conn.query_drop("ROLLBACK").await;
    exported
}

/// Exports the rows of the one statement of sql (export_query)
async fn export_result(
    conn: &mut Conn,
    sql: &str,
    format: ExportFormat,
    out: &mut (dyn Write + Send),
) -> DbResult<Exported> {
    // (a CSV keeps the moments as the grid shows them)
    let in_utc = match format {
        ExportFormat::Csv => None,
        _ => query_in_utc(conn, sql).await?,
    };
    let (sql, columns) = match in_utc {
        Some(InUtc { sql, columns }) => (sql, Some(columns)),
        None => (sql.to_string(), None),
    };
    if let Some(statement) = prepare_exact(conn, &sql).await {
        let exported = match conn.exec_iter(statement.clone(), ()).await {
            Ok(mut result) => write_result(&mut result, columns, format, out).await,
            Err(error) => Err(describe(error)),
        };
        forget(conn, statement).await;
        return exported;
    }
    let mut result = conn.query_iter(sql).await.map_err(describe)?;
    write_result(&mut result, columns, format, out).await
}

/// columns: the ones of the query of the person, when another one gives its rows (query_in_utc)
async fn write_result<P: Protocol>(
    result: &mut mysql_async::QueryResult<'_, '_, P>,
    columns: Option<Vec<Column>>,
    format: ExportFormat,
    out: &mut (dyn Write + Send),
) -> DbResult<Exported> {
    let given = result.columns().map(|columns| columns.to_vec());
    if !matches!(format, ExportFormat::Csv) {
        check_no_moment(given.as_deref().unwrap_or_default())?;
    }
    let columns = columns.or(given).unwrap_or_default();
    if columns.is_empty() {
        return Err("The statement gives no rows to export.".to_string());
    }
    let infos: Vec<ColumnInfo> = columns.iter().map(column_of_result).collect();
    let names = SqlNames {
        table: quote(&table_of_result(&columns)),
        columns: quoted_names(&infos),
        source: "a query".to_string(),
        dialect: SqlDialect::MySql,
        overrides_identity: false,
        structure: String::new(),
        after_rows: String::new(),
    };
    let mut writer = ExportWriter::start(out, format, &infos, names)?;
    write_rows(result, &mut writer, &[]).await?;
    writer.finish()
}

/// The table the INSERT statements of a result name: the table of its columns when they all come from one
fn table_of_result(columns: &[Column]) -> String {
    let first = columns[0].org_table_str();
    let is_one_table = columns.iter().all(|column| column.org_table_str() == first);
    if first.is_empty() || !is_one_table {
        return "result".to_string();
    }
    first.to_string()
}

/// The values of a statement, and how Show SQL writes each one (None: as save_literal writes it)
#[derive(Debug, Default)]
struct Marks {
    values: Vec<Value>,
    shown: Vec<Option<String>>,
}

impl Marks {
    fn add(&mut self, value: Value) {
        self.values.push(value);
        self.shown.push(None);
    }

    /// Bytes, shown in hex (save_literal would read them as a text)
    fn add_bytes(&mut self, bytes: &[u8]) {
        self.values.push(Value::Bytes(bytes.to_vec()));
        self.shown
            .push(Some(shown_bytes(bytes, |hex| format!("X'{hex}'"))));
    }

    /// The new value of a cell: the bytes of a file, a text or NULL
    fn add_edit(&mut self, edit: &CellEdit) {
        match &edit.bytes {
            Some(bytes) => self.add_bytes(bytes),
            None => self.add(to_value(&edit.value)),
        }
    }
}

/// The condition that a cell of bytes is still the one the page read: NULL, or the size and the first bytes (all
/// the page has of it). WHY a cast to bytes: the first bytes are compared byte by byte, not as letters.
fn read_bytes_condition(
    column: &ColumnInfo,
    old: &CellEdit,
    marks: &mut Marks,
) -> DbResult<String> {
    let name = quote(&column.name);
    if let Some(start) = &old.bytes_start {
        let first = start.first_bytes()?;
        marks.add(Value::UInt(start.binary));
        marks.add(Value::UInt(first.len() as u64));
        marks.add_bytes(&first);
        return Ok(format!(
            "(LENGTH({name}) = ? AND LEFT({name}, ?) = CAST(? AS BINARY))"
        ));
    }
    if old.value.is_none() {
        return Ok(format!("{name} IS NULL"));
    }
    marks.add(to_value(&old.value));
    Ok(format!("{name} <=> ?"))
}

/// "UPDATE `db`.`table` SET `a` = ?, `b` = ? WHERE `id` = ? LIMIT 1" and its values (the new ones, then the key)
/// true for each column of the key that is a FLOAT. WHY: its text is the shortest one of the FLOAT (0.1), and the server
/// compares it as a DOUBLE, which that FLOAT is not (0.10000000149011612): the row would not be found
fn float_keys(info: &TableInfo) -> impl Iterator<Item = bool> + '_ {
    info.key.iter().map(|name| {
        info.columns
            .iter()
            .any(|column| &column.name == name && is_float_type(&column.type_name))
    })
}

/// "`id` = ?" of each column of the key (its values: key_values)
pub(crate) fn key_conditions(info: &TableInfo) -> Vec<String> {
    info.key
        .iter()
        .zip(float_keys(info))
        .map(|(name, is_float)| match is_float {
            true => format!("({} * 1E0) = ?", quote(name)),
            false => format!("{} = ?", quote(name)),
        })
        .collect()
}

pub(crate) fn key_values(info: &TableInfo, key: &[Option<String>]) -> Vec<Value> {
    key.iter()
        .zip(float_keys(info))
        .map(|(value, is_float)| {
            let exact = value
                .as_deref()
                .filter(|_| is_float)
                .and_then(float_as_double);
            exact.map_or_else(|| to_value(value), |text| Value::Bytes(text.into_bytes()))
        })
        .collect()
}

/// How a cell is compared with the value the page read, so a change of another session is found. None: it can not be
/// compared exactly (the server writes a float rounded, a JSON is compared as JSON, the page has only the first bytes)
fn read_value_condition(
    column: &ColumnInfo,
    old: &CellEdit,
    marks: &mut Marks,
) -> DbResult<String> {
    if column.kind == "binary" {
        return read_bytes_condition(column, old, marks);
    }
    let name = quote(&column.name);
    // WHY as a DOUBLE: the text of a FLOAT is the shortest one of it, and the server compares it as a DOUBLE (float_keys)
    if is_float_type(&column.type_name) {
        let exact = old.value.as_deref().and_then(float_as_double);
        marks.add(to_value(&exact.or_else(|| old.value.clone())));
        return Ok(format!("({name} * 1E0) <=> ?"));
    }
    marks.add(to_value(&old.value));
    // WHY the bytes: in the collation of its column "a" would be taken for "A", and utf8mb4_bin takes "A" for "A "
    // (it fills the shorter text with spaces), a change missed. A JSON as its text: it is equal to no text as a JSON
    if column.kind == "text" || column.kind == "json" {
        return Ok(format!(
            "CAST(CONVERT({name} USING utf8mb4) AS BINARY) <=> CAST(CONVERT(? USING utf8mb4) AS BINARY)"
        ));
    }
    Ok(format!("{name} <=> ?"))
}

/// The conditions that a row still has the values of old (the cells the page read; changed: only these of them), and
/// the names of their columns
fn read_conditions(
    info: &TableInfo,
    old: &[CellEdit],
    changed: Option<&[CellEdit]>,
    marks: &mut Marks,
) -> DbResult<(Vec<String>, Vec<String>)> {
    let mut conditions = Vec::new();
    let mut names = Vec::new();
    for cell in old {
        let is_compared =
            changed.is_none_or(|edits| edits.iter().any(|edit| edit.column == cell.column));
        let column = info
            .columns
            .iter()
            .find(|column| column.name == cell.column);
        let Some(column) = column.filter(|_| is_compared) else {
            continue;
        };
        conditions.push(read_value_condition(column, cell, marks)?);
        names.push(cell.column.clone());
    }
    Ok((conditions, names))
}

/// The UPDATE of a changed row, and the names of the cells it compares with the values the page read
fn make_update(
    info: &TableInfo,
    change: &RowChange,
    keeper: Keeper,
) -> DbResult<(String, Marks, Vec<String>)> {
    if change.key.len() != info.key.len() || change.key.iter().any(Option::is_none) {
        return Err("A changed row has no key: nothing is saved.".to_string());
    }
    if change.values.is_empty() {
        return Err("A changed row has no changed cell: nothing is saved.".to_string());
    }
    for edit in &change.values {
        check_editable(info, edit, keeper)?;
    }
    let set_part: Vec<String> = change
        .values
        .iter()
        .map(|edit| format!("{} = ?", quote(&edit.column)))
        .collect();
    let mut where_part = key_conditions(info);
    let mut marks = Marks::default();
    change.values.iter().for_each(|edit| marks.add_edit(edit));
    key_values(info, &change.key)
        .into_iter()
        .for_each(|key| marks.add(key));
    let (conditions, compared) =
        read_conditions(info, &change.old, Some(&change.values), &mut marks)?;
    where_part.extend(conditions);
    let sql = format!(
        "UPDATE {}.{} SET {} WHERE {} LIMIT 1",
        quote(&info.database),
        quote(&info.table),
        set_part.join(", "),
        where_part.join(" AND ")
    );
    Ok((sql, marks, compared))
}

/// "INSERT INTO `db`.`table` (`a`, `b`) VALUES (?, ?)": the columns the person gave; the others take their defaults
fn make_insert(info: &TableInfo, values: &[CellEdit], keeper: Keeper) -> DbResult<(String, Marks)> {
    for edit in values {
        check_editable(info, edit, keeper)?;
    }
    let names: Vec<String> = values.iter().map(|edit| quote(&edit.column)).collect();
    let marks: Vec<&str> = values.iter().map(|_| "?").collect();
    let sql = format!(
        "INSERT INTO {}.{} ({}) VALUES ({})",
        quote(&info.database),
        quote(&info.table),
        names.join(", "),
        marks.join(", ")
    );
    let mut written = Marks::default();
    values.iter().for_each(|edit| written.add_edit(edit));
    Ok((sql, written))
}

/// true: the new row gives its AUTO_INCREMENT column a 0 (KEEP_ZERO_SESSION)
fn gives_zero_id(info: &TableInfo, values: &[CellEdit]) -> bool {
    let is_auto = |name: &str| {
        info.columns
            .iter()
            .any(|column| column.is_auto && column.name == name)
    };
    let is_zero = |text: &String| text.trim().parse::<f64>() == Ok(0.0);
    values
        .iter()
        .any(|edit| is_auto(&edit.column) && edit.value.as_ref().is_some_and(is_zero))
}

/// "DELETE FROM `db`.`table` WHERE `id` = ? LIMIT 1", the row as the page read it (old: empty, only its key)
fn make_delete(
    info: &TableInfo,
    key: &[Option<String>],
    old: &[CellEdit],
) -> DbResult<(String, Marks)> {
    if key.len() != info.key.len() || key.iter().any(Option::is_none) {
        return Err("A deleted row has no key: nothing is saved.".to_string());
    }
    let mut marks = Marks::default();
    key_values(info, key)
        .into_iter()
        .for_each(|value| marks.add(value));
    let mut where_part = key_conditions(info);
    where_part.extend(read_conditions(info, old, None, &mut marks)?.0);
    let sql = format!(
        "DELETE FROM {}.{} WHERE {} LIMIT 1",
        quote(&info.database),
        quote(&info.table),
        where_part.join(" AND ")
    );
    Ok((sql, marks))
}

/// Runs the statements of a Save in one transaction: all of them, or (an error, a row that is gone) none of them
async fn write_statements(
    conn: &mut Conn,
    info: &TableInfo,
    edits: &TableEdits,
    statements: Vec<SaveStatement>,
) -> Result<(), SaveError<Witness>> {
    let before = BeforeSave::read(conn, info, edits).await;
    let count = statements.len();
    let mut transaction = conn
        .start_transaction(TxOpts::default())
        .await
        .map_err(describe)?;
    let mut ids = Vec::with_capacity(count);
    for (done, statement) in statements.into_iter().enumerate() {
        let written = transaction.exec_drop(statement.sql, statement.values).await;
        let error = match written {
            // WHY: such a table keeps each statement at once, so this one may be written too
            Err(error) if !info.is_transactional && !is_of_server(&error) => {
                return Err(SaveError::Failed(format!(
                    "{SAVE_PART_WRITTEN}{}",
                    describe(error)
                )));
            }
            Err(error) => Some(describe(error)),
            Ok(()) if transaction.affected_rows() != 1 => {
                Some(why_not_written(&mut transaction, statement.gone, statement.changed).await)
            }
            Ok(()) => None,
        };
        if let Some(error) = error {
            let _ = transaction.rollback().await;
            return Err(SaveError::Failed(with_written_part(info, error, done)));
        }
        ids.push(transaction.last_insert_id());
    }
    // (the statements of the new rows are the last ones: make_statements)
    let new_ids = &ids[count - edits.inserts.len()..];
    let witness = before
        .find_witness(&mut transaction, info, edits, new_ids)
        .await
        .map_err(|error| SaveError::Failed(with_written_part(info, describe(error), count)))?;
    match transaction.commit().await {
        Ok(()) => Ok(()),
        Err(error) if is_of_server(&error) => Err(SaveError::Failed(describe(error))),
        Err(_) => Err(SaveError::NoAnswer(witness)),
    }
}

/// true: the server answered with this error; false: no answer came (the connection was lost)
pub(crate) fn is_of_server(error: &mysql_async::Error) -> bool {
    matches!(error, mysql_async::Error::Server(_))
}

/// The error of a statement that changed no row: the row is there (so another session changed a cell of it) or not
async fn why_not_written(
    transaction: &mut mysql_async::Transaction<'_>,
    gone: String,
    changed: Option<(String, Vec<Value>, String)>,
) -> String {
    let Some((find_sql, key, changed_text)) = changed else {
        return gone;
    };
    let found: Option<u8> = transaction.exec_first(find_sql, key).await.unwrap_or(None);
    if found.is_some() {
        changed_text
    } else {
        gone
    }
}

/// The tables that can not take changes back a trigger of table names (Ex: "log_lines (MyISAM)"). WHY: a ROLLBACK of
/// a failed Save or import takes back the rows of an InnoDB table, not what its trigger wrote into a MyISAM one. A
/// table is found by its name in the text of a trigger (a CALL of a procedure that writes one is not seen).
async fn read_kept_by_triggers(
    conn: &mut Conn,
    database: &str,
    table: &str,
) -> DbResult<Vec<String>> {
    let triggers: Vec<String> = conn
        .exec(
            "SELECT LOWER(ACTION_STATEMENT) FROM information_schema.TRIGGERS \
             WHERE EVENT_OBJECT_SCHEMA = ? AND EVENT_OBJECT_TABLE = ?",
            (database, table),
        )
        .await
        .map_err(describe)?;
    if triggers.is_empty() {
        return Ok(Vec::new());
    }
    let tables: Vec<(String, Option<String>)> = conn
        .query(
            "SELECT TABLE_NAME, ENGINE FROM information_schema.TABLES WHERE TABLE_TYPE = 'BASE TABLE' \
             AND TABLE_SCHEMA NOT IN ('mysql', 'information_schema', 'performance_schema', 'sys')",
        )
        .await
        .map_err(describe)?;
    let mut kept = Vec::new();
    for (name, engine) in tables {
        let Some(engine) = engine else {
            continue;
        };
        if TRANSACTIONAL_ENGINES.contains(&engine.to_lowercase().as_str()) {
            continue;
        }
        let lower = name.to_lowercase();
        let entry = format!("{name} ({engine})");
        let is_named = triggers
            .iter()
            .any(|trigger| has_name_word(trigger, &lower));
        if is_named && !kept.contains(&entry) {
            kept.push(entry);
        }
    }
    Ok(kept)
}

/// true: text has name as a word of its own ("log" is not in "catalog" or in "log_lines")
pub(crate) fn has_name_word(text: &str, name: &str) -> bool {
    let is_name_letter = |letter: Option<char>| {
        letter.is_some_and(|letter| letter.is_alphanumeric() || letter == '_' || letter == '$')
    };
    text.match_indices(name).any(|(start, _)| {
        let before = text[..start].chars().next_back();
        let after = text[start + name.len()..].chars().next();
        !is_name_letter(before) && !is_name_letter(after)
    })
}

/// What a failed Save or import of a table leaves in the tables its triggers write into (None: nothing)
pub(crate) fn kept_by_triggers_text(info: &TableInfo) -> Option<String> {
    if info.kept_by_triggers.is_empty() {
        return None;
    }
    Some(format!(
        "What its triggers wrote into {} stays: that table can not take changes back.",
        info.kept_by_triggers.join(", ")
    ))
}

/// The error of a Save, and on a table that can not take changes back, how many of them stay written
fn with_written_part(info: &TableInfo, error: String, done: usize) -> String {
    if info.is_transactional || done == 0 {
        return match kept_by_triggers_text(info) {
            Some(kept) => format!("{error}\n\n{kept}"),
            None => error,
        };
    }
    let what = if done == 1 { "change" } else { "changes" };
    format!(
        "{SAVE_PART_WRITTEN}{error}\n\nThe table is {}: it can not take changes back, so the {done} {what} before this one stay written.",
        info.engine
    )
}

/// The statements of the edits, in the order they run: the changed rows, the deleted ones, the new ones. Each must
/// touch exactly one row; the text is the error when it does not.
/// A statement of a Save, and what its error says when it changes no row
struct SaveStatement {
    sql: String,
    values: Vec<Value>,
    /// How Show SQL writes each value (None: as save_literal writes it)
    shown: Vec<Option<String>>,
    gone: String,
    /// A changed row whose cells were compared: the statement that finds it by its key alone (the error can then say
    /// it is still there) and the error when it is
    changed: Option<(String, Vec<Value>, String)>,
}

fn make_statements(
    info: &TableInfo,
    edits: &TableEdits,
    keeper: Keeper,
) -> DbResult<Vec<SaveStatement>> {
    let mut statements = Vec::new();
    for change in &edits.updates {
        let (sql, marks, compared) = make_update(info, change, keeper)?;
        let row = describe_row(info, &change.key);
        let changed = (!compared.is_empty()).then(|| {
            let text = changed_text(&compared, &row);
            (find_row_sql(info), key_values(info, &change.key), text)
        });
        statements.push(SaveStatement {
            sql,
            values: marks.values,
            shown: marks.shown,
            gone: row_gone_text(&row),
            changed,
        });
    }
    for (place, key) in edits.deletes.iter().enumerate() {
        let old = edits.old_of_deleted(place);
        let (sql, marks) = make_delete(info, key, old)?;
        let row = describe_row(info, key);
        let changed = (!old.is_empty()).then(|| {
            let text = deleted_changed_text(&row);
            (find_row_sql(info), key_values(info, key), text)
        });
        statements.push(SaveStatement {
            sql,
            values: marks.values,
            shown: marks.shown,
            gone: row_gone_text(&row),
            changed,
        });
    }
    for values in &edits.inserts {
        let (sql, marks) = make_insert(info, values, keeper)?;
        statements.push(SaveStatement {
            sql,
            values: marks.values,
            shown: marks.shown,
            gone: NOT_ADDED_TEXT.to_string(),
            changed: None,
        });
    }
    Ok(statements)
}

/// A value of a Save written as MySQL reads it in every sql_mode (save_sql: to be read, not run)
fn save_literal(value: &Value) -> String {
    match value {
        Value::NULL => "NULL".to_string(),
        Value::Bytes(bytes) => {
            let text = String::from_utf8_lossy(bytes).into_owned();
            // WHY its lines as they are: a new line or a tab in quotes is itself in every sql_mode, and a text of
            // many lines stays readable (literal_of writes it in hex for the one line of a condition)
            let is_plain = !text.chars().any(|letter| {
                letter == '\\' || (letter.is_control() && !"\n\r\t".contains(letter))
            });
            if is_plain {
                return format!("'{}'", text.replace('\'', "''"));
            }
            literal_of(&CellValue::Text(text)).unwrap_or_else(|error| error)
        }
        other => other.as_sql(false),
    }
}

fn find_row_sql(info: &TableInfo) -> String {
    let where_part = key_conditions(info);
    format!(
        "SELECT 1 FROM {}.{} WHERE {} LIMIT 1",
        quote(&info.database),
        quote(&info.table),
        where_part.join(" AND ")
    )
}

#[async_trait]
impl Driver for MySqlDriver {
    fn server_version(&self) -> String {
        self.version.clone()
    }

    async fn children(&self, path: &[String]) -> DbResult<Vec<TreeNode>> {
        let mut conn = get_conn(&self.pool).await?;
        match path {
            [] => {
                let names: Vec<String> = conn.query("SHOW DATABASES").await.map_err(describe)?;
                Ok(names
                    .into_iter()
                    .map(|name| TreeNode {
                        name,
                        kind: "database".to_string(),
                        has_children: true,
                    })
                    .collect())
            }
            [database] => {
                let tables: Vec<(String, String)> = conn
                    .exec(
                        "SELECT TABLE_NAME, TABLE_TYPE FROM information_schema.TABLES \
                         WHERE TABLE_SCHEMA = ? ORDER BY TABLE_NAME",
                        (database,),
                    )
                    .await
                    .map_err(describe)?;
                Ok(tables
                    .into_iter()
                    .map(|(name, table_type)| TreeNode {
                        name,
                        kind: if table_type.contains("VIEW") {
                            "view"
                        } else {
                            "table"
                        }
                        .to_string(),
                        has_children: false,
                    })
                    .collect())
            }
            _ => Ok(Vec::new()),
        }
    }

    async fn table_info(&self, database: &str, table: &str) -> DbResult<TableInfo> {
        let mut conn = get_conn(&self.pool).await?;
        let found: Option<(String, Option<String>)> = conn
            .exec_first(
                "SELECT TABLE_TYPE, ENGINE FROM information_schema.TABLES WHERE TABLE_SCHEMA = ? AND TABLE_NAME = ?",
                (database, table),
            )
            .await
            .map_err(describe)?;
        let Some((table_type, engine)) = found else {
            return Err(format!("There is no table \"{table}\" in \"{database}\"."));
        };
        let engine = engine.unwrap_or_default();
        let key: Vec<String> = conn
            .exec(
                "SELECT COLUMN_NAME FROM information_schema.STATISTICS \
                 WHERE TABLE_SCHEMA = ? AND TABLE_NAME = ? AND INDEX_NAME = 'PRIMARY' ORDER BY SEQ_IN_INDEX",
                (database, table),
            )
            .await
            .map_err(describe)?;
        type ColumnRow = (String, String, String, String, Option<String>, String);
        let rows: Vec<ColumnRow> = conn
            .exec(
                "SELECT COLUMN_NAME, COLUMN_TYPE, DATA_TYPE, IS_NULLABLE, COLUMN_DEFAULT, EXTRA FROM information_schema.COLUMNS \
                 WHERE TABLE_SCHEMA = ? AND TABLE_NAME = ? ORDER BY ORDINAL_POSITION",
                (database, table),
            )
            .await
            .map_err(describe)?;
        let checks = read_column_checks(&mut conn, self.is_mariadb(), database, table).await?;
        let is_json = |name: &str| {
            checks
                .iter()
                .any(|(column, clause)| column == name && is_mariadb_json(name, clause))
        };
        let columns: Vec<ColumnInfo> = rows
            .into_iter()
            .map(
                |(name, column_type, data_type, nullable, default_value, extra)| ColumnInfo {
                    is_key: key.contains(&name),
                    kind: if is_json(&name) {
                        "json".to_string()
                    } else {
                        kind_of_type(&data_type).to_string()
                    },
                    choices: if data_type.eq_ignore_ascii_case("enum") {
                        enum_values(&column_type)
                    } else {
                        Vec::new()
                    },
                    name,
                    type_name: column_type,
                    base_type: None,
                    is_nullable: nullable == "YES",
                    default_value,
                    is_auto: extra.to_lowercase().contains("auto_increment"),
                    is_generated: is_generated(&extra),
                },
            )
            .collect();
        let kind = if table_type.contains("VIEW") {
            "view"
        } else {
            "table"
        };
        let reason = read_only_reason(kind, &key, &columns);
        let (foreign_keys, referenced_by) = if kind == "table" {
            read_foreign_keys(&mut conn, database, table).await?
        } else {
            (Vec::new(), Vec::new())
        };
        let kept_by_triggers = if kind == "table" {
            read_kept_by_triggers(&mut conn, database, table).await?
        } else {
            Vec::new()
        };
        Ok(TableInfo {
            database: database.to_string(),
            table: table.to_string(),
            kind: kind.to_string(),
            can_edit: reason.is_empty(),
            read_only_reason: reason,
            is_transactional: TRANSACTIONAL_ENGINES.contains(&engine.to_lowercase().as_str()),
            kept_by_triggers,
            engine,
            columns,
            key,
            foreign_keys,
            referenced_by,
        })
    }

    fn row_filter(&self, columns: &[String], values: &[CellValue]) -> DbResult<String> {
        row_filter(columns, values)
    }

    fn search_filter(&self, columns: &[String], text: &str) -> DbResult<String> {
        let term = |column: &str| format!("CAST({} AS CHAR)", quote(column));
        crate::grid::search_filter(columns, text, term, "LIKE", crate::mysql_links::literal_of)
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
            crate::sql::without_line_comments,
        )
    }

    fn filter_text(&self, columns: &[FilterColumn], rows: &[FilterRow]) -> FilterText {
        write_filter(&MySqlDialect, columns, rows)
    }

    fn filter_rows(&self, columns: &[FilterColumn], filter: &str) -> Vec<FilterRow> {
        read_filter(&MySqlDialect, columns, filter)
    }

    async fn column_values(&self, request: &ValuesRequest) -> DbResult<ColumnValues> {
        let info = self.table_info(&request.database, &request.table).await?;
        let column = listed_column(&info, request)?;
        let search = self.search_filter(std::slice::from_ref(&column.name), &request.search)?;
        let sql = values_sql(
            &list_term(column),
            &format!("{}.{}", quote(&info.database), quote(&info.table)),
            &list_condition(column, search),
            request,
        );
        let mut conn = get_conn(&self.pool).await?;
        let key = &request.cancel_key;
        self.running_queries.start(key, conn.id());
        let found: Result<Vec<mysql_async::Row>, _> = conn.query(sql).await;
        self.running_queries.end(key);
        let values = found
            .map_err(describe)?
            .into_iter()
            .filter_map(|row| row.unwrap().into_iter().next())
            .map(|value| read_cell(value, column))
            .collect();
        Ok(column_values_of(values, request))
    }

    async fn database_foreign_keys(&self, database: &str) -> DbResult<Vec<crate::ForeignKey>> {
        let mut conn = get_conn(&self.pool).await?;
        read_database_foreign_keys(&mut conn, database).await
    }

    async fn page_sql(&self, request: &PageRequest) -> DbResult<String> {
        check_condition(&request.filter)?;
        let info = self.table_info(&request.database, &request.table).await?;
        let target = format!("{}.{}", quote(&info.database), quote(&info.table));
        let mut conn = get_conn(&self.pool).await?;
        let ties = read_ties(&mut conn, request, &info).await?;
        Ok(page_sql_text(
            request,
            &info,
            &target,
            |column| quote(&column.name),
            &ties,
        ))
    }

    async fn database_columns(&self, database: &str) -> DbResult<Vec<TableColumn>> {
        let mut conn = get_conn(&self.pool).await?;
        let rows: Vec<(String, String, String)> = conn
            .exec(
                "SELECT TABLE_NAME, COLUMN_NAME, COLUMN_TYPE FROM information_schema.COLUMNS WHERE TABLE_SCHEMA = ? \
                 ORDER BY TABLE_NAME, ORDINAL_POSITION LIMIT ?",
                (database, COLUMN_NAMES_MAX),
            )
            .await
            .map_err(describe)?;
        Ok(rows
            .into_iter()
            .map(|(table, name, type_name)| TableColumn {
                table,
                name,
                type_name,
            })
            .collect())
    }

    async fn table_structure(&self, database: &str, table: &str) -> DbResult<TableStructure> {
        let info = self.table_info(database, table).await?;
        let mut conn = get_conn(&self.pool).await?;
        let is_mariadb = self.is_mariadb();
        type DetailRow = (
            String,
            String,
            String,
            String,
            Option<String>,
            String,
            String,
            Option<String>,
            Option<String>,
        );
        let rows: Vec<DetailRow> = conn
            .exec(
                "SELECT COLUMN_NAME, COLUMN_TYPE, IS_NULLABLE, COLUMN_KEY, COLUMN_DEFAULT, EXTRA, COLUMN_COMMENT, \
                 CHARACTER_SET_NAME, COLLATION_NAME \
                 FROM information_schema.COLUMNS WHERE TABLE_SCHEMA = ? AND TABLE_NAME = ? ORDER BY ORDINAL_POSITION",
                (database, table),
            )
            .await
            .map_err(describe)?;
        let is_table = info.kind == "table";
        let table_collation: Option<Option<String>> = conn
            .exec_first(
                "SELECT TABLE_COLLATION FROM information_schema.TABLES WHERE TABLE_SCHEMA = ? AND TABLE_NAME = ?",
                (database, table),
            )
            .await
            .map_err(describe)?;
        let table_collation = table_collation.flatten().unwrap_or_default();
        let checks = read_column_checks(&mut conn, is_mariadb, database, table).await?;
        let columns = rows
            .into_iter()
            .map(
                |(
                    name,
                    type_name,
                    nullable,
                    key,
                    default_value,
                    extra,
                    comment,
                    charset,
                    collation,
                )| {
                    let mut row = ColumnRow {
                        name,
                        column_type: type_name,
                        is_nullable: nullable == "YES",
                        default_value,
                        extra,
                        comment,
                        charset,
                        collation,
                    };
                    let check = checks.iter().find(|(column, _)| *column == row.name);
                    let read = match check {
                        Some((_, clause)) => read_mariadb_check(&mut row, clause),
                        None => Ok(()),
                    };
                    let (definition, locked_reason) = match read
                        .and_then(|()| definition_of(&row, is_mariadb, &table_collation))
                    {
                        _ if !is_table => (None, "A view is changed in the SQL tab.".to_string()),
                        Ok(definition) => (Some(definition), String::new()),
                        Err(reason) => (None, reason),
                    };
                    ColumnDetail {
                        name: row.name,
                        type_name: row.column_type,
                        is_nullable: row.is_nullable,
                        is_key: key == "PRI",
                        default_value: row.default_value,
                        extra: row.extra,
                        comment: row.comment,
                        definition,
                        locked_reason,
                    }
                },
            )
            .collect();
        let indexes = read_indexes(&mut conn, database, table).await?;
        // WHY SHOW CREATE TABLE for a view too: it answers with the CREATE VIEW in the same place (the second value)
        let made: Option<mysql_async::Row> = conn
            .query_first(format!(
                "SHOW CREATE TABLE {}.{}",
                quote(database),
                quote(table)
            ))
            .await
            .map_err(describe)?;
        let create_sql = made
            .and_then(|row| row.get_opt::<Vec<u8>, usize>(1))
            .and_then(|bytes| made_text(bytes.ok()?))
            .unwrap_or_default();
        Ok(TableStructure {
            database: info.database,
            table: info.table,
            kind: info.kind,
            columns,
            indexes,
            foreign_keys: info.foreign_keys,
            referenced_by: info.referenced_by,
            create_sql,
            engine: info.engine,
        })
    }

    async fn schema_sql(
        &self,
        database: &str,
        table: &str,
        change: &SchemaChange,
    ) -> DbResult<String> {
        let columns = self.index_columns(database, table, change).await?;
        let mut conn = get_conn(&self.pool).await?;
        let session_mode = read_session_mode(&mut conn).await?;
        statement_for(&mut conn, database, table, change, &session_mode, &columns).await
    }

    async fn change_schema(
        &self,
        database: &str,
        table: &str,
        change: &SchemaChange,
    ) -> DbResult<()> {
        let check = self.type_check_for(database, table, change).await?;
        let columns = self.index_columns(database, table, change).await?;
        let mut conn = get_conn(&self.pool).await?;
        let session_mode = read_session_mode(&mut conn).await?;
        let sql =
            statement_for(&mut conn, database, table, change, &session_mode, &columns).await?;
        // WHY strict: a change of a type copies every value into the new type; out of a strict mode a value that does
        // not fit is cut or turned into 0 with only a warning, and the old value is lost
        conn.query_drop(STRICT_SESSION).await.map_err(describe)?;
        conn.query_drop(KEEP_ZERO_SESSION).await.map_err(describe)?;
        let checked = match &check {
            Some(check) => check.run(&mut conn, reads_backslashes(&session_mode)).await,
            None => Ok(()),
        };
        let changed = match checked {
            Ok(()) => wait_shortly(&mut conn, &sql).await,
            Err(reason) => Err(reason),
        };
        if let Some(check) = &check {
            check.end(&mut conn).await;
        }
        let _ = conn
            .exec_drop("SET SESSION sql_mode = ?", (session_mode,))
            .await;
        changed
    }

    async fn database_content(&self, database: &str) -> DbResult<DatabaseContent> {
        let mut conn = get_conn(&self.pool).await?;
        read_content(&mut conn, database, self.own_database()).await
    }

    fn database_sql(&self, database: &str, change: DatabaseChange) -> DbResult<String> {
        mysql_databases::statement_of(database, change)
    }

    async fn change_database(&self, database: &str, change: DatabaseChange) -> DbResult<()> {
        let mut conn = get_conn(&self.pool).await?;
        mysql_databases::run_change(&mut conn, database, self.own_database(), change).await
    }

    async fn export_database(
        &self,
        request: &DatabaseExport,
        progress: &Progress,
        out: &mut (dyn Write + Send),
    ) -> DbResult<DatabaseExported> {
        // WHY a connection of its own: a Stop leaves rows on their way, and the pool would read them to their end
        let mut conn = open_alone(&self.opts).await?;
        let key = &request.cancel_key;
        self.running_queries.start(key, conn.id());
        let exported =
            mysql_dump::export_database(self, &mut conn, &self.version, request, progress, out)
                .await;
        self.running_queries.end(key);
        let _ = conn.disconnect().await;
        progress.end(exported)
    }

    async fn import_database(
        &self,
        request: &DatabaseImport,
        file: &Path,
        progress: &Progress,
    ) -> DbResult<DatabaseImported> {
        let mut conn = open_alone(&self.opts).await?;
        let opened = progress.end(mysql_restore::open_file(&mut conn, file, progress).await)?;
        let database = &request.database;
        let key = &request.cancel_key;
        self.running_queries.start(key, conn.id());
        let mut is_made = false;
        let imported = if opened.head().content == DumpContent::Rows {
            mysql_restore::fill_tables(self, &mut conn, database, opened).await
        } else {
            match mysql_restore::make_database(&mut conn, database, &opened).await {
                Ok(()) => {
                    is_made = true;
                    mysql_restore::fill_database(&mut conn, database, opened).await
                }
                Err(error) => Err(error),
            }
        };
        self.running_queries.end(key);
        let _ = conn.disconnect().await;
        match progress.end(imported) {
            Err(error) if is_made => Err(self.drop_half(database, error).await),
            imported => imported,
        }
    }

    async fn table_page(&self, request: &PageRequest) -> DbResult<TablePage> {
        check_condition(&request.filter)?;
        let info = self.table_info(&request.database, &request.table).await?;
        let started = Instant::now();
        let mut conn = get_conn(&self.pool).await?;
        let ties = read_ties(&mut conn, request, &info).await?;
        let sql = make_page_sql(request, &info, &ties);
        let key = &request.cancel_key;
        let has_key = !key.is_empty();
        if has_key {
            self.running_queries.start(key, conn.id());
        }
        let check_stop = || match has_key {
            true => self.running_queries.check(key),
            false => Ok(()),
        };
        let read = read_page_rows(&mut conn, &sql, request, &info, &check_stop).await;
        if has_key {
            self.running_queries.end(key);
        }
        let (rows, total) = read?;
        let order_by = order_column(request, &info).to_string();
        Ok(TablePage {
            info,
            rows,
            total,
            offset: request.offset,
            order_by,
            millis: started.elapsed().as_millis() as u64,
            number_texts: Vec::new(),
            unreached: Vec::new(),
        })
    }

    async fn save_changes(&self, database: &str, table: &str, edits: &TableEdits) -> DbResult<u64> {
        let ask = |witness| self.ask_witness(witness);
        let is_written = self
            .doubts
            .is_written_already(database, table, edits, ask)
            .await?;
        if is_written {
            return Ok(edits.count() as u64);
        }
        let info = self.table_info(database, table).await?;
        if !info.can_edit {
            return Err(info.read_only_reason);
        }
        edits.check_key(&info)?;
        let statements = make_statements(&info, edits, self.keeper())?;
        let mut conn = get_conn(&self.pool).await?;
        let session_mode = read_session_mode(&mut conn).await?;
        conn.query_drop(STRICT_SESSION).await.map_err(describe)?;
        conn.query_drop(KEEP_ZERO_SESSION).await.map_err(describe)?;
        let written = write_statements(&mut conn, &info, edits, statements).await;
        // WHY back: the connection goes back to the pool, and the next query runs as the server is set
        let _ = conn
            .exec_drop("SET SESSION sql_mode = ?", (session_mode,))
            .await;
        match written {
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
        let info = self.table_info(database, table).await?;
        let table_name = format!("{}.{}", quote(&info.database), quote(&info.table));
        let sql = cell_sql(&info, cell, &table_name, quote, || {
            key_conditions(&info).join(" AND ")
        })?;
        let values = key_values(&info, &cell.key);
        let mut conn = get_conn(&self.pool).await?;
        let rows: Vec<Option<Vec<u8>>> = conn.exec(sql, values).await.map_err(describe)?;
        checked_cell(&info, cell, rows)
    }

    async fn save_sql(&self, database: &str, table: &str, edits: &TableEdits) -> DbResult<String> {
        let info = self.table_info(database, table).await?;
        if !info.can_edit {
            return Err(info.read_only_reason);
        }
        let texts: Vec<String> = make_statements(&info, edits, self.keeper())?
            .iter()
            .map(|statement| {
                let literals: Vec<String> = statement
                    .values
                    .iter()
                    .zip(&statement.shown)
                    .map(|(value, shown)| shown.clone().unwrap_or_else(|| save_literal(value)))
                    .collect();
                fill_marks(&statement.sql, '`', &literals)
            })
            .collect();
        let note = if info.is_transactional {
            let strict = "In a strict sql_mode: a value its column can not take stops the Save.";
            match kept_by_triggers_text(&info) {
                Some(kept) => format!("{strict} {kept}"),
                None => strict.to_string(),
            }
        } else {
            format!(
                "The table is {}: it can not take changes back, so the statements before a failed one stay written.",
                info.engine
            )
        };
        let mut begin = vec!["START TRANSACTION".to_string()];
        if edits.inserts.iter().any(|row| gives_zero_id(&info, row)) {
            begin.insert(0, KEEP_ZERO_SESSION.to_string());
        }
        Ok(save_sql_text(&begin, &texts, &note))
    }

    async fn run_query(
        &self,
        database: &str,
        sql: &str,
        allow_every_row: bool,
    ) -> DbResult<QueryRun> {
        let mut conn = get_conn(&self.pool).await?;
        let mut run = self
            .run_on(&mut conn, "", database, sql, allow_every_row)
            .await;
        run.notice = take_back_open_transaction(&mut conn).await;
        Ok(run)
    }

    async fn run_in_session(
        &self,
        session: &str,
        database: &str,
        sql: &str,
        allow_every_row: bool,
    ) -> DbResult<QueryRun> {
        let slot = self.sessions.slot(session);
        let mut guard = slot.lock().await;
        let held = &mut *guard;
        self.running_queries.wait(session);
        if let Err(lost) = make_ready(held, &self.opts, CONNECT_TIMEOUT).await {
            self.running_queries.end(session);
            let mut run = empty_run();
            run.error = Some(lost);
            return Ok(run);
        }
        let Some(open) = held.open.as_mut() else {
            return Err("The session of this tab could not be opened.".to_string());
        };
        let mut run = self
            .run_on(&mut open.conn, session, database, sql, allow_every_row)
            .await;
        if held.lost.is_some() && say_new_session(&mut run) {
            held.lost = None;
        }
        // (a statement that gives rows may end with no OK of its own)
        let is_told =
            run.error.is_none() && run.results.last().is_some_and(|result| !result.has_rows);
        let told = is_told.then(|| told_state(&open.conn));
        match read_state(&mut open.conn).await {
            Some(state) => {
                open.state = state;
                run.in_transaction = state.in_transaction;
            }
            // WHY nothing is said of the run: every statement of it was answered, and no transaction was left open (a
            // server may close the session right after a COMMIT: completion_type). The next run says it is a new session
            None if told.is_some_and(|state| !state.in_transaction) => {
                held.open = None;
                held.lost = told;
            }
            None => {
                run.notice = Some(open.state.lost_text(LOST_IN_RUN_TEXT));
                run.answer_lost = true;
                // WHY the session is dropped: the next run opens a new one (the notice has said so)
                held.open = None;
                held.lost = None;
            }
        }
        Ok(run)
    }

    async fn close_session(&self, session: &str) {
        let Some(slot) = self.sessions.take(session) else {
            return;
        };
        // WHY stopped first: its run holds the session until it ends
        let _ = self.cancel_query(session).await;
        end_session(slot).await;
    }

    async fn export_table(
        &self,
        request: &PageRequest,
        format: ExportFormat,
        out: &mut (dyn Write + Send),
    ) -> DbResult<Exported> {
        check_condition(&request.filter)?;
        let info = self.table_info(&request.database, &request.table).await?;
        let columns = export_columns(&info, format);
        let terms: Vec<String> = match format {
            ExportFormat::Csv => columns.iter().map(read_term).collect(),
            _ => columns.iter().map(file_term).collect(),
        };
        let sql = select_sql(request, &info, &terms, &[]);
        let names = SqlNames {
            table: quote(&info.table),
            columns: quoted_names(&columns),
            source: format!("{}.{}", quote(&info.database), quote(&info.table)),
            dialect: SqlDialect::MySql,
            overrides_identity: false,
            structure: self.export_structure(request, format).await?,
            after_rows: String::new(),
        };
        let mut conn = get_conn(&self.pool).await?;
        let mut result = conn.query_iter(sql).await.map_err(describe)?;
        let mut writer = ExportWriter::start(out, format, &columns, names)?;
        let floats: Vec<bool> = columns.iter().map(is_short_float).collect();
        write_rows(&mut result, &mut writer, &floats).await?;
        writer.finish()
    }

    async fn import_csv(
        &self,
        import: &CsvImport,
        input: &mut (dyn BufRead + Send),
    ) -> DbResult<u64> {
        let info = self.table_info(&import.database, &import.table).await?;
        let mut conn = get_conn(&self.pool).await?;
        let session_mode = read_session_mode(&mut conn).await?;
        // WHY strict: out of a strict mode the server writes 0 for "abc" in a number and cuts a long text, with only a
        // warning; an import refuses such a value and writes nothing
        conn.query_drop(STRICT_SESSION).await.map_err(describe)?;
        conn.query_drop(KEEP_ZERO_SESSION).await.map_err(describe)?;
        let imported = import_rows(&mut conn, &info, import, self.keeper(), input).await;
        let _ = conn
            .exec_drop("SET SESSION sql_mode = ?", (session_mode,))
            .await;
        imported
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
        self.check_lock(statement)?;
        if session.is_empty() {
            let mut conn = get_conn(&self.pool).await?;
            return export_read_only(&mut conn, database, statement, format, out).await;
        }
        let slot = self.sessions.slot(session);
        let mut held = slot.lock().await;
        let open = held.open.as_mut().ok_or(EXPORT_LOST_TEXT)?;
        // WHY refused: START TRANSACTION would commit the open one
        if open.state.in_transaction {
            return Err(EXPORT_IN_TRANSACTION_TEXT.to_string());
        }
        if !answers(&mut open.conn).await {
            return Err(EXPORT_LOST_TEXT.to_string());
        }
        let key = export_key(session);
        self.running_queries.start(&key, open.conn.id());
        let exported = export_read_only(&mut open.conn, database, statement, format, out).await;
        self.running_queries.end(&key);
        exported
    }

    async fn cancel_query(&self, session: &str) -> DbResult<bool> {
        self.cancel_on(session, None).await
    }

    async fn close(&self) {
        // WHY all stopped at once: a script must not go on while the cancel of another one is on its way
        let queries = self.running_queries.stop_all();
        let running = self.running_queries.stoppers();
        if running.len() < 2 {
            // (one query waits for no other: its KILL goes as the one of a Stop)
            let cancel = |query| self.cancel_query(query);
            self.running_queries.cancel_all(&queries, &[], cancel).await;
        } else {
            self.cancel_in_order(&queries, &running).await;
        }
        for slot in self.sessions.take_all() {
            end_session(slot).await;
        }
        let _ = self.pool.clone().disconnect().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MYSQL: Keeper = Keeper::MySql { is_mariadb: false };

    #[test]
    fn a_float_is_written_with_the_digits_that_give_it_back() {
        assert_eq!(
            shortest_float("1.2345678806304932").as_deref(),
            Some("1.2345679")
        );
        assert_eq!(shortest_float("16777216").as_deref(), Some("16777216"));
        assert_eq!(
            shortest_float("0.10000000149011612").as_deref(),
            Some("0.1")
        );
        assert_eq!(
            shortest_float("0.00000010000000116860974").as_deref(),
            Some("0.0000001")
        );
        assert_eq!(
            shortest_float("3.3999999521443642e38").as_deref(),
            Some("3.4e38")
        );
        assert_eq!(shortest_float("-2.25").as_deref(), Some("-2.25"));
        assert_eq!(shortest_float("1e-20").as_deref(), Some("1e-20"));
        assert_eq!(shortest_float("0").as_deref(), Some("0"));
        assert_eq!(shortest_float("abc"), None);
    }

    #[test]
    fn enum_values_are_read_with_their_quotes_and_commas() {
        assert_eq!(
            enum_values("enum('new','it''s','a,b','')"),
            vec!["new", "it's", "a,b", ""]
        );
        assert_eq!(enum_values("enum('(x)')"), vec!["(x)"]);
        assert!(enum_values("int").is_empty());
    }

    fn customers() -> TableInfo {
        let column = |name: &str, kind: &str, is_key: bool, is_nullable: bool| ColumnInfo {
            name: name.to_string(),
            kind: kind.to_string(),
            type_name: String::new(),
            base_type: None,
            is_key,
            is_nullable,
            default_value: None,
            is_auto: is_key,
            is_generated: false,
            choices: Vec::new(),
        };
        TableInfo {
            database: "shop".to_string(),
            table: "odd `name".to_string(),
            kind: "table".to_string(),
            columns: vec![
                column("id", "number", true, false),
                column("city", "text", false, false),
                column("email", "text", false, true),
                column("avatar", "binary", false, true),
            ],
            key: vec!["id".to_string()],
            can_edit: true,
            read_only_reason: String::new(),
            engine: "InnoDB".to_string(),
            is_transactional: true,
            kept_by_triggers: Vec::new(),
            foreign_keys: Vec::new(),
            referenced_by: Vec::new(),
        }
    }

    fn request(filter: &str, order_by: &str) -> PageRequest {
        PageRequest {
            database: "shop".to_string(),
            table: "odd `name".to_string(),
            filter: filter.to_string(),
            order_by: order_by.to_string(),
            descending: true,
            offset: 200,
            limit: 5000,
            known_total: None,
            cancel_key: String::new(),
            skip_count: false,
            listed_for: None,
        }
    }

    #[test]
    fn a_page_quotes_the_names_and_limits_the_rows() {
        let sql = make_page_sql(&request("", ""), &customers(), &[]);
        assert_eq!(
            sql,
            "SELECT `id`, `city`, `email`, LEFT(`avatar`, 16), LENGTH(`avatar`) FROM `shop`.`odd ``name` ORDER BY `id` DESC LIMIT 1000 OFFSET 200"
        );
    }

    #[test]
    fn a_page_puts_the_condition_on_its_own_lines() {
        let sql = make_page_sql(
            &request("city = 'Bursa' -- a note", "city"),
            &customers(),
            &[],
        );
        assert!(sql.contains(
            " WHERE (\ncity = 'Bursa' -- a note\n) ORDER BY `city` DESC, `id` DESC LIMIT"
        ));
        let by_key = make_page_sql(&request("", "id"), &customers(), &[]);
        assert!(
            by_key.ends_with(" ORDER BY `id` DESC LIMIT 1000 OFFSET 200"),
            "{by_key}"
        );
        // a column the table has no more (a tab kept its name): the order of the key
        let gone = make_page_sql(&request("", "nothing"), &customers(), &[]);
        assert!(
            gone.ends_with(" ORDER BY `id` ASC LIMIT 1000 OFFSET 200"),
            "ascending, as a new tab: {gone}"
        );
    }

    #[test]
    fn an_update_finds_its_row_by_the_key() {
        let change = RowChange {
            key: vec![Some("7".to_string())],
            values: vec![
                CellEdit {
                    column: "city".to_string(),
                    value: Some("İzmir".to_string()),
                    ..Default::default()
                },
                CellEdit {
                    column: "email".to_string(),
                    value: None,
                    ..Default::default()
                },
            ],
            old: Vec::new(),
        };
        let (sql, marks, compared) = make_update(&customers(), &change, MYSQL).unwrap();
        assert_eq!(
            sql,
            "UPDATE `shop`.`odd ``name` SET `city` = ?, `email` = ? WHERE `id` = ? LIMIT 1"
        );
        assert_eq!(marks.values.len(), 3);
        assert_eq!(marks.values[1], Value::NULL);
        assert!(compared.is_empty());
    }

    #[test]
    fn an_update_compares_the_changed_cells_with_the_values_read() {
        let mut info = customers();
        info.columns[0].type_name = "int".to_string();
        let mut score = info.columns[0].clone();
        score.name = "score".to_string();
        score.type_name = "double unsigned".to_string();
        info.columns.push(score);
        let edit = |column: &str, value: Option<&str>| CellEdit {
            column: column.to_string(),
            value: value.map(str::to_string),
            ..Default::default()
        };
        let change = RowChange {
            key: vec![Some("7".to_string())],
            values: vec![edit("city", Some("Bursa")), edit("score", Some("1.5"))],
            old: vec![
                edit("city", Some("İzmir")),
                edit("score", Some("0.1")),
                edit("email", None),
            ],
        };
        let (sql, marks, compared) = make_update(&info, &change, MYSQL).unwrap();
        assert_eq!(
            sql,
            "UPDATE `shop`.`odd ``name` SET `city` = ?, `score` = ? WHERE `id` = ? AND \
             CAST(CONVERT(`city` USING utf8mb4) AS BINARY) <=> CAST(CONVERT(? USING utf8mb4) AS BINARY) \
             AND `score` <=> ? LIMIT 1",
            "a cell that is not changed is not compared"
        );
        assert_eq!(marks.values.len(), 5);
        assert_eq!(compared, vec!["city", "score"]);
        let edits = TableEdits {
            updates: vec![change],
            inserts: Vec::new(),
            deletes: vec![vec![Some("9".to_string())]],
            ..TableEdits::default()
        };
        let statements = make_statements(&info, &edits, MYSQL).unwrap();
        let (find_sql, _, text) = statements[0].changed.clone().unwrap();
        assert_eq!(
            find_sql,
            "SELECT 1 FROM `shop`.`odd ``name` WHERE `id` = ? LIMIT 1"
        );
        assert!(
            text.starts_with("Another session changed city, score of the row id = 7 "),
            "{text}"
        );
        assert!(statements[1]
            .gone
            .starts_with("The row id = 9 is not in the table"));
    }

    #[test]
    fn an_update_refuses_what_it_can_not_write() {
        let change = |column: &str, value: Option<&str>| RowChange {
            key: vec![Some("7".to_string())],
            values: vec![CellEdit {
                column: column.to_string(),
                value: value.map(str::to_string),
                ..Default::default()
            }],
            old: Vec::new(),
        };
        assert!(make_update(&customers(), &change("avatar", Some("x")), MYSQL).is_err());
        assert!(make_update(&customers(), &change("city", None), MYSQL).is_err());
        assert!(make_update(&customers(), &change("nothing", Some("x")), MYSQL).is_err());
        let no_key = RowChange {
            key: vec![None],
            values: change("city", Some("x")).values,
            old: Vec::new(),
        };
        assert!(make_update(&customers(), &no_key, MYSQL).is_err());
    }

    #[test]
    fn a_new_row_names_only_the_columns_it_was_given() {
        let values = vec![CellEdit {
            column: "city".to_string(),
            value: Some("Bursa".to_string()),
            ..Default::default()
        }];
        let (sql, written) = make_insert(&customers(), &values, MYSQL).unwrap();
        assert_eq!(sql, "INSERT INTO `shop`.`odd ``name` (`city`) VALUES (?)");
        assert_eq!(written.values.len(), 1);
        let (sql, _) = make_insert(&customers(), &[], MYSQL).unwrap();
        assert_eq!(sql, "INSERT INTO `shop`.`odd ``name` () VALUES ()");
        let bytes = vec![CellEdit {
            column: "avatar".to_string(),
            value: Some("x".to_string()),
            ..Default::default()
        }];
        assert!(make_insert(&customers(), &bytes, MYSQL).is_err());
    }

    #[test]
    fn a_deleted_row_is_found_by_its_key_and_the_edits_run_in_order() {
        let (sql, marks) = make_delete(&customers(), &[Some("9".to_string())], &[]).unwrap();
        assert_eq!(
            sql,
            "DELETE FROM `shop`.`odd ``name` WHERE `id` = ? LIMIT 1"
        );
        assert_eq!(marks.values.len(), 1);
        assert!(make_delete(&customers(), &[None], &[]).is_err());
        assert!(make_delete(&customers(), &[], &[]).is_err());
        let edits = TableEdits {
            updates: vec![RowChange {
                key: vec![Some("7".to_string())],
                values: vec![CellEdit {
                    column: "city".to_string(),
                    value: Some("Roma".to_string()),
                    ..Default::default()
                }],
                old: Vec::new(),
            }],
            inserts: vec![Vec::new()],
            deletes: vec![vec![Some("9".to_string())]],
            ..TableEdits::default()
        };
        let order: Vec<String> = make_statements(&customers(), &edits, MYSQL)
            .unwrap()
            .into_iter()
            .map(|statement| {
                statement
                    .sql
                    .split(' ')
                    .next()
                    .unwrap_or_default()
                    .to_string()
            })
            .collect();
        assert_eq!(order, ["UPDATE", "DELETE", "INSERT"]);
        assert_eq!(edits.count(), 3);
    }

    #[test]
    fn a_value_reaches_the_page_as_the_server_wrote_it() {
        let big = Value::Bytes(b"9007199254740993".to_vec());
        assert_eq!(
            to_cell(big, false),
            CellValue::Text("9007199254740993".to_string())
        );
        assert_eq!(to_cell(Value::NULL, false), CellValue::Null);
        let bytes = Value::Bytes(vec![0x89, 0x50, 0xFF]);
        assert_eq!(
            to_cell(bytes, true),
            CellValue::Binary {
                binary: 3,
                hex: "8950FF".to_string()
            }
        );
        let not_text = Value::Bytes(vec![0xFF, 0xFE]);
        assert_eq!(
            to_cell(not_text, false),
            CellValue::Binary {
                binary: 2,
                hex: "FFFE".to_string()
            }
        );
    }

    #[test]
    fn the_kinds_of_the_types() {
        assert_eq!(kind_of_type("BIGINT"), "number");
        assert_eq!(kind_of_type("datetime"), "date");
        assert_eq!(kind_of_type("varbinary"), "binary");
        assert_eq!(kind_of_type("json"), "json");
        assert_eq!(kind_of_type("enum"), "text");
    }
}
