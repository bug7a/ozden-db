// Bismillah
//
// lib.rs - Ozden DB v0.4
// THE CORE: what the app does with a database, without a window. The app (src-tauri/) calls it through its commands;
// a web server could call the same functions later, so nothing here knows Tauri. A kind of database is a driver: a
// struct that implements Driver (mysql.rs, sqlite.rs). The page never sees the SQL of a kind: the quoting of the names, the pages
// of rows and the names of the types are written in the driver. The commands and their answers: docs/api.md.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

mod conditions;
mod databases;
mod doubt;
mod dump;
mod export;
mod filter;
mod grid;
mod import;
mod json_text;
mod mysql;
mod mysql_databases;
mod mysql_dump;
mod mysql_exact;
mod mysql_import;
mod mysql_kept;
mod mysql_links;
mod mysql_moments;
mod mysql_restore;
mod mysql_schema;
mod mysql_sessions;
mod mysql_sql;
mod mysql_type;
mod mysql_witness;
mod name_sql;
mod new_file;
mod pg_databases;
mod pg_dump;
mod pg_restore;
mod pg_save;
mod pg_schema;
mod pg_sql;
mod postgres;
mod read_only;
mod restore;
mod sql;
mod sqlite;
mod sqlite_dump;
mod sqlite_names;
mod sqlite_plan;
mod sqlite_reach;
mod sqlite_restore;
mod sqlite_save;
mod sqlite_schema;
#[cfg(any(test, feature = "test-ssh-server"))]
pub mod ssh_test_server;
mod trigger_text;
mod tunnel;
mod uses;
mod written;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::io::{BufRead, Write};
use std::path::Path;

pub use databases::{DatabaseChange, DatabaseContent};
pub use dump::{
    check_dump, DatabaseExport, DatabaseExported, DumpContent, DumpCounts, DumpHead, DumpedTable,
    Progress, ProgressState,
};
pub use export::{structure_text, ExportFormat, ExportWriter, SqlDialect, SqlNames};
pub use import::{
    preview as csv_preview, CsvFile, CsvImport, CsvOptions, CsvPreview, PREVIEW_ROWS,
};
pub use new_file::{check_no_log, create_part_file, write_to_disk};
pub use restore::{read_dump_file, DatabaseImport, DatabaseImported, DumpFile};
pub use sql::{check_condition, is_one_statement, one_statement};
pub use sqlite::{
    create_file as create_sqlite_file, create_sample_file as create_sample_sqlite_file,
};
pub use sqlite_restore::import_to_new_file as import_to_new_sqlite_file;
pub use tunnel::{SshTrust, Tunnel, UNKNOWN_HOST_KEY};

/// The kinds of database the app can open (ConnectionSettings::kind)
pub const KINDS: &[&str] = &["mysql", "postgres", "sqlite"];
/// The kinds whose database is a file of this computer (ConnectionSettings::file), not a server
pub const FILE_KINDS: &[&str] = &["sqlite"];
/// The most rows of a page of a table
pub const PAGE_LIMIT_MAX: u64 = 1000;
/// The most columns database_columns gives (a database of very many tables offers the first ones)
pub const COLUMN_NAMES_MAX: u64 = 20000;
/// The most foreign keys database_foreign_keys gives
pub const FOREIGN_KEYS_MAX: usize = 5000;
/// The most rows a result of a query keeps (the others are only counted)
pub const QUERY_ROW_LIMIT: usize = 1000;

/// An error is a text for the person: the page shows it as it is
pub type DbResult<T> = Result<T, String>;

/// Where the server is and who connects (the password is given apart: it is never saved with these), or the file of
/// a database of a FILE_KINDS kind
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionSettings {
    pub kind: String,
    #[serde(default)]
    pub host: String,
    #[serde(default)]
    pub port: u16,
    #[serde(default)]
    pub user: String,
    /// The file of a SQLite database ("~/" is the home folder); "" for a server
    #[serde(default)]
    pub file: String,
    /// "": all the databases of the server
    #[serde(default)]
    pub database: String,
    #[serde(default)]
    pub use_tls: bool,
    /// The SSH server the connection goes through (None: straight to the server). host and port are then the
    /// database server as the SSH server sees it (Ex: 127.0.0.1: the SSH server itself).
    #[serde(default)]
    pub ssh: Option<SshSettings>,
    /// true: nothing is written through this connection (read_only.rs)
    #[serde(default)]
    pub read_only: bool,
}

impl ConnectionSettings {
    /// The database is a file of this computer: no host, no password, no SSH server
    pub fn uses_file(&self) -> bool {
        FILE_KINDS.contains(&self.kind.as_str())
    }
}

/// An SSH server between the app and the database server (its secret is given apart, as the password)
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SshSettings {
    pub host: String,
    pub port: u16,
    pub user: String,
    /// The private key file of the user ("~/" is the home folder); "": the user logs in with a password
    #[serde(default)]
    pub key_file: String,
    /// true: the user logs in with the keys of the SSH agent of the computer (no key file, no secret)
    #[serde(default)]
    pub use_agent: bool,
}

impl SshSettings {
    /// A password or the passphrase of a key file is given with it (not with the SSH agent)
    pub fn needs_secret(&self) -> bool {
        !self.use_agent
    }
}

/// The secrets of a connection, given apart from its settings (they are never saved with them)
#[derive(Clone, Debug, Default)]
pub struct Secrets {
    pub password: Option<String>,
    /// The password of the SSH user, or the passphrase of the key file
    pub ssh_secret: Option<String>,
}

/// A row of the tree of the side: a database, or a table or a view of a database
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TreeNode {
    pub name: String,
    /// "database", "table", "view"
    pub kind: String,
    pub has_children: bool,
}

/// A column of a table or of a result
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ColumnInfo {
    pub name: String,
    /// "number", "text", "date", "json", "binary": how the page shows and edits its values
    pub kind: String,
    /// The type as the server names it (Ex: "int unsigned", "decimal(12,2)")
    pub type_name: String,
    /// The type that keeps its values when type_name only names it: the base of a domain of PostgreSQL, what ANY is in a
    /// table of SQLite that is STRICT or not (None: type_name keeps them)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_type: Option<String>,
    pub is_key: bool,
    pub is_nullable: bool,
    /// The value a new row takes when it gets none (None: no default; a column of a result has none)
    pub default_value: Option<String>,
    /// The server gives the value of a new row (AUTO_INCREMENT)
    pub is_auto: bool,
    /// A generated column of a table: the server works its value out, and refuses one that is given
    #[serde(skip)]
    pub is_generated: bool,
    /// The values an ENUM column takes, in its order (empty: any value of its type)
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<String>,
}

/// A value of a cell. WHY a text for every number and date: the server writes it, so a BIGINT over 2^53 or a DECIMAL
/// reaches the page without a change (a number of JavaScript would round it).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum CellValue {
    Null,
    Text(String),
    /// Bytes that are not a text: their count and the hex of the first ones
    Binary {
        binary: usize,
        hex: String,
    },
}

/// What the editor knows of a table before it shows its rows
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TableInfo {
    pub database: String,
    pub table: String,
    /// "table" or "view"
    pub kind: String,
    pub columns: Vec<ColumnInfo>,
    /// The columns of the primary key, in its order
    pub key: Vec<String>,
    pub can_edit: bool,
    /// Why the rows can not be changed ("" when they can)
    pub read_only_reason: String,
    /// The storage engine of a table ("InnoDB", "MyISAM"...; "" for a view)
    pub engine: String,
    /// true: a Save is all or nothing; false (MyISAM and the like): each change is written at once, and a failed one
    /// can not take the ones before it back
    pub is_transactional: bool,
    /// The tables a trigger of this one writes into that can not take changes back (Ex: "log_lines (MyISAM)"): a
    /// failed Save or import takes back the rows of this table, not what its triggers wrote into them
    pub kept_by_triggers: Vec<String>,
    /// Its columns that point at the rows of other tables (or of itself)
    pub foreign_keys: Vec<ForeignKey>,
    /// The foreign keys of other tables (or of itself) that point at its rows: a delete or a change of a key may
    /// change their rows too (on_delete, on_update)
    pub referenced_by: Vec<ForeignKey>,
}

/// A foreign key: the values of its columns are the values of the referenced columns of a row of another table
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ForeignKey {
    pub name: String,
    pub database: String,
    pub table: String,
    pub columns: Vec<String>,
    pub referenced_database: String,
    pub referenced_table: String,
    /// In the order of columns
    pub referenced_columns: Vec<String>,
    /// What a delete of a referenced row does to the rows that point at it: "CASCADE" (they are deleted too),
    /// "SET NULL", "SET DEFAULT", "RESTRICT" or "NO ACTION" (the delete fails)
    pub on_delete: String,
    /// The same for a change of the referenced columns
    pub on_update: String,
    /// SQLite: the two columns compare otherwise (NOCASE, a number and a text), and the key compares its values as the
    /// referenced column does: link_filter looks through that one
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub compares_as_referenced: bool,
}

/// The link of a row: the rows of another table that have its values, in both directions of a foreign key
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkAsk {
    /// The columns of the other table
    pub columns: Vec<String>,
    pub values: Vec<CellValue>,
    /// The type of the column each value is of ([]: not known). SQLite: "TEXT" for a text in a column without a type,
    /// where 5 and '5' are two values the page shows the same
    #[serde(default)]
    pub types: Vec<String>,
    /// The foreign key of the other table, when its rows point at this one (None: this row points at it)
    #[serde(default)]
    pub key: Option<ForeignKey>,
}

impl LinkAsk {
    pub(crate) fn asked_columns(&self) -> &[String] {
        self.key.as_ref().map_or(&self.columns, |key| &key.columns)
    }
}

/// A column as the structure of its table shows it
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ColumnDetail {
    pub name: String,
    /// The type as the server writes it (Ex: "varchar(80)", "decimal(12,2)", "enum('a','b')")
    pub type_name: String,
    pub is_nullable: bool,
    pub is_key: bool,
    /// None: no default ("NULL" is the text of a default of NULL)
    pub default_value: Option<String>,
    /// What else the server says of the column (Ex: "auto_increment", "on update CURRENT_TIMESTAMP")
    pub extra: String,
    pub comment: String,
    /// The column as the dialog of a column edits it (None: it is locked, locked_reason says why)
    pub definition: Option<ColumnDefinition>,
    /// Why the column is changed only in the SQL tab ("" when the dialog can change it)
    pub locked_reason: String,
}

/// An index of a table
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexInfo {
    /// "PRIMARY" for the primary key
    pub name: String,
    /// Its columns in order ("name(10)": the first 10 characters; "(expression)": an index of an expression)
    pub columns: Vec<String>,
    pub is_unique: bool,
    /// "BTREE", "FULLTEXT", "SPATIAL", "HASH"
    pub index_type: String,
}

/// A column as the person writes it: a new one, or the new form of one
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ColumnDefinition {
    pub name: String,
    /// The type with its sizes and words (Ex: "varchar(80)", "decimal(12,2) unsigned", "enum('a','b')")
    pub type_name: String,
    pub is_nullable: bool,
    pub default: ColumnDefault,
    #[serde(default)]
    pub is_auto: bool,
    /// "CURRENT_TIMESTAMP" or "CURRENT_TIMESTAMP(n)": the value it takes when its row changes ("": none)
    #[serde(default)]
    pub on_update: String,
    #[serde(default)]
    pub comment: String,
    /// The character set and the collation of a text ("": the ones of the table). WHY here: a change of a column
    /// writes it whole, and one left out would turn back to the collation of the table without a word.
    #[serde(default)]
    pub charset: String,
    #[serde(default)]
    pub collation: String,
}

/// The value a new row takes in a column when it gets none
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(tag = "kind", content = "value", rename_all = "camelCase")]
pub enum ColumnDefault {
    /// No default: a new row must give a value (a column that can be NULL takes NULL)
    None,
    Null,
    /// A value, as a text (Ex: "0", "new", "2026-01-01")
    Text(String),
    /// The time of now: "CURRENT_TIMESTAMP" or "CURRENT_TIMESTAMP(n)" (another expression is written in the SQL tab)
    Expression(String),
}

/// A change of the structure: of the table the command names (createTable: the name of the new table)
#[derive(Clone, Debug, Deserialize)]
#[serde(
    tag = "action",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum SchemaChange {
    /// after: None at the end, "" the first column, a name after that column
    AddColumn {
        column: ColumnDefinition,
        #[serde(default)]
        after: Option<String>,
    },
    /// name: the column as it is now (column.name may be a new name)
    ChangeColumn {
        name: String,
        column: ColumnDefinition,
    },
    DropColumn {
        name: String,
    },
    /// name: "" the server names it; a column may be "name(10)" (the first 10 characters of a long text)
    AddIndex {
        #[serde(default)]
        name: String,
        columns: Vec<String>,
        #[serde(default)]
        is_unique: bool,
    },
    /// Not the primary key (the rows are found by it: it is changed in the SQL tab)
    DropIndex {
        name: String,
    },
    RenameTable {
        new_name: String,
    },
    DropTable,
    /// A table with its key id (a number the server gives, the primary key), then these columns (none: the others are
    /// added in its Structure later)
    CreateTable {
        #[serde(default)]
        columns: Vec<ColumnDefinition>,
    },
}

/// A column of a table or a view of a database, as a query editor offers its name
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TableColumn {
    pub table: String,
    /// The name as a query must write it: in quotes only when it needs them (Ex: "Users" of PostgreSQL, `order` of MySQL)
    pub table_sql: String,
    pub name: String,
    pub name_sql: String,
    /// Ex: "varchar(80)"
    pub type_name: String,
}

/// The structure of a table or a view: its columns and the statement that makes it (its indexes are in it)
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TableStructure {
    pub database: String,
    pub table: String,
    /// "table" or "view"
    pub kind: String,
    pub columns: Vec<ColumnDetail>,
    pub indexes: Vec<IndexInfo>,
    /// As TableInfo has them
    pub foreign_keys: Vec<ForeignKey>,
    pub referenced_by: Vec<ForeignKey>,
    pub create_sql: String,
    /// The storage engine of a table ("" for a view)
    pub engine: String,
}

/// A page of the rows of a table
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageRequest {
    pub database: String,
    pub table: String,
    /// The condition of the rows (the text after WHERE); "": all rows
    #[serde(default)]
    pub filter: String,
    /// A column name; "": the order of the primary key
    #[serde(default)]
    pub order_by: String,
    #[serde(default)]
    pub descending: bool,
    pub offset: u64,
    pub limit: u64,
    /// The count of the rows of this condition the page got before (a page turn, a new order): the server does not
    /// count them again while the rows it reads agree with it. None: count them.
    #[serde(default)]
    pub known_total: Option<u64>,
    /// The key cancel_query() stops the page by while it is read (a key of its own for each page: "" for none)
    #[serde(default)]
    pub cancel_key: String,
    /// true: the rows are not counted (a short list to choose from: the first rows are enough), total is the rows
    /// read. WHY: COUNT(*) reads every row of the condition a second time
    #[serde(default)]
    pub skip_count: bool,
    /// The foreign key whose value is chosen from these rows: SQLite says which of them it can not point at
    /// (TablePage::unreached); the other servers keep the two columns of a key alike
    #[serde(default)]
    pub listed_for: Option<ForeignKey>,
}

impl PageRequest {
    /// Every row of a table, in the order of its key (an export of a whole database)
    pub(crate) fn whole(database: &str, table: &str) -> Self {
        Self {
            database: database.to_string(),
            table: table.to_string(),
            filter: String::new(),
            order_by: String::new(),
            descending: false,
            offset: 0,
            limit: 0,
            known_total: None,
            cancel_key: String::new(),
            skip_count: true,
            listed_for: None,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TablePage {
    pub info: TableInfo,
    pub rows: Vec<Vec<CellValue>>,
    /// The rows that match the condition, in all the pages
    pub total: u64,
    pub offset: u64,
    /// The column the rows are ordered by (then by the key): the one of the request, or "" when the table has it no
    /// more
    pub order_by: String,
    pub millis: u64,
    /// SQLite: the cells ([row, column], from 0) whose value is a text that reads as a number ('5'), in a column
    /// without a type: the page has the same "5" for 5. A copy of one of them keeps it a text (CellEdit::is_text)
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub number_texts: Vec<(usize, usize)>,
    /// SQLite, with PageRequest::listed_for: the rows (from 0) whose key the column of that foreign key would keep as
    /// another one ('05' in a column of numbers is 5), so it can not point at them
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub unreached: Vec<usize>,
}

/// The changed cells of one row, found by the values of its primary key
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RowChange {
    /// The values of TableInfo::key, in its order, as the page got them
    pub key: Vec<Option<String>>,
    pub values: Vec<CellEdit>,
    /// The values of the cells as the page read them (it may send only the changed ones): a changed cell another
    /// session changed since then is not written over (the Save fails). SQLite compares every cell of a table it
    /// finds by its rowid (VACUUM gives its rows new numbers). Empty: not checked.
    #[serde(default)]
    pub old: Vec<CellEdit>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CellEdit {
    pub column: String,
    /// None: NULL
    pub value: Option<String>,
    /// The token of a file the person chose for a binary cell (the app keeps its bytes: the page never holds them)
    #[serde(default)]
    pub file: Option<String>,
    /// The bytes of file, put in by the app before a Save: written in place of value. Only into a binary column.
    #[serde(skip)]
    pub bytes: Option<std::sync::Arc<Vec<u8>>>,
    /// Of an old value of bytes (RowChange::old): its size and its first bytes, all the page has of it. A Save
    /// compares them with the cell (a binary cell is compared only when it is written).
    #[serde(default)]
    pub bytes_start: Option<BytesStart>,
    /// SQLite: the value stays a text though it reads as a number (a copy of a cell of TablePage::number_texts)
    #[serde(default)]
    pub is_text: bool,
}

/// What an export wrote
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Exported {
    pub rows: u64,
    /// The columns of a CSV file of SQLite with a value an import of the file would give another type: SQLite keeps
    /// the type of each value, a CSV file only its text ('5' comes back as 5, the bytes 414243 as 'ABC'). An SQL file
    /// keeps them
    pub retyped: Vec<String>,
}

/// The size of a value of bytes and the hex of its first bytes (CellValue::Binary)
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct BytesStart {
    pub binary: u64,
    pub hex: String,
}

impl BytesStart {
    /// Its first bytes, when they are hex and not more than the size
    pub fn first_bytes(&self) -> DbResult<Vec<u8>> {
        let bytes = crate::import::hex_bytes(&format!("0x{}", self.hex));
        match bytes {
            Some(bytes) if bytes.len() as u64 <= self.binary => Ok(bytes),
            _ => Err("The first bytes of a value are not hex: nothing is saved.".to_string()),
        }
    }
}

/// A cell of bytes whose whole value is read (Save to a file, the picture of a value), found by the key of its row
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CellRequest {
    /// The values of TableInfo::key, in its order
    pub key: Vec<Option<String>>,
    pub column: String,
    /// The size and the first bytes the page shows: the value read must still be that one
    pub bytes_start: BytesStart,
}

/// What Save writes to a table, all or nothing: the changed cells of rows, new rows and deleted rows
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TableEdits {
    /// The names of the key the page found its rows by, in the order of the values of each key (empty: not checked)
    #[serde(default)]
    pub key_columns: Vec<String>,
    /// The same changes again after a Save whose answer was lost: the server is asked first whether it was written
    #[serde(default)]
    pub is_again: bool,
    #[serde(default)]
    pub updates: Vec<RowChange>,
    /// A new row: the values the person gave (the other columns take their defaults)
    #[serde(default)]
    pub inserts: Vec<Vec<CellEdit>>,
    /// A deleted row: the values of TableInfo::key, in its order
    #[serde(default)]
    pub deletes: Vec<Vec<Option<String>>>,
    /// The cells of each deleted row as the page read them, in the order of deletes (may be empty): a row another
    /// session changed since is not deleted with that change
    #[serde(default)]
    pub deleted_old: Vec<Vec<CellEdit>>,
}

impl TableEdits {
    pub fn count(&self) -> usize {
        self.updates.len() + self.inserts.len() + self.deletes.len()
    }

    pub(crate) fn has_same_changes(&self, other: &Self) -> bool {
        self.key_columns == other.key_columns
            && self.updates == other.updates
            && self.inserts == other.inserts
            && self.deletes == other.deletes
            && self.deleted_old == other.deleted_old
    }

    /// WHY: the values of a key go without their names, so a key with its columns in another order (or other columns)
    /// would find another row
    pub(crate) fn check_key(&self, info: &TableInfo) -> DbResult<()> {
        if self.key_columns.is_empty() || self.key_columns == info.key {
            return Ok(());
        }
        Err(format!(
            "The key of {} changed after its rows were read: it was ({}), now it is ({}). Nothing is saved: show the \
             rows again, then make the changes again.",
            info.table,
            self.key_columns.join(", "),
            info.key.join(", ")
        ))
    }

    /// The cells of a deleted row as the page read them (empty: it did not send them)
    pub(crate) fn old_of_deleted(&self, place: usize) -> &[CellEdit] {
        self.deleted_old.get(place).map_or(&[][..], Vec::as_slice)
    }
}

/// The result of one statement of a query: rows (a SELECT) or the count of the rows it changed
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QueryResult {
    pub has_rows: bool,
    pub columns: Vec<ColumnInfo>,
    /// The first QUERY_ROW_LIMIT rows
    pub rows: Vec<Vec<CellValue>>,
    /// All the rows the server sent
    pub row_count: u64,
    pub affected_rows: u64,
    pub last_insert_id: Option<u64>,
    /// The warnings of the statement (a value the server changed, a cut text...)
    pub warnings: u16,
}

/// The results of the statements of a query, in their order; an error stops at its statement and the results before
/// it are kept (an INSERT before a failed SELECT was done)
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QueryRun {
    pub results: Vec<QueryResult>,
    pub error: Option<String>,
    pub millis: u64,
    /// true: the run stopped before its one statement, an UPDATE or a DELETE without a key in its WHERE and without
    /// a LIMIT (it may change every row): the page asks, then runs it again with allow_every_row
    pub every_row: bool,
    /// The warnings of the last statement, as "Warning 1265: Data truncated for column 'n' at row 1"
    pub warnings: Vec<String>,
    /// What happened to the whole run: a transaction it left open was taken back (a run with no session), the
    /// connection of the session was lost
    pub notice: Option<String>,
    /// A run in a session: its connection was lost before the answer of the last statement came, which may be done or
    /// not (a COMMIT too)
    pub answer_lost: bool,
    /// A run in a session: it went on in a new connection, as the old one was lost since the last run (what was SET in
    /// it, its variables and its temporary tables are gone)
    pub session_note: Option<String>,
    /// A run in a session: a transaction is open in it after the run (its changes are seen only there until COMMIT)
    pub in_transaction: bool,
}

/// A column a condition can ask about (ColumnInfo has the same three)
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FilterColumn {
    pub name: String,
    pub kind: String,
    pub type_name: String,
    /// The type under a type of the person (ColumnInfo::base_type)
    #[serde(default)]
    pub base_type: Option<String>,
}

/// What a condition asks of its column (filter.rs: which kinds of column take which)
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FilterAsk {
    #[default]
    Equals,
    NotEquals,
    Less,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
    /// Two values, both in (a range of days: the whole last day)
    Between,
    Contains,
    StartsWith,
    EndsWith,
    InList,
    NotInList,
    IsNull,
    IsNotNull,
    /// A condition of the person's own, kept as it was written: its text is the one value
    Sql,
}

/// A condition of the window of the WHERE: a row of it
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FilterRow {
    /// true: an OR joins it to the rows before it, else an AND (the first row: not read)
    #[serde(default)]
    pub is_or: bool,
    /// "" for a row of SQL
    #[serde(default)]
    pub column: String,
    pub ask: FilterAsk,
    #[serde(default)]
    pub values: Vec<String>,
    /// true: the rows whose column is NULL too (a NULL is not equal, and not different, to any value)
    #[serde(default)]
    pub with_null: bool,
}

/// The rows of the window written as a condition
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FilterText {
    /// The text after WHERE; "" while a row has an error
    pub filter: String,
    /// The error of each row ("": it is right)
    pub errors: Vec<String>,
}

/// The values a list of a condition offers: the ones of a column, each once, in their order
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ValuesRequest {
    pub database: String,
    pub table: String,
    pub column: String,
    /// Only the values that hold this text ("": all)
    #[serde(default)]
    pub search: String,
    pub limit: u64,
    /// cancel_query() stops the read by it ("" for none)
    #[serde(default)]
    pub cancel_key: String,
}

/// NULL is not among them (the page offers it for a column that can be NULL)
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ColumnValues {
    pub values: Vec<String>,
    pub has_more: bool,
}

/// What every kind of database does for the app
#[async_trait]
pub trait Driver: Send + Sync {
    /// Ex: "8.4.11", "11.4.2-MariaDB"
    fn server_version(&self) -> String;
    /// The rows under a row of the tree: [] the databases, [database] its tables and views
    async fn children(&self, path: &[String]) -> DbResult<Vec<TreeNode>>;
    async fn table_info(&self, database: &str, table: &str) -> DbResult<TableInfo>;
    /// The condition (the text after WHERE) of the rows whose columns have these values: the rows a foreign key
    /// links. It means the same in every sql_mode of the server.
    fn row_filter(&self, columns: &[String], values: &[CellValue]) -> DbResult<String>;
    /// The condition of the rows a link opens (LinkAsk)
    fn link_filter(&self, link: &LinkAsk) -> DbResult<String> {
        self.row_filter(link.asked_columns(), &link.values)
    }
    /// The condition of the rows whose column has this value (NULL: IS NULL), after filter (the condition of the rows
    /// shown) when it has one, and not a second time: "Filter by this value" of the menu of a cell. type_name: of the column, as its
    /// ColumnInfo has it
    fn value_filter(
        &self,
        filter: &str,
        column: &str,
        type_name: &str,
        value: &CellValue,
    ) -> DbResult<String>;
    /// The condition of the rows whose columns hold a text (a part of one of their values): the list of the rows a
    /// foreign key can point at. "": no text, every row
    fn search_filter(&self, columns: &[String], text: &str) -> DbResult<String>;
    /// The conditions of the window of the WHERE as the text after WHERE (filter.rs)
    fn filter_text(&self, columns: &[FilterColumn], rows: &[FilterRow]) -> FilterText;
    /// The text after WHERE as the rows of the window: what is no such row stays as it was written (FilterAsk::Sql)
    fn filter_rows(&self, columns: &[FilterColumn], filter: &str) -> Vec<FilterRow>;
    /// The values of a column, as the grid shows them, for the list of a condition
    async fn column_values(&self, request: &ValuesRequest) -> DbResult<ColumnValues>;
    /// The columns of every table and view of a database, table by table in their order (at most COLUMN_NAMES_MAX)
    async fn database_columns(&self, database: &str) -> DbResult<Vec<TableColumn>>;
    /// The foreign keys of every table of a database (at most FOREIGN_KEYS_MAX): the SQL tab offers the conditions of
    /// a JOIN from them
    async fn database_foreign_keys(&self, database: &str) -> DbResult<Vec<ForeignKey>>;
    /// The SELECT of a page as the SQL tab shows it (Open as SQL): every column, the condition as it was written, the
    /// order of the page and its place
    async fn page_sql(&self, request: &PageRequest) -> DbResult<String>;
    async fn table_structure(&self, database: &str, table: &str) -> DbResult<TableStructure>;
    async fn table_page(&self, request: &PageRequest) -> DbResult<TablePage>;
    /// Writes all the edits or none of them; returns the count of the changed, new and deleted rows
    async fn save_changes(&self, database: &str, table: &str, edits: &TableEdits) -> DbResult<u64>;
    /// What save_changes would run for edits, as a text to read: the statements with their values written in, in
    /// their transaction (the page shows it before a Save). Nothing runs.
    async fn save_sql(&self, database: &str, table: &str, edits: &TableEdits) -> DbResult<String>;
    /// The whole value of a cell of bytes, when it is still the one the page read (its size and first bytes)
    async fn cell_bytes(
        &self,
        database: &str,
        table: &str,
        cell: &CellRequest,
    ) -> DbResult<Vec<u8>>;
    /// Runs the statements of sql in database ("": the default of the connection). An UPDATE or a DELETE that may
    /// change every row of its table stops the run (QueryRun::every_row) unless allow_every_row. A transaction the
    /// run leaves open is taken back (QueryRun::notice says it).
    async fn run_query(
        &self,
        database: &str,
        sql: &str,
        allow_every_row: bool,
    ) -> DbResult<QueryRun>;
    /// run_query in a session of its own (an SQL tab), kept from one run to the next: a transaction it leaves open
    /// stays open (QueryRun::in_transaction) until a COMMIT or a ROLLBACK, or close_session
    async fn run_in_session(
        &self,
        session: &str,
        database: &str,
        sql: &str,
        allow_every_row: bool,
    ) -> DbResult<QueryRun>;
    /// Ends a session: its running query is stopped, a transaction still open is taken back
    async fn close_session(&self, session: &str);
    /// The statement a change of the structure would run (the page shows it before it runs)
    async fn schema_sql(
        &self,
        database: &str,
        table: &str,
        change: &SchemaChange,
    ) -> DbResult<String>;
    /// Runs a change of the structure, in a strict sql_mode: a change of a type that would cut or change a value
    /// fails, and the data stays as it was
    async fn change_schema(
        &self,
        database: &str,
        table: &str,
        change: &SchemaChange,
    ) -> DbResult<()>;
    /// What is in a database, and why it can not be dropped when it can not (PostgreSQL: a schema)
    async fn database_content(&self, database: &str) -> DbResult<DatabaseContent>;
    /// The statement a new database, or the drop of one, would run
    fn database_sql(&self, database: &str, change: DatabaseChange) -> DbResult<String>;
    /// Makes a database, or drops one with everything in it; nothing outside it goes with it
    async fn change_database(&self, database: &str, change: DatabaseChange) -> DbResult<()>;
    /// Writes a whole database, or the chosen tables of it, into out as SQL (dump.rs): everything as it was at one
    /// moment. The page reads progress, and stops the work with it
    async fn export_database(
        &self,
        request: &DatabaseExport,
        progress: &Progress,
        out: &mut (dyn Write + Send),
    ) -> DbResult<DatabaseExported>;
    /// Copies the file of the database into file, an empty one (SQLite only: the others are kept by a server)
    async fn copy_database(&self, _file: &Path, _progress: &Progress) -> DbResult<()> {
        Err(
            "Only a SQLite database is a file that can be copied: export this one as SQL."
                .to_string(),
        )
    }
    /// Reads a file of export_database() into a new database, or only rows into the tables of one that is there (restore.rs):
    /// all of it, or nothing. A SQLite database takes only rows so: import_to_new_sqlite_file() makes a new one
    async fn import_database(
        &self,
        request: &DatabaseImport,
        file: &Path,
        progress: &Progress,
    ) -> DbResult<DatabaseImported>;
    /// true: file is the one the database itself is in. An export is never written over it
    fn is_own_file(&self, _file: &Path) -> bool {
        false
    }
    /// The statements that make the table of request, when format asks for them (ExportFormat::SqlWithStructure);
    /// else "". An export_table writes them before its rows.
    async fn export_structure(
        &self,
        request: &PageRequest,
        format: ExportFormat,
    ) -> DbResult<String> {
        if format != ExportFormat::SqlWithStructure {
            return Ok(String::new());
        }
        let structure = self
            .table_structure(&request.database, &request.table)
            .await?;
        structure_text(&structure)
    }
    /// Writes to out every row of a table that matches the condition of request, in its order (its offset and limit
    /// are not used); with ExportFormat::SqlWithStructure the statements that make the table first. Returns the
    /// count of the rows.
    async fn export_table(
        &self,
        request: &PageRequest,
        format: ExportFormat,
        out: &mut (dyn Write + Send),
    ) -> DbResult<Exported>;
    /// Writes the rows of a CSV file into a table, all or none (one transaction, a strict sql_mode); the error names
    /// the line of the file. Returns the count of the rows.
    async fn import_csv(
        &self,
        import: &CsvImport,
        input: &mut (dyn BufRead + Send),
    ) -> DbResult<u64>;
    /// Runs again one statement that reads rows (in a read-only transaction: it can not change data) and writes all
    /// its rows to out, not only the first QUERY_ROW_LIMIT. session: the one whose run gave the rows (its variables,
    /// its temporary tables and its settings count), with no transaction open in it; "": a connection of its own
    async fn export_query(
        &self,
        session: &str,
        database: &str,
        sql: &str,
        format: ExportFormat,
        out: &mut (dyn Write + Send),
    ) -> DbResult<Exported>;
    /// Stops the query that runs now (its run_query ends with an error). false: no query was running yet (a Stop
    /// that came before its query reached the server: the page asks again while it waits for the answer)
    /// session: the session of the run ("": a run_query)
    async fn cancel_query(&self, session: &str) -> DbResult<bool>;
    /// Ends the sessions (their open transactions are taken back) and the connections
    async fn close(&self);
}

/// Opens a connection with the driver of its kind (through its SSH tunnel when it has one), behind the lock of a
/// read-only one
pub async fn connect(
    settings: &ConnectionSettings,
    secrets: &Secrets,
    trust: &SshTrust,
) -> DbResult<Box<dyn Driver>> {
    let driver = connect_driver(settings, secrets, trust).await?;
    if settings.read_only {
        return Ok(Box::new(read_only::ReadOnlyDriver::new(driver)));
    }
    Ok(driver)
}

async fn connect_driver(
    settings: &ConnectionSettings,
    secrets: &Secrets,
    trust: &SshTrust,
) -> DbResult<Box<dyn Driver>> {
    if settings.kind == "sqlite" {
        return Ok(Box::new(sqlite::SqliteDriver::connect(settings).await?));
    }
    let tunnel = match &settings.ssh {
        Some(ssh) => Some(
            Tunnel::open(
                ssh,
                secrets.ssh_secret.clone(),
                trust,
                &settings.host,
                settings.port,
            )
            .await?,
        ),
        None => None,
    };
    match settings.kind.as_str() {
        "mysql" => Ok(Box::new(
            mysql::MySqlDriver::connect(settings, secrets.password.clone(), tunnel).await?,
        )),
        "postgres" => Ok(Box::new(
            postgres::PostgresDriver::connect(settings, secrets.password.clone(), tunnel).await?,
        )),
        other => Err(format!("Ozden DB can not open a \"{other}\" database yet.")),
    }
}
