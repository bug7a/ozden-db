// Bismillah
//
// sqlite.rs - Ozden DB v0.4
// THE DRIVER OF SQLITE: a database in one file of this computer, through rusqlite (SQLite is built into the app). A
// connection works on one thread at a time: the tree, the pages and the Saves share one; each run of the SQL tab
// without a session, each export and each import opens its own; each session of an SQL tab keeps its own. SQLite
// blocks while it reads the file, so the work runs on threads of tokio for it (spawn_blocking, block_in_place).
// A value reaches the page as a text: an INTEGER as its digits, a REAL as the shortest text that reads back as the
// same number (so a Save compares it exactly), a BLOB as Binary. A table without a primary key is edited by its rowid
// (as DB Browser for SQLite does): a column "rowid" is shown before its columns.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::databases::{counted, DatabaseChange, DatabaseContent, RowCount};
use crate::dump::{DatabaseExport, DatabaseExported, Progress};
use crate::export::{csv_cell, StoredValue};
use crate::filter::{read_filter, write_filter};
use crate::grid::{
    binary_cell, column_values_of, export_key, known_total, listed_column, make_order, make_where,
    order_column, page_sql_text, read_only_reason, value_filter, values_sql, EXPORT_LOST_TEXT,
    NOT_ALONE_TEXT, STOPPED_TEXT,
};
use crate::name_sql;
use crate::new_file::{check_no_log, create_part_file};
use crate::restore::{DatabaseImport, DatabaseImported};
use crate::sqlite_dump::{self, export_columns_of};
use crate::sqlite_names::QuotedNames;
use crate::sqlite_plan::{may_change_every_row, without_empty};
use crate::sqlite_reach::{find_unreached, OfferedKey};
use crate::sqlite_restore;
use crate::sqlite_save::{
    import_rows, imported_value, make_statements, read_cell, save_sql, write_statements,
};
use crate::sqlite_schema::{
    link_filter, read_database_foreign_keys, read_export_structure, read_foreign_keys,
    read_structure, row_filter, statement_of, try_default, value_condition, SqliteDialect,
};
use crate::tunnel::expand_home;
use crate::uses::{check_sqlite, check_sqlite_names, stopped_writes};
use crate::{
    check_condition, one_statement, CellRequest, CellValue, ColumnInfo, ColumnValues,
    ConnectionSettings, CsvImport, DbResult, Driver, ExportFormat, ExportWriter, Exported,
    FilterColumn, FilterRow, FilterText, ForeignKey, LinkAsk, PageRequest, QueryResult, QueryRun,
    SchemaChange, SqlDialect, SqlNames, TableColumn, TableEdits, TableInfo, TablePage,
    TableStructure, TreeNode, ValuesRequest, COLUMN_NAMES_MAX, PAGE_LIMIT_MAX, QUERY_ROW_LIMIT,
};
use async_trait::async_trait;
use rusqlite::config::DbConfig;
use rusqlite::fallible_iterator::FallibleIterator;
use rusqlite::types::{Value, ValueRef};
use rusqlite::{
    Batch, Connection, ErrorCode, InterruptHandle, OpenFlags, Statement, Transaction,
    TransactionBehavior,
};
use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tokio::runtime::{Handle, RuntimeFlavor};

const FILE_TEXT: &str = "A SQLite database is a file: a new one is made with New file in the dialog of a new connection, \
     and Ozden DB never deletes one.";
/// The database of the file (another one is attached in the SQL tab)
pub(crate) const MAIN: &str = "main";
// WHY 5 s: a Save waits that long for the write of another connection to end (an SQL tab in a transaction, another
// program), then says so
pub(crate) const BUSY_TIMEOUT: Duration = Duration::from_secs(5);
// The names of the rowid: a table may have a column of one of them, then the next one is used
const ROWID_NAMES: &[&str] = &["rowid", "_rowid_", "oid"];
// The type the column of the rowid shows
pub(crate) const ROWID_TYPE: &str = "rowid";
// The words of the types of the numbers (the rules of the affinity of SQLite: "INT", "REAL"...)
const NUMBER_WORDS: &[&str] = &["INT", "REAL", "FLOA", "DOUB", "NUM", "DEC", "BOOL"];
const EVERY_ROW_TEXT: &str =
    "This UPDATE or DELETE finds its rows without an index (no WHERE on a key column): \
     it may change every row of its table.";
const LEFT_OPEN_TEXT: &str =
    "The run left a transaction open (BEGIN without COMMIT): Ozden DB took it back, so \
     its changes are not saved. Write COMMIT in the same run to keep them.";
/// WHY said: SQLite takes back the whole transaction of a write it stops, and the done statements of the run were in it
const TAKEN_BACK_TEXT: &str =
    "SQLite took back the whole transaction with the stopped statement: none of its changes are saved, also the ones of \
     the statements done before it.";
const LOCKED_FILE_TEXT: &str =
    "The database is read only: its connection is (the lock in its settings), or its file can not be written.";
const BUSY_TEXT: &str =
    "The database is locked: another connection is writing to it (an SQL tab with an open \
     transaction, or another program). Try again when it ends.";

type Shared = Arc<Mutex<Connection>>;
/// The connection of a session of an SQL tab (None until its first run)
type Slot = Arc<Mutex<Option<Connection>>>;
/// What stops a run or a page while it runs, by its session or its key ("": a run_query): cancel_query()
struct Watch {
    /// Stops the statement that runs now (None: the connection of a session is being opened, the stop is enough)
    handle: Option<InterruptHandle>,
    /// Stops the statements after it too (the progress handler of the connection and run_statements read it)
    stop: Arc<AtomicBool>,
}
type Running = Arc<Mutex<HashMap<String, Watch>>>;
/// The VM steps between two looks of the progress handler at the stop of a watched run
const STOP_LOOK_STEPS: i32 = 1000;

/// The file of a connection and how it is opened
#[derive(Clone)]
struct Place {
    file: PathBuf,
    is_read_only: bool,
}

impl Place {
    /// Ex: "shop.sqlite"
    fn name(&self) -> String {
        let name = self.file.file_name().unwrap_or_default();
        name.to_string_lossy().into_owned()
    }
}

pub struct SqliteDriver {
    place: Place,
    version: String,
    // The tree, the pages, the Saves and the changes of the structure, one after the other
    main: Shared,
    sessions: Mutex<HashMap<String, Slot>>,
    running: Running,
}

impl SqliteDriver {
    pub async fn connect(settings: &ConnectionSettings) -> DbResult<Self> {
        if settings.ssh.is_some() {
            return Err(
                "A SQLite file is opened on this computer: it has no SSH server.".to_string(),
            );
        }
        let place = Place {
            file: file_of(settings)?,
            is_read_only: settings.read_only,
        };
        let opened = place.clone();
        let conn = blocking(move || open(&opened)).await?;
        Ok(Self {
            place,
            version: rusqlite::version().to_string(),
            main: Arc::new(Mutex::new(conn)),
            sessions: Mutex::default(),
            running: Running::default(),
        })
    }

    /// Runs work with the main connection, on a thread of its own
    async fn with_main<T: Send + 'static>(
        &self,
        work: impl FnOnce(&mut Connection) -> DbResult<T> + Send + 'static,
    ) -> DbResult<T> {
        let main = self.main.clone();
        blocking(move || work(&mut lock(&main))).await
    }

    fn slot(&self, session: &str) -> Slot {
        lock(&self.sessions)
            .entry(session.to_string())
            .or_default()
            .clone()
    }
}

fn file_of(settings: &ConnectionSettings) -> DbResult<PathBuf> {
    let file = settings.file.trim();
    if file.is_empty() {
        return Err("Choose the file of the SQLite database.".to_string());
    }
    Ok(expand_home(file))
}

/// Opens the file of a database. WHY never made: a file that is not there is an error, not a new empty database.
fn open(place: &Place) -> DbResult<Connection> {
    let file = &place.file;
    if !file.is_file() {
        return Err(format!("There is no file {}.", file.display()));
    }
    let access = if place.is_read_only {
        OpenFlags::SQLITE_OPEN_READ_ONLY
    } else {
        OpenFlags::SQLITE_OPEN_READ_WRITE
    };
    let flags = access | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let conn = Connection::open_with_flags(file, flags).map_err(describe)?;
    conn.busy_timeout(BUSY_TIMEOUT).map_err(describe)?;
    guard(&conn)?;
    // WHY on: SQLite checks the foreign keys only on a connection that asks, so the links a table shows (CASCADE,
    // RESTRICT...) do what they say
    conn.execute_batch("PRAGMA foreign_keys = ON")
        .map_err(describe)?;
    // WHY a read: a file that is not a database opens without an error; its first read says so
    conn.query_row("SELECT count(*) FROM sqlite_master", [], |_| Ok(()))
        .map_err(|error| format!("{}: {}", file.display(), describe(error)))?;
    Ok(conn)
}

/// The guards of a file that may come from anybody (a double-click on a file from a mail): its schema (a view, a
/// trigger, a default) may use only the functions that change nothing (trusted_schema off), and no statement can
/// write the file into a broken one (defensive: no writable_schema, no journal_mode=OFF...)
pub(crate) fn guard(conn: &Connection) -> DbResult<()> {
    conn.set_db_config(DbConfig::SQLITE_DBCONFIG_TRUSTED_SCHEMA, false)
        .map_err(describe)?;
    conn.set_db_config(DbConfig::SQLITE_DBCONFIG_DEFENSIVE, true)
        .map_err(describe)?;
    Ok(())
}

/// Makes a new empty database file (a file that is there already is never written over)
pub fn create_file(path: &str) -> DbResult<()> {
    let file = expand_home(path.trim());
    if path.trim().is_empty() {
        return Err("Choose where the new file goes.".to_string());
    }
    if file.exists() {
        return Err(format!("There is a file {} already.", file.display()));
    }
    check_no_log(&file)?;
    let flags = OpenFlags::SQLITE_OPEN_READ_WRITE
        | OpenFlags::SQLITE_OPEN_CREATE
        | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let conn = Connection::open_with_flags(&file, flags).map_err(describe)?;
    // WHY a write: an empty file is a database to SQLite, but the other programs know a database by its first page
    conn.execute_batch("PRAGMA user_version = 1; PRAGMA user_version = 0; VACUUM")
        .map_err(describe)
}

/// The sample database of the app: a small shop (customers, products, orders), as a SQLite file
const SAMPLE_SQL: &str = include_str!("../../tools/sample-database.sql");

/// The sample database in a new file (the sample of the app, and of a release); a file that is there is never written
/// over
pub fn create_sample_file(file: &Path) -> DbResult<()> {
    if file.exists() {
        return Err(format!("There is a file {} already.", file.display()));
    }
    check_no_log(file)?;
    // WHY a part file: a sample stopped halfway is never left under the name of the sample
    let (part, _) = create_part_file(file)
        .map_err(|error| format!("The sample database is not written: {error}"))?;
    if let Err(error) = write_sample(&part) {
        let _ = fs::remove_file(&part);
        return Err(error);
    }
    fs::rename(&part, file).map_err(|error| format!("The sample database is not written: {error}"))
}

// WHY a function of its own: the connection is closed when it ends, before the file gets its name (Windows does not
// rename a file that is open)
fn write_sample(file: &Path) -> DbResult<()> {
    let conn = Connection::open(file).map_err(describe)?;
    conn.execute_batch(SAMPLE_SQL).map_err(describe)
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> DbResult<T> + Send + 'static,
) -> DbResult<T> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|error| format!("The work of SQLite stopped: {error}"))?
}

// (an import of a whole database reads its file in place too, on every kind)
// WHY in place: an export writes into out and an import reads from input, which a thread of its own can not take;
// tokio moves the other work of this thread away while SQLite reads the file
pub(crate) fn in_place<T>(work: impl FnOnce() -> T) -> T {
    let is_multi_thread = Handle::try_current()
        .is_ok_and(|handle| handle.runtime_flavor() == RuntimeFlavor::MultiThread);
    if is_multi_thread {
        tokio::task::block_in_place(work)
    } else {
        work()
    }
}

// WHY into_inner: a panic in an earlier work does not break the connection, it only marks its lock
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The error of SQLite as the person reads it (Ex: "no such column: nmae")
pub(crate) fn describe(error: rusqlite::Error) -> String {
    match error.sqlite_error_code() {
        Some(ErrorCode::DatabaseBusy) | Some(ErrorCode::DatabaseLocked) => {
            return BUSY_TEXT.to_string()
        }
        Some(ErrorCode::OperationInterrupted) => return STOPPED_TEXT.to_string(),
        Some(ErrorCode::ReadOnly) => return LOCKED_FILE_TEXT.to_string(),
        _ => {}
    }
    // WHY only the message of a syntax error: rusqlite adds the statement and an offset, and the tab shows the statement
    match error {
        rusqlite::Error::SqlInputError { msg, .. } => msg,
        other => other.to_string(),
    }
}

/// A name in double quotes (a double quote in it is written twice)
pub(crate) fn quote(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

/// "main"."customers"
pub(crate) fn table_name(info: &TableInfo) -> String {
    format!("{}.{}", quote(&info.database), quote(&info.table))
}

/// The database of a request ("": the one of the file)
pub(crate) fn schema_of(database: &str) -> &str {
    if database.is_empty() {
        MAIN
    } else {
        database
    }
}

/// The kind of a column from its declared type, by the rules of the affinity of SQLite (and the words of a date)
pub(crate) fn kind_of_type(declared: &str) -> &'static str {
    let upper = declared.to_uppercase();
    if upper.contains("BLOB") {
        return "binary";
    }
    if upper.contains("JSON") {
        return "json";
    }
    if upper.contains("DATE") || upper.contains("TIME") {
        return "date";
    }
    if NUMBER_WORDS.iter().any(|word| upper.contains(word)) {
        return "number";
    }
    "text"
}

/// The kind and the type of a value (a column of a result without a declared type takes the ones of its first value)
fn kind_of_value(value: ValueRef) -> Option<(&'static str, &'static str)> {
    match value {
        ValueRef::Null => None,
        ValueRef::Integer(_) => Some(("number", "integer")),
        ValueRef::Real(_) => Some(("number", "real")),
        ValueRef::Text(_) => Some(("text", "text")),
        ValueRef::Blob(_) => Some(("binary", "blob")),
    }
}

/// The two numbers without an end, as SQLite reads them back (it has no word for them: inf is a text)
pub(crate) const ENDLESS: &str = "1e999";
pub(crate) const MINUS_ENDLESS: &str = "-1e999";

// WHY {:?}: the shortest text that reads back as the same number, and a REAL keeps its point ("3.0", "1e20")
pub(crate) fn real_text(number: f64) -> String {
    if number.is_infinite() {
        let text = if number > 0.0 { ENDLESS } else { MINUS_ENDLESS };
        return text.to_string();
    }
    format!("{number:?}")
}

fn to_cell(value: ValueRef) -> CellValue {
    match value {
        ValueRef::Null => CellValue::Null,
        ValueRef::Integer(number) => CellValue::Text(number.to_string()),
        ValueRef::Real(number) => CellValue::Text(real_text(number)),
        ValueRef::Text(bytes) => match std::str::from_utf8(bytes) {
            Ok(text) => CellValue::Text(text.to_string()),
            Err(_) => binary_cell(bytes),
        },
        ValueRef::Blob(bytes) => binary_cell(bytes),
    }
}

/// A value as an export writes it
pub(crate) fn stored_value(value: ValueRef<'_>) -> StoredValue<'_> {
    match value {
        ValueRef::Null => StoredValue::Null,
        ValueRef::Integer(number) => StoredValue::Number(number.to_string()),
        ValueRef::Real(number) => StoredValue::Number(real_text(number)),
        ValueRef::Text(bytes) => StoredValue::Text(bytes),
        ValueRef::Blob(bytes) => StoredValue::Blob(bytes),
    }
}

/// A text of the page as SQLite keeps it: a whole number as an INTEGER and a number with a point as a REAL when it
/// reads back as the same text, any other text as a TEXT. WHY: the page has only texts, and a column without a type
/// keeps what it is given (a column with a type turns it into its own kind anyway).
pub(crate) fn value_of(text: &Option<String>) -> Value {
    let Some(text) = text else {
        return Value::Null;
    };
    if let Ok(number) = text.parse::<i64>() {
        if number.to_string() == *text {
            return Value::Integer(number);
        }
    }
    if let Ok(number) = text.parse::<f64>() {
        if !number.is_nan() && real_text(number) == *text {
            return Value::Real(number);
        }
    }
    Value::Text(text.clone())
}

pub(crate) fn text_value(text: &Option<String>) -> Value {
    match text {
        None => Value::Null,
        Some(text) => Value::Text(text.clone()),
    }
}

/// What a column makes of the values it is given, by its declared type (the affinity of SQLite)
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Affinity {
    /// A number becomes a text
    Text,
    /// A text that is a number becomes the number
    Number,
    /// Every value stays as it is given: 5 and '5' are two values
    Unchanged,
}

// WHY in this order: the rules of SQLite look for "INT" first ("CHARINT" holds numbers)
pub(crate) fn affinity_of(declared: &str) -> Affinity {
    let upper = declared.trim().to_uppercase();
    let has = |words: &[&str]| words.iter().any(|word| upper.contains(word));
    if has(&["INT"]) {
        return Affinity::Number;
    }
    if has(&["CHAR", "CLOB", "TEXT"]) {
        return Affinity::Text;
    }
    // WHY ANY: the type of a STRICT table that keeps every value as it is given
    if upper.is_empty() || upper == "ANY" || has(&["BLOB"]) {
        return Affinity::Unchanged;
    }
    Affinity::Number
}

/// A text of the page as the value a column of a type is given
// WHY by the type: SQLite writes the number 1e20 into a column of texts as '1.0e+20', not as the letters the page has
pub(crate) fn column_value(type_name: &str, text: &Option<String>) -> Value {
    match affinity_of(type_name) {
        Affinity::Text => text_value(text),
        Affinity::Number | Affinity::Unchanged => value_of(text),
    }
}

/// A text of the page as a Save gives it to a column of a type. is_text: it stays a text though it reads as a number
pub(crate) fn saved_value(type_name: &str, text: &str, is_text: bool) -> Value {
    let text = Some(text.to_string());
    match is_text {
        true => text_value(&text),
        false => column_value(type_name, &text),
    }
}

/// The values a column of a type may hold where the page shows text: the page has only "5" for 5 and for '5'
pub(crate) fn held_values(type_name: &str, text: &Option<String>) -> Vec<Value> {
    let value = column_value(type_name, text);
    let is_number = matches!(value, Value::Integer(_) | Value::Real(_));
    if is_number && affinity_of(type_name) == Affinity::Unchanged {
        return vec![value, text_value(text)];
    }
    vec![value]
}

pub(crate) fn is_any(type_name: &str) -> bool {
    type_name.trim().eq_ignore_ascii_case("ANY")
}

/// true: a text that is a number becomes the number in the column
pub(crate) fn is_number_column(type_name: &str) -> bool {
    affinity_of(type_name) == Affinity::Number
}

/// true: the column keeps every value as it is given
pub(crate) fn is_unchanged_column(type_name: &str) -> bool {
    affinity_of(type_name) == Affinity::Unchanged
}

pub(crate) fn is_text_column(type_name: &str) -> bool {
    affinity_of(type_name) == Affinity::Text
}

/// A column as PRAGMA table_xinfo gives it
pub(crate) struct ColumnRow {
    pub name: String,
    pub type_name: String,
    pub is_nullable: bool,
    /// The SQL of its default (Ex: "'new'", "0", "CURRENT_TIMESTAMP"); None: no default
    pub default_value: Option<String>,
    /// Its place in the primary key, from 1 (0: not in it)
    pub key_place: i64,
    /// 2, 3: a generated column (virtual, stored)
    pub hidden: i64,
}

/// The columns of a table or a view (a hidden column of a virtual table is left out)
pub(crate) fn read_columns(
    conn: &Connection,
    database: &str,
    table: &str,
) -> DbResult<Vec<ColumnRow>> {
    let mut statement = conn
        .prepare(
            "SELECT name, type, \"notnull\", dflt_value, pk, hidden FROM pragma_table_xinfo(?1, ?2) \
             WHERE hidden <> 1 ORDER BY cid",
        )
        .map_err(describe)?;
    let rows = statement
        .query_map((table, database), |row| {
            Ok(ColumnRow {
                name: row.get(0)?,
                type_name: row.get::<_, Option<String>>(1)?.unwrap_or_default(),
                is_nullable: row.get::<_, i64>(2)? == 0,
                default_value: row.get(3)?,
                key_place: row.get(4)?,
                hidden: row.get(5)?,
            })
        })
        .map_err(describe)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(describe)
}

/// The tables and the views of a database, without the tables of SQLite itself (sqlite_sequence, sqlite_stat1...)
pub(crate) fn read_table_names(
    conn: &Connection,
    database: &str,
) -> DbResult<Vec<(String, String)>> {
    let sql = format!(
        "SELECT name, type FROM {}.sqlite_master WHERE type IN ('table', 'view') \
         AND substr(name, 1, 7) <> 'sqlite_' ORDER BY name COLLATE NOCASE",
        quote(database)
    );
    let mut statement = conn.prepare(&sql).map_err(describe)?;
    let rows = statement
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .map_err(describe)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(describe)
}

/// Makes the connection see the tables as they are now. WHY: SQLite checks a new column against the tables it has in
/// memory, so one another session dropped (the SQL tab) is still a "duplicate column name"; a statement that reads
/// finds the change first
fn read_schema_again(conn: &Connection, database: &str) -> DbResult<()> {
    let sql = format!("SELECT count(*) FROM {}.sqlite_master", quote(database));
    conn.query_row(&sql, [], |_| Ok(())).map_err(describe)
}

/// What PRAGMA table_list says of a table
struct TableKind {
    /// "table" or "view"
    name: &'static str,
    has_rowid: bool,
    /// Its columns take only the values of their types (STRICT)
    is_strict: bool,
}

pub(crate) fn is_strict_table(conn: &Connection, database: &str, table: &str) -> DbResult<bool> {
    Ok(read_table_kind(conn, database, table)?.is_some_and(|kind| kind.is_strict))
}

/// None: there is no such table
fn read_table_kind(conn: &Connection, database: &str, table: &str) -> DbResult<Option<TableKind>> {
    let found = conn.query_row(
        "SELECT type, wr, strict FROM pragma_table_list(?1) WHERE schema = ?2",
        (table, database),
        |row| {
            let is_view = row.get::<_, String>(0)? == "view";
            Ok(TableKind {
                name: if is_view { "view" } else { "table" },
                has_rowid: !is_view && row.get::<_, i64>(1)? == 0,
                is_strict: row.get::<_, i64>(2)? != 0,
            })
        },
    );
    match found {
        Ok(kind) => Ok(Some(kind)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(error) => Err(describe(error)),
    }
}

/// The name the rowid is reached by: the first one no column of the table has
fn rowid_name(rows: &[ColumnRow]) -> Option<&'static str> {
    ROWID_NAMES
        .iter()
        .copied()
        .find(|name| !rows.iter().any(|row| row.name.eq_ignore_ascii_case(name)))
}

/// A default as the page shows it: a text without its quotes (Ex: "'new'" → "new")
pub(crate) fn default_text(sql: &str) -> String {
    let inner = sql
        .strip_prefix('\'')
        .and_then(|rest| rest.strip_suffix('\''));
    match inner {
        Some(inner) if !inner.replace("''", "").contains('\'') => inner.replace("''", "'"),
        _ => sql.to_string(),
    }
}

pub(crate) fn read_table_info(
    conn: &Connection,
    database: &str,
    table: &str,
) -> DbResult<TableInfo> {
    let Some(TableKind {
        name: kind,
        has_rowid,
        is_strict,
    }) = read_table_kind(conn, database, table)?
    else {
        return Err(format!("There is no table \"{table}\" in \"{database}\"."));
    };
    // WHY: ANY keeps a value as it is only in a STRICT table; in another one a text that is a number becomes it
    let base_of_any = if is_strict { "BLOB" } else { "NUMERIC" };
    let rows = read_columns(conn, database, table)?;
    let mut places: Vec<(i64, String)> = rows
        .iter()
        .filter(|row| row.key_place > 0)
        .map(|row| (row.key_place, row.name.clone()))
        .collect();
    places.sort();
    let mut key: Vec<String> = places.into_iter().map(|(_, name)| name).collect();
    // WHY: one INTEGER PRIMARY KEY is the rowid itself, and a new row gets the next number
    let is_rowid_key = has_rowid
        && key.len() == 1
        && rows
            .iter()
            .any(|row| row.key_place > 0 && row.type_name.eq_ignore_ascii_case("INTEGER"));
    // WHY the rowid for a key that keeps every value as it is given: the page has only "5" for 5 and for '5', and only
    // the first bytes of a BLOB, so such a key could find another row
    let is_loose_key = rows
        .iter()
        .any(|row| row.key_place > 0 && affinity_of(&row.type_name) == Affinity::Unchanged);
    let rowid = if has_rowid && (key.is_empty() || is_loose_key) {
        rowid_name(&rows)
    } else {
        None
    };
    let mut columns: Vec<ColumnInfo> = rows
        .into_iter()
        .map(|row| ColumnInfo {
            is_key: row.key_place > 0,
            kind: kind_of_type(&row.type_name).to_string(),
            is_auto: (row.key_place > 0 && is_rowid_key) || row.hidden >= 2,
            is_generated: row.hidden >= 2,
            choices: Vec::new(),
            default_value: row.default_value.as_deref().map(default_text),
            name: row.name,
            base_type: is_any(&row.type_name).then(|| base_of_any.to_string()),
            type_name: row.type_name,
            is_nullable: row.is_nullable,
        })
        .collect();
    if let Some(name) = rowid {
        columns.insert(0, rowid_column(name));
        key = vec![name.to_string()];
    }
    let reason = read_only_reason(kind, &key, &columns);
    let (foreign_keys, referenced_by) = if kind == "table" {
        read_foreign_keys(conn, database, table)?
    } else {
        (Vec::new(), Vec::new())
    };
    Ok(TableInfo {
        database: database.to_string(),
        table: table.to_string(),
        kind: kind.to_string(),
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

fn rowid_column(name: &str) -> ColumnInfo {
    ColumnInfo {
        name: name.to_string(),
        kind: "number".to_string(),
        type_name: ROWID_TYPE.to_string(),
        base_type: None,
        is_key: true,
        is_nullable: false,
        default_value: None,
        is_auto: true,
        is_generated: false,
        choices: Vec::new(),
    }
}

pub(crate) fn quoted_names(columns: &[ColumnInfo]) -> Vec<String> {
    columns.iter().map(|column| quote(&column.name)).collect()
}

/// "SELECT "a", "b" FROM "main"."table" WHERE (...) ORDER BY ...": all the rows of the condition (an export).
/// columns: the ones of info that are read
pub(crate) fn make_select_sql(
    request: &PageRequest,
    info: &TableInfo,
    columns: &[ColumnInfo],
) -> DbResult<String> {
    let mut sql = format!(
        "SELECT {} FROM {}{}",
        quoted_names(columns).join(", "),
        table_name(info),
        make_where(&request.filter)
    );
    // WHY no ties: a table without a key has its rowid, and SQLite reads a view in the same order each time
    sql.push_str(&make_order(
        request,
        info,
        |column| quote(&column.name),
        &[],
    ));
    Ok(sql)
}

fn read_cells(row: &rusqlite::Row, count: usize) -> rusqlite::Result<Vec<CellValue>> {
    (0..count)
        .map(|place| row.get_ref(place).map(to_cell))
        .collect()
}

fn read_page(conn: &Connection, request: &PageRequest) -> DbResult<TablePage> {
    let info = read_table_info(conn, schema_of(&request.database), &request.table)?;
    let started = Instant::now();
    let limit = request.limit.clamp(1, PAGE_LIMIT_MAX);
    let mut sql = make_select_sql(request, &info, &info.columns)?;
    sql.push_str(&format!(" LIMIT {limit} OFFSET {}", request.offset));
    let names = QuotedNames::of(conn);
    let mut statement = names.prepare(&sql).map_err(describe)?;
    let count = statement.column_count();
    let mut found = statement.raw_query();
    let mut rows = Vec::new();
    let mut number_texts = Vec::new();
    let key_place = listed_key_place(request, &info);
    let mut offered = Vec::new();
    while let Some(row) = found.next().map_err(describe)? {
        for (place, column) in info.columns.iter().enumerate() {
            if is_number_text(column, row.get_ref(place).map_err(describe)?) {
                number_texts.push((rows.len(), place));
            }
        }
        let cells = read_cells(row, count).map_err(describe)?;
        if let Some((place, CellValue::Text(shown))) = key_place.map(|place| (place, &cells[place]))
        {
            offered.push(OfferedKey {
                row: rows.len(),
                held: row.get(place).map_err(describe)?,
                shown: shown.clone(),
                is_text: number_texts.contains(&(rows.len(), place)),
            });
        }
        rows.push(cells);
    }
    let unreached = match &request.listed_for {
        Some(key) => find_unreached(conn, key, &offered)?,
        None => Vec::new(),
    };
    let total = match known_total(request, rows.len(), limit) {
        Some(total) => total,
        None => {
            let count_sql = format!(
                "SELECT COUNT(*) FROM {}{}",
                table_name(&info),
                make_where(&request.filter)
            );
            let counted: i64 = names
                .prepare(&count_sql)
                .and_then(|mut count| count.query_row([], |row| row.get(0)))
                .map_err(describe)?;
            counted.max(0) as u64
        }
    };
    let order_by = order_column(request, &info).to_string();
    Ok(TablePage {
        info,
        rows,
        total,
        offset: request.offset,
        order_by,
        millis: started.elapsed().as_millis() as u64,
        number_texts,
        unreached,
    })
}

/// The place of the column the foreign key of the request points at
fn listed_key_place(request: &PageRequest, info: &TableInfo) -> Option<usize> {
    let name = request.listed_for.as_ref()?.referenced_columns.first()?;
    info.columns.iter().position(|column| &column.name == name)
}

/// The values of a column for the list of a condition; search: the condition of search_filter
fn read_column_values(
    conn: &Connection,
    request: &ValuesRequest,
    search: &str,
) -> DbResult<ColumnValues> {
    let info = read_table_info(conn, schema_of(&request.database), &request.table)?;
    let column = listed_column(&info, request)?;
    let name = quote(&column.name);
    let sql = values_sql(&name, &table_name(&info), search, request);
    let mut statement = conn.prepare(&sql).map_err(describe)?;
    let mut found = statement.raw_query();
    let mut values = Vec::new();
    while let Some(row) = found.next().map_err(describe)? {
        values.push(to_cell(row.get_ref(0).map_err(describe)?));
    }
    Ok(column_values_of(values, request))
}

/// true: a text of a column without a type that a Save of the same text would keep as a number ('5' beside 5)
fn is_number_text(column: &ColumnInfo, value: ValueRef) -> bool {
    let ValueRef::Text(bytes) = value else {
        return false;
    };
    let Ok(text) = std::str::from_utf8(bytes) else {
        return false;
    };
    affinity_of(&column.type_name) == Affinity::Unchanged
        && !matches!(value_of(&Some(text.to_string())), Value::Text(_))
}

fn read_database_columns(conn: &Connection, database: &str) -> DbResult<Vec<TableColumn>> {
    let mut columns = Vec::new();
    for (table, _) in read_table_names(conn, database)? {
        // WHY each table alone: a view whose table was dropped has no columns, and it must not hide the others
        let Ok(rows) = read_columns(conn, database, &table) else {
            continue;
        };
        for row in rows {
            if columns.len() as u64 >= COLUMN_NAMES_MAX {
                return Ok(columns);
            }
            columns.push(TableColumn {
                table: table.clone(),
                table_sql: name_sql::of_sqlite(&table),
                name_sql: name_sql::of_sqlite(&row.name),
                name: row.name,
                type_name: row.type_name,
            });
        }
    }
    Ok(columns)
}

/// Why a run stopped before its end
enum Stop {
    /// An UPDATE or a DELETE that may change every row; alone: no other statement is in the run
    EveryRow {
        alone: bool,
    },
    Failed(String),
    /// A statement in an open transaction was stopped, and SQLite took the transaction back
    TakenBack,
}

fn failed(error: rusqlite::Error) -> Stop {
    Stop::Failed(describe(error))
}

/// The statements of sql on conn, one after the other: run_query and run_in_session run them. An error keeps the
/// results before it (an INSERT before a failed SELECT was done).
fn run_on(conn: &Connection, sql: &str, allow_every_row: bool, stop: &AtomicBool) -> QueryRun {
    let mut run = QueryRun::default();
    let started = Instant::now();
    let mut results = Vec::new();
    let stopped = run_statements(conn, sql, allow_every_row, stop, &mut results);
    run.millis = started.elapsed().as_millis() as u64;
    match stopped {
        Ok(()) => {}
        Err(Stop::EveryRow { alone }) => {
            run.every_row = alone;
            run.error = Some(if alone {
                EVERY_ROW_TEXT.to_string()
            } else {
                format!("{EVERY_ROW_TEXT}{NOT_ALONE_TEXT}")
            });
        }
        Err(Stop::Failed(error)) => run.error = Some(error),
        Err(Stop::TakenBack) => {
            run.error = Some(STOPPED_TEXT.to_string());
            run.notice = Some(TAKEN_BACK_TEXT.to_string());
        }
    }
    run.results = results;
    run
}

// WHY a Batch of rusqlite: SQLite finds where each statement ends (a ";" in a trigger does not end it), and a
// statement is made only after the one before it ran (it may use the table that one made)
fn run_statements(
    conn: &Connection,
    sql: &str,
    allow_every_row: bool,
    stop: &AtomicBool,
    results: &mut Vec<QueryResult>,
) -> Result<(), Stop> {
    // WHY nothing is asked then: a statement that writes fails, whatever the answer
    let is_asked = !allow_every_row && !conn.is_readonly(MAIN).unwrap_or(false);
    let names = QuotedNames::of(conn);
    let mut batch = Batch::new(conn, sql);
    while let Some(mut statement) = names.next(|| batch.next()).map_err(failed)? {
        // WHY here too: a small statement ends before the progress handler looks, so a script of INSERTs would be written
        // to its end
        check_stop(stop)?;
        // WHY: SQLite gives the empty statements before a statement as a part of it (";; DELETE FROM orders")
        let text = without_empty(&statement.expanded_sql().unwrap_or_default());
        if is_asked && may_change_every_row(conn, &statement, &text) {
            // WHY the next one is made: the person is asked only when the statement is alone in the run
            let next = names.next(|| batch.next());
            let alone = results.is_empty() && matches!(next, Ok(None));
            return Err(Stop::EveryRow { alone });
        }
        // WHY again: the plan waits while another program holds the file, and a stop that came then is no interrupt any
        // more (SQLite clears it when the next statement starts)
        check_stop(stop)?;
        let was_open = !conn.is_autocommit();
        let result = names.run(&text, || run_statement(conn, &mut statement));
        match result {
            Ok(result) => results.push(result),
            Err(error) if was_open && conn.is_autocommit() && is_interrupt(&error) => {
                return Err(Stop::TakenBack)
            }
            Err(error) => return Err(failed(error)),
        }
    }
    Ok(())
}

fn is_interrupt(error: &rusqlite::Error) -> bool {
    error.sqlite_error_code() == Some(ErrorCode::OperationInterrupted)
}

fn check_stop(stop: &AtomicBool) -> Result<(), Stop> {
    match stop.load(Ordering::Relaxed) {
        true => Err(Stop::Failed(STOPPED_TEXT.to_string())),
        false => Ok(()),
    }
}

fn run_statement(conn: &Connection, statement: &mut Statement) -> rusqlite::Result<QueryResult> {
    if statement.column_count() > 0 {
        return read_result(statement);
    }
    let changes_before = conn.total_changes();
    let rowid_before = conn.last_insert_rowid();
    statement.raw_execute()?;
    // WHY the total: changes() keeps the count of the last INSERT, UPDATE or DELETE after a CREATE TABLE
    let is_change = conn.total_changes() != changes_before;
    let rowid = conn.last_insert_rowid();
    Ok(QueryResult {
        has_rows: false,
        columns: Vec::new(),
        rows: Vec::new(),
        row_count: 0,
        affected_rows: if is_change { conn.changes() } else { 0 },
        last_insert_id: (rowid != rowid_before)
            .then(|| u64::try_from(rowid).ok())
            .flatten(),
        warnings: 0,
    })
}

fn read_result(statement: &mut Statement) -> rusqlite::Result<QueryResult> {
    let declared: Vec<(String, Option<String>)> = statement
        .columns()
        .iter()
        .map(|column| {
            (
                column.name().to_string(),
                column.decl_type().map(str::to_string),
            )
        })
        .collect();
    let count = declared.len();
    let mut first_kinds: Vec<Option<(&str, &str)>> = vec![None; count];
    let mut rows = Vec::new();
    let mut row_count: u64 = 0;
    let mut found = statement.raw_query();
    while let Some(row) = found.next()? {
        row_count += 1;
        if rows.len() >= QUERY_ROW_LIMIT {
            continue;
        }
        let mut cells = Vec::with_capacity(count);
        for (place, first_kind) in first_kinds.iter_mut().enumerate() {
            let value = row.get_ref(place)?;
            if first_kind.is_none() {
                *first_kind = kind_of_value(value);
            }
            cells.push(to_cell(value));
        }
        rows.push(cells);
    }
    let columns = declared
        .into_iter()
        .zip(first_kinds)
        .map(|((name, declared), first_kind)| column_of_result(name, declared, first_kind))
        .collect();
    Ok(QueryResult {
        has_rows: true,
        columns,
        rows,
        row_count,
        affected_rows: 0,
        last_insert_id: None,
        warnings: 0,
    })
}

/// A column of a result: its declared type when it is a column of a table, else the one of its first value
fn column_of_result(
    name: String,
    declared: Option<String>,
    first_kind: Option<(&str, &str)>,
) -> ColumnInfo {
    let (kind, type_name) = match declared {
        Some(declared) => (kind_of_type(&declared), declared),
        None => {
            let (kind, type_name) = first_kind.unwrap_or(("text", ""));
            (kind, type_name.to_string())
        }
    };
    ColumnInfo {
        name,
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

/// work on conn where cancel_query(session) finds it: a stop ends the statement that runs and every one after it
// WHY the progress handler: an interrupt that comes between two statements stops nothing, and the next one (the
// COUNT of a page) would run on, holding the connection
fn watched<T>(running: &Running, session: &str, conn: &Connection, work: impl FnOnce() -> T) -> T {
    watched_script(running, session, conn, |_| work())
}

/// watched, for a work of many small statements: it looks at the stop itself, before each one
fn watched_script<T>(
    running: &Running,
    session: &str,
    conn: &Connection,
    work: impl FnOnce(&AtomicBool) -> T,
) -> T {
    let stop = {
        let mut running = lock(running);
        // WHY the stop of watch_opening() is kept: a Stop that came while the file was opened
        let stop = match running.get(session) {
            Some(watch) if watch.handle.is_none() => watch.stop.clone(),
            _ => Arc::new(AtomicBool::new(false)),
        };
        let watch = Watch {
            handle: Some(conn.get_interrupt_handle()),
            stop: stop.clone(),
        };
        running.insert(session.to_string(), watch);
        stop
    };
    let looked_at = stop.clone();
    conn.progress_handler(
        STOP_LOOK_STEPS,
        Some(move || looked_at.load(Ordering::Relaxed)),
    );
    let done = work(&stop);
    conn.progress_handler(0, None::<fn() -> bool>);
    lock(running).remove(session);
    done
}

/// A session whose connection is being opened: cancel_query() finds it, and its first statement sees the stop.
// WHY: the first run of a tab opens its file and reads it, and waits there while another program holds the file
fn watch_opening(running: &Running, session: &str) {
    let watch = Watch {
        handle: None,
        stop: Arc::new(AtomicBool::new(false)),
    };
    lock(running).insert(session.to_string(), watch);
}

/// Stops the watched work of a session (false: none runs)
fn stop_watched(running: &Running, session: &str) -> bool {
    let running = lock(running);
    let Some(watch) = running.get(session) else {
        return false;
    };
    stop_watch(watch);
    true
}

fn stop_watch(watch: &Watch) {
    watch.stop.store(true, Ordering::Relaxed);
    if let Some(handle) = &watch.handle {
        handle.interrupt();
    }
}

/// run_on, stopped by cancel_query()
fn run_watched(
    running: &Running,
    session: &str,
    conn: &Connection,
    sql: &str,
    allow_every_row: bool,
) -> QueryRun {
    watched_script(running, session, conn, |stop| {
        run_on(conn, sql, allow_every_row, stop)
    })
}

/// A transaction the run left open is taken back here, and said, so a change is never thought saved when it is not
fn take_back_open_transaction(conn: &Connection) -> Option<String> {
    if conn.is_autocommit() {
        return None;
    }
    let _ = conn.execute_batch("ROLLBACK");
    Some(LEFT_OPEN_TEXT.to_string())
}

/// Ends a session: a transaction still open is taken back, its connection closed
fn end_session(slot: &Slot) {
    let Some(conn) = lock(slot).take() else {
        return;
    };
    if !conn.is_autocommit() {
        let _ = conn.execute_batch("ROLLBACK");
    }
}

/// Writes the rows of a statement one by one, as their bytes are (the cells of the page keep only 16 bytes of a BLOB).
/// A CSV file says the columns whose values an import of it would give another type
fn export_rows(
    statement: &mut Statement,
    columns: &[ColumnInfo],
    names: SqlNames,
    format: ExportFormat,
    out: &mut (dyn Write + Send),
) -> DbResult<Exported> {
    let count = statement.column_count();
    let checks_types = format == ExportFormat::Csv;
    let mut retyped = vec![false; count];
    let mut writer = ExportWriter::start(out, format, columns, names)?;
    let mut found = statement.raw_query();
    while let Some(row) = found.next().map_err(describe)? {
        let values: Vec<StoredValue> = (0..count)
            .map(|place| row.get_ref(place).map(stored_value))
            .collect::<Result<_, _>>()
            .map_err(describe)?;
        if checks_types {
            for (place, value) in values.iter().enumerate() {
                retyped[place] = retyped[place] || !comes_back_as_it_is(&columns[place], value);
            }
        }
        writer.write_stored_row(&values)?;
    }
    let exported = writer.finish()?;
    let retyped_columns = columns
        .iter()
        .zip(retyped)
        .filter(|(_, is_retyped)| *is_retyped);
    Ok(Exported {
        retyped: retyped_columns
            .map(|(column, _)| column.name.clone())
            .collect(),
        ..exported
    })
}

/// true: an import of the CSV file gives the value back with its type (and a text with its letters: one that is not
/// UTF-8 is in the file as the hex of its bytes)
fn comes_back_as_it_is(column: &ColumnInfo, value: &StoredValue) -> bool {
    let back = imported_value(column, csv_cell(value, &column.kind));
    match value {
        StoredValue::Null => back == Value::Null,
        StoredValue::Number(_) => matches!(back, Value::Integer(_) | Value::Real(_)),
        StoredValue::Text(bytes) => matches!(back, Value::Text(text) if text.as_bytes() == *bytes),
        StoredValue::Blob(_) => matches!(back, Value::Blob(_)),
    }
}

/// The table the INSERT statements of a result name: the table of its columns when they all come from one
fn table_of_result(statement: &Statement) -> String {
    let tables: Vec<Option<String>> = statement
        .columns_with_metadata()
        .iter()
        .map(|column| column.table_name().map(str::to_string))
        .collect();
    match tables.first() {
        Some(Some(first)) if tables.iter().all(|table| table.as_ref() == Some(first)) => {
            quote(first)
        }
        _ => quote("result"),
    }
}

fn export_statement(
    conn: &Connection,
    sql: &str,
    format: ExportFormat,
    out: &mut (dyn Write + Send),
) -> DbResult<Exported> {
    let quoted = QuotedNames::of(conn);
    let mut statement = quoted.prepare(sql).map_err(describe)?;
    if !statement.readonly() {
        return Err("An export runs a statement that only reads rows.".to_string());
    }
    if statement.column_count() == 0 {
        return Err("The statement gives no rows to export.".to_string());
    }
    let columns: Vec<ColumnInfo> = statement
        .columns()
        .iter()
        .map(|column| {
            column_of_result(
                column.name().to_string(),
                column.decl_type().map(str::to_string),
                None,
            )
        })
        .collect();
    let names = SqlNames {
        table: table_of_result(&statement),
        columns: quoted_names(&columns),
        source: "a query".to_string(),
        dialect: SqlDialect::Sqlite,
        overrides_identity: false,
        structure: String::new(),
        after_rows: String::new(),
    };
    export_rows(&mut statement, &columns, names, format, out)
}

fn read_content(conn: &Connection, database: &str) -> DbResult<DatabaseContent> {
    let mut statement = conn
        .prepare(&format!(
            "SELECT type, name FROM {}.sqlite_master WHERE type IN ('table', 'view', 'trigger') \
             AND name NOT LIKE 'sqlite\\_%' ESCAPE '\\' ORDER BY name",
            quote(database)
        ))
        .map_err(describe)?;
    let objects: Vec<(String, String)> = statement
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .and_then(Iterator::collect)
        .map_err(describe)?;
    let count_of = |kind: &str| objects.iter().filter(|(of, _)| of == kind).count() as u64;
    let mut content = DatabaseContent {
        tables: count_of("table"),
        views: count_of("view"),
        others: counted(count_of("trigger"), "trigger")
            .into_iter()
            .collect(),
        locked_reason: FILE_TEXT.to_string(),
        ..Default::default()
    };
    let mut count = RowCount::new();
    for (_, name) in objects.iter().filter(|(kind, _)| kind == "table") {
        if !count.may_go_on() {
            break;
        }
        let table = format!("{}.{}", quote(database), quote(name));
        let rows: i64 = conn
            .query_row(&RowCount::sql(&table), [], |row| row.get(0))
            .map_err(describe)?;
        count.add(rows as u64);
    }
    count.write_into(&mut content);
    Ok(content)
}

#[async_trait]
impl Driver for SqliteDriver {
    fn server_version(&self) -> String {
        self.version.clone()
    }

    async fn children(&self, path: &[String]) -> DbResult<Vec<TreeNode>> {
        match path {
            [] => Ok(vec![TreeNode {
                name: MAIN.to_string(),
                kind: "database".to_string(),
                has_children: true,
            }]),
            [database] => {
                let database = database.clone();
                let tables = self
                    .with_main(move |conn| read_table_names(conn, &database))
                    .await?;
                Ok(tables
                    .into_iter()
                    .map(|(name, kind)| TreeNode {
                        name,
                        kind,
                        has_children: false,
                    })
                    .collect())
            }
            _ => Ok(Vec::new()),
        }
    }

    async fn table_info(&self, database: &str, table: &str) -> DbResult<TableInfo> {
        let (database, table) = (schema_of(database).to_string(), table.to_string());
        self.with_main(move |conn| read_table_info(conn, &database, &table))
            .await
    }

    fn row_filter(&self, columns: &[String], values: &[CellValue]) -> DbResult<String> {
        row_filter(columns, values)
    }

    fn link_filter(&self, link: &LinkAsk) -> DbResult<String> {
        link_filter(link)
    }

    fn search_filter(&self, columns: &[String], text: &str) -> DbResult<String> {
        let term = |column: &str| format!("CAST({} AS TEXT)", quote(column));
        crate::grid::search_filter(
            columns,
            text,
            term,
            "LIKE",
            crate::sqlite_schema::literal_of,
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
            crate::sql::without_line_comments,
        )
    }

    fn filter_text(&self, columns: &[FilterColumn], rows: &[FilterRow]) -> FilterText {
        write_filter(&SqliteDialect, columns, rows)
    }

    fn filter_rows(&self, columns: &[FilterColumn], filter: &str) -> Vec<FilterRow> {
        read_filter(&SqliteDialect, columns, filter)
    }

    async fn column_values(&self, request: &ValuesRequest) -> DbResult<ColumnValues> {
        let search = self.search_filter(std::slice::from_ref(&request.column), &request.search)?;
        let (request, running) = (request.clone(), self.running.clone());
        self.with_main(move |conn| {
            watched(&running, &request.cancel_key, conn, || {
                read_column_values(conn, &request, &search)
            })
        })
        .await
    }

    async fn database_foreign_keys(&self, database: &str) -> DbResult<Vec<ForeignKey>> {
        let database = schema_of(database).to_string();
        self.with_main(move |conn| read_database_foreign_keys(conn, &database))
            .await
    }

    async fn page_sql(&self, request: &PageRequest) -> DbResult<String> {
        check_condition(&request.filter)?;
        let info = self.table_info(&request.database, &request.table).await?;
        Ok(page_sql_text(
            request,
            &info,
            &table_name(&info),
            |column| quote(&column.name),
            &[],
        ))
    }

    async fn database_columns(&self, database: &str) -> DbResult<Vec<TableColumn>> {
        let database = schema_of(database).to_string();
        self.with_main(move |conn| read_database_columns(conn, &database))
            .await
    }

    async fn table_structure(&self, database: &str, table: &str) -> DbResult<TableStructure> {
        let (database, table) = (schema_of(database).to_string(), table.to_string());
        self.with_main(move |conn| read_structure(conn, &database, &table))
            .await
    }

    async fn table_page(&self, request: &PageRequest) -> DbResult<TablePage> {
        check_condition(&request.filter)?;
        let (request, running) = (request.clone(), self.running.clone());
        self.with_main(move |conn| {
            let key = &request.cancel_key;
            if key.is_empty() {
                return read_page(conn, &request);
            }
            watched(&running, key, conn, || read_page(conn, &request))
        })
        .await
    }

    async fn save_changes(&self, database: &str, table: &str, edits: &TableEdits) -> DbResult<u64> {
        let (database, table) = (schema_of(database).to_string(), table.to_string());
        let edits = edits.clone();
        self.with_main(move |conn| {
            let info = read_table_info(conn, &database, &table)?;
            if !info.can_edit {
                return Err(info.read_only_reason);
            }
            edits.check_key(&info)?;
            let statements = make_statements(&info, &edits)?;
            write_statements(conn, &statements)?;
            Ok(edits.count() as u64)
        })
        .await
    }

    async fn cell_bytes(
        &self,
        database: &str,
        table: &str,
        cell: &CellRequest,
    ) -> DbResult<Vec<u8>> {
        let (database, table) = (schema_of(database).to_string(), table.to_string());
        let cell = cell.clone();
        self.with_main(move |conn| {
            let info = read_table_info(conn, &database, &table)?;
            read_cell(conn, &info, &cell)
        })
        .await
    }

    async fn save_sql(&self, database: &str, table: &str, edits: &TableEdits) -> DbResult<String> {
        let (database, table) = (schema_of(database).to_string(), table.to_string());
        let edits = edits.clone();
        self.with_main(move |conn| {
            let info = read_table_info(conn, &database, &table)?;
            if !info.can_edit {
                return Err(info.read_only_reason);
            }
            save_sql(&info, &edits)
        })
        .await
    }

    async fn run_query(
        &self,
        _database: &str,
        sql: &str,
        allow_every_row: bool,
    ) -> DbResult<QueryRun> {
        let (place, running, sql) = (self.place.clone(), self.running.clone(), sql.to_string());
        blocking(move || {
            let conn = open(&place)?;
            let mut run = run_watched(&running, "", &conn, &sql, allow_every_row);
            run.notice = take_back_open_transaction(&conn);
            Ok(run)
        })
        .await
    }

    async fn run_in_session(
        &self,
        session: &str,
        _database: &str,
        sql: &str,
        allow_every_row: bool,
    ) -> DbResult<QueryRun> {
        let slot = self.slot(session);
        let (place, running) = (self.place.clone(), self.running.clone());
        let (session, sql) = (session.to_string(), sql.to_string());
        blocking(move || {
            watch_opening(&running, &session);
            let mut held = lock(&slot);
            let conn = match held.take() {
                Some(conn) => conn,
                None => match open(&place) {
                    Ok(conn) => conn,
                    Err(error) => {
                        lock(&running).remove(&session);
                        return Ok(QueryRun {
                            error: Some(error),
                            ..QueryRun::default()
                        });
                    }
                },
            };
            let conn = held.insert(conn);
            let mut run = run_watched(&running, &session, conn, &sql, allow_every_row);
            run.in_transaction = !conn.is_autocommit();
            Ok(run)
        })
        .await
    }

    async fn close_session(&self, session: &str) {
        let Some(slot) = lock(&self.sessions).remove(session) else {
            return;
        };
        // WHY stopped first: its run holds the session until it ends
        let _ = self.cancel_query(session).await;
        let _ = blocking(move || {
            end_session(&slot);
            Ok(())
        })
        .await;
    }

    async fn schema_sql(
        &self,
        database: &str,
        table: &str,
        change: &SchemaChange,
    ) -> DbResult<String> {
        let (database, table) = (schema_of(database).to_string(), table.to_string());
        let change = change.clone();
        self.with_main(move |conn| statement_of(conn, &database, &table, &change))
            .await
    }

    async fn change_schema(
        &self,
        database: &str,
        table: &str,
        change: &SchemaChange,
    ) -> DbResult<()> {
        let (database, table) = (schema_of(database).to_string(), table.to_string());
        let change = change.clone();
        self.with_main(move |conn| {
            read_schema_again(conn, &database)?;
            let sql = statement_of(conn, &database, &table, &change)?;
            let is_strict =
                read_table_kind(conn, &database, &table)?.is_some_and(|kind| kind.is_strict);
            if let (SchemaChange::AddColumn { column, .. }, true) = (&change, is_strict) {
                try_default(conn, column)?;
            }
            // (without its commit() it is taken back)
            let tried = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)
                .map_err(describe)?;
            let before = stopped_writes(conn, &database)?;
            // WHY execute: it runs one statement, never a second one a name or a type could hide
            QuotedNames::of(conn)
                .run(&sql, || conn.execute(&sql, []))
                .map_err(describe)?;
            let after = stopped_writes(conn, &database)?;
            check_sqlite(&before, &after, &table, &change)?;
            check_sqlite_names(conn, &database, &table, &change)?;
            tried.commit().map_err(describe)
        })
        .await
    }

    async fn database_content(&self, database: &str) -> DbResult<DatabaseContent> {
        let database = schema_of(database).to_string();
        self.with_main(move |conn| read_content(conn, &database))
            .await
    }

    fn database_sql(&self, _: &str, _: DatabaseChange) -> DbResult<String> {
        Err(FILE_TEXT.to_string())
    }

    async fn change_database(&self, _: &str, _: DatabaseChange) -> DbResult<()> {
        Err(FILE_TEXT.to_string())
    }

    async fn export_database(
        &self,
        request: &DatabaseExport,
        progress: &Progress,
        out: &mut (dyn Write + Send),
    ) -> DbResult<DatabaseExported> {
        let exported = in_place(|| {
            let conn = open(&self.place)?;
            watched(&self.running, &request.cancel_key, &conn, || {
                sqlite_dump::export_database(&conn, &self.place.name(), request, progress, out)
            })
        });
        progress.end(exported)
    }

    async fn copy_database(&self, file: &Path, progress: &Progress) -> DbResult<()> {
        let copied = in_place(|| {
            let conn = open(&self.place)?;
            sqlite_dump::copy_database(&conn, file, &self.place.name(), progress)
        });
        progress.end(copied)
    }

    async fn import_database(
        &self,
        request: &DatabaseImport,
        file: &Path,
        progress: &Progress,
    ) -> DbResult<DatabaseImported> {
        let imported = in_place(|| {
            let opened = sqlite_restore::open_file(file, progress)?;
            let conn = open(&self.place)?;
            watched(&self.running, &request.cancel_key, &conn, || {
                sqlite_restore::fill_tables(&conn, opened)
            })
        });
        progress.end(imported)
    }

    fn is_own_file(&self, file: &Path) -> bool {
        // WHY canonical: one file has many paths (a link, a folder in other letters on a Mac)
        match (fs::canonicalize(file), fs::canonicalize(&self.place.file)) {
            (Ok(file), Ok(own)) => file == own,
            _ => false,
        }
    }

    async fn export_table(
        &self,
        request: &PageRequest,
        format: ExportFormat,
        out: &mut (dyn Write + Send),
    ) -> DbResult<Exported> {
        check_condition(&request.filter)?;
        let (structure, after_rows) = if format == ExportFormat::SqlWithStructure {
            let (database, table) = (
                schema_of(&request.database).to_string(),
                request.table.clone(),
            );
            self.with_main(move |conn| read_export_structure(conn, &database, &table))
                .await?
        } else {
            (String::new(), String::new())
        };
        in_place(|| {
            let conn = open(&self.place)?;
            let info = read_table_info(&conn, schema_of(&request.database), &request.table)?;
            let columns = export_columns_of(&info, format);
            let sql = make_select_sql(request, &info, &columns)?;
            let names = SqlNames {
                table: quote(&info.table),
                columns: quoted_names(&columns),
                source: table_name(&info),
                dialect: SqlDialect::Sqlite,
                overrides_identity: false,
                structure,
                after_rows,
            };
            let quoted = QuotedNames::of(&conn);
            let mut statement = quoted.prepare(&sql).map_err(describe)?;
            export_rows(&mut statement, &columns, names, format, out)
        })
    }

    async fn import_csv(
        &self,
        import: &CsvImport,
        input: &mut (dyn BufRead + Send),
    ) -> DbResult<u64> {
        in_place(|| {
            let mut conn = open(&self.place)?;
            let info = read_table_info(&conn, schema_of(&import.database), &import.table)?;
            import_rows(&mut conn, &info, import, input)
        })
    }

    async fn export_query(
        &self,
        session: &str,
        _database: &str,
        sql: &str,
        format: ExportFormat,
        out: &mut (dyn Write + Send),
    ) -> DbResult<Exported> {
        let statement = one_statement(sql)?;
        if session.is_empty() {
            return in_place(|| export_statement(&open(&self.place)?, statement, format, out));
        }
        let slot = self.slot(session);
        in_place(|| {
            let held = lock(&slot);
            let conn = held.as_ref().ok_or(EXPORT_LOST_TEXT)?;
            watched(&self.running, &export_key(session), conn, || {
                export_statement(conn, statement, format, out)
            })
        })
    }

    async fn cancel_query(&self, session: &str) -> DbResult<bool> {
        Ok(stop_watched(&self.running, session))
    }

    async fn close(&self) {
        for watch in lock(&self.running).values() {
            stop_watch(watch);
        }
        let slots: Vec<Slot> = lock(&self.sessions).drain().map(|(_, slot)| slot).collect();
        let _ = blocking(move || {
            for slot in &slots {
                end_session(slot);
            }
            Ok(())
        })
        .await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Long, but it ends: the test fails, it does not wait forever
    const LONG_COUNT: &str =
        "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 50000000) \
                              SELECT count(*) FROM n";

    #[test]
    fn a_stop_between_two_statements_stops_the_next_one() {
        let conn = Connection::open_in_memory().unwrap();
        let running = Running::default();
        let started = Instant::now();
        let counted = watched(&running, "page-1", &conn, || {
            let first: i64 = conn.query_row("SELECT 1", [], |row| row.get(0)).unwrap();
            assert!(stop_watched(&running, "page-1"));
            let count = conn.query_row(LONG_COUNT, [], |row| row.get::<_, i64>(0));
            (first, count)
        });
        assert_eq!(counted.0, 1);
        assert!(counted.1.is_err(), "the count ran: {:?}", counted.1);
        assert!(started.elapsed() < Duration::from_secs(1));
        assert!(!stop_watched(&running, "page-1"), "done: nothing to stop");
        let after: i64 = conn.query_row("SELECT 2", [], |row| row.get(0)).unwrap();
        assert_eq!(after, 2, "the connection runs the next statement");
    }
}
