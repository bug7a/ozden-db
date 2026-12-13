// Bismillah
//
// read_only.rs - Ozden DB v0.4
// THE LOCK OF A READ-ONLY CONNECTION (ConnectionSettings::read_only), kept in three places, none of them in the page:
// - ReadOnlyDriver stands before the driver: a Save, an import and a change of the structure are refused before they
//   reach it, and every table says it can not be edited.
// - check_statement: a run of an SQL tab takes only the statements that read (a list of what may run, so a statement
//   nobody thought of is refused).
// - the session itself: SQLite opens the file read only; MySQL and PostgreSQL start every transaction READ ONLY, so a
//   function or a WITH ... DELETE that writes is refused by the server.
// It keeps the person from a mistake. For a server the sure lock is still a user that may only read: what a superuser
// can do with a function of the server is not seen from here (the dialog of a connection says it).
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::{
    CellRequest, CellValue, ColumnValues, CsvImport, DatabaseChange, DatabaseContent,
    DatabaseExport, DatabaseExported, DatabaseImport, DatabaseImported, DbResult, Driver,
    ExportFormat, Exported, FilterColumn, FilterRow, FilterText, ForeignKey, PageRequest, Progress,
    QueryRun, SchemaChange, TableColumn, TableEdits, TableInfo, TablePage, TableStructure,
    TreeNode, ValuesRequest,
};
use async_trait::async_trait;
use std::io::{BufRead, Write};
use std::path::Path;

pub(crate) const READ_ONLY_TEXT: &str = "This connection is read only";

/// The first words of the statements that may run: the ones that read, and the ones of a transaction that reads
const ALLOWED_WORDS: &[&str] = &[
    "SELECT",
    "WITH",
    "TABLE",
    "VALUES",
    "(",
    "SHOW",
    "DESC",
    "DESCRIBE",
    "EXPLAIN",
    "USE",
    "SET",
    "BEGIN",
    "START",
    "COMMIT",
    "END",
    "ROLLBACK",
    "ABORT",
    "SAVEPOINT",
    "RELEASE",
];
/// The statements above that can open the lock or write a setting of the server, and the words that do it in them
const SETTING_WORDS: &[&str] = &["SET", "BEGIN", "START"];
const UNLOCKING_WORDS: &[&str] = &["write", "global", "persist", "persist_only", "password"];
// (transaction_read_only, default_transaction_read_only, tx_read_only, super_read_only)
const LOCK_SETTING_END: &str = "read_only";

/// Err: a statement a read-only connection does not run. word: its first word, as its driver reads it ("" or an odd
/// one is refused: the code of a /*! comment of MySQL too)
pub(crate) fn check_statement(word: &str, statement: &str) -> DbResult<()> {
    let word = word.to_uppercase();
    if word.is_empty() {
        return Err(format!("{READ_ONLY_TEXT}: the statement is not run."));
    }
    if !ALLOWED_WORDS.contains(&word.as_str()) {
        return Err(format!("{READ_ONLY_TEXT}: {word} is not run."));
    }
    if SETTING_WORDS.contains(&word.as_str()) && opens_lock(statement) {
        return Err(format!(
            "{READ_ONLY_TEXT}: a {word} that lets it write is not run."
        ));
    }
    Ok(())
}

/// SET SESSION TRANSACTION READ WRITE, SET default_transaction_read_only = off, SET GLOBAL..., SET DEFAULT ROLE...
fn opens_lock(statement: &str) -> bool {
    let words: Vec<String> = statement
        .split(|letter: char| !letter.is_alphanumeric() && letter != '_')
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect();
    let is_default_role = words.windows(2).any(|pair| pair == ["default", "role"]);
    is_default_role
        || words.iter().any(|word| {
            UNLOCKING_WORDS.contains(&word.as_str()) || word.ends_with(LOCK_SETTING_END)
        })
}

/// The driver of a read-only connection: what reads goes on to the driver, what writes is refused here
pub(crate) struct ReadOnlyDriver {
    inner: Box<dyn Driver>,
}

impl ReadOnlyDriver {
    pub fn new(inner: Box<dyn Driver>) -> Self {
        Self { inner }
    }
}

fn locked(info: TableInfo) -> TableInfo {
    TableInfo {
        can_edit: false,
        read_only_reason: format!("{READ_ONLY_TEXT}."),
        ..info
    }
}

fn refuse<T>(what: &str) -> DbResult<T> {
    Err(format!("{READ_ONLY_TEXT}: {what}."))
}

#[async_trait]
impl Driver for ReadOnlyDriver {
    fn server_version(&self) -> String {
        self.inner.server_version()
    }

    async fn children(&self, path: &[String]) -> DbResult<Vec<TreeNode>> {
        self.inner.children(path).await
    }

    async fn table_info(&self, database: &str, table: &str) -> DbResult<TableInfo> {
        self.inner.table_info(database, table).await.map(locked)
    }

    fn row_filter(&self, columns: &[String], values: &[CellValue]) -> DbResult<String> {
        self.inner.row_filter(columns, values)
    }

    fn link_filter(&self, key: &ForeignKey, values: &[CellValue]) -> DbResult<String> {
        self.inner.link_filter(key, values)
    }

    fn value_filter(
        &self,
        filter: &str,
        column: &str,
        type_name: &str,
        value: &CellValue,
    ) -> DbResult<String> {
        self.inner.value_filter(filter, column, type_name, value)
    }

    fn search_filter(&self, columns: &[String], text: &str) -> DbResult<String> {
        self.inner.search_filter(columns, text)
    }

    fn filter_text(&self, columns: &[FilterColumn], rows: &[FilterRow]) -> FilterText {
        self.inner.filter_text(columns, rows)
    }

    fn filter_rows(&self, columns: &[FilterColumn], filter: &str) -> Vec<FilterRow> {
        self.inner.filter_rows(columns, filter)
    }

    async fn column_values(&self, request: &ValuesRequest) -> DbResult<ColumnValues> {
        self.inner.column_values(request).await
    }

    async fn database_columns(&self, database: &str) -> DbResult<Vec<TableColumn>> {
        self.inner.database_columns(database).await
    }

    async fn database_foreign_keys(&self, database: &str) -> DbResult<Vec<ForeignKey>> {
        self.inner.database_foreign_keys(database).await
    }

    async fn page_sql(&self, request: &PageRequest) -> DbResult<String> {
        self.inner.page_sql(request).await
    }

    async fn table_structure(&self, database: &str, table: &str) -> DbResult<TableStructure> {
        self.inner.table_structure(database, table).await
    }

    async fn table_page(&self, request: &PageRequest) -> DbResult<TablePage> {
        let page = self.inner.table_page(request).await?;
        Ok(TablePage {
            info: locked(page.info),
            ..page
        })
    }

    async fn save_changes(&self, _: &str, _: &str, _: &TableEdits) -> DbResult<u64> {
        refuse("the changes are not saved")
    }

    async fn save_sql(&self, _: &str, _: &str, _: &TableEdits) -> DbResult<String> {
        refuse("a Save runs nothing")
    }

    async fn cell_bytes(
        &self,
        database: &str,
        table: &str,
        cell: &CellRequest,
    ) -> DbResult<Vec<u8>> {
        self.inner.cell_bytes(database, table, cell).await
    }

    async fn run_query(
        &self,
        database: &str,
        sql: &str,
        allow_every_row: bool,
    ) -> DbResult<QueryRun> {
        self.inner.run_query(database, sql, allow_every_row).await
    }

    async fn run_in_session(
        &self,
        session: &str,
        database: &str,
        sql: &str,
        allow_every_row: bool,
    ) -> DbResult<QueryRun> {
        self.inner
            .run_in_session(session, database, sql, allow_every_row)
            .await
    }

    async fn close_session(&self, session: &str) {
        self.inner.close_session(session).await;
    }

    async fn schema_sql(&self, _: &str, _: &str, _: &SchemaChange) -> DbResult<String> {
        refuse("its structure is not changed")
    }

    async fn change_schema(&self, _: &str, _: &str, _: &SchemaChange) -> DbResult<()> {
        refuse("its structure is not changed")
    }

    async fn database_content(&self, database: &str) -> DbResult<DatabaseContent> {
        self.inner.database_content(database).await
    }

    fn database_sql(&self, _: &str, _: DatabaseChange) -> DbResult<String> {
        refuse("its databases are not changed")
    }

    async fn change_database(&self, _: &str, _: DatabaseChange) -> DbResult<()> {
        refuse("its databases are not changed")
    }

    async fn export_database(
        &self,
        request: &DatabaseExport,
        progress: &Progress,
        out: &mut (dyn Write + Send),
    ) -> DbResult<DatabaseExported> {
        self.inner.export_database(request, progress, out).await
    }

    async fn copy_database(&self, file: &Path, progress: &Progress) -> DbResult<()> {
        self.inner.copy_database(file, progress).await
    }

    fn is_own_file(&self, file: &Path) -> bool {
        self.inner.is_own_file(file)
    }

    async fn export_structure(
        &self,
        request: &PageRequest,
        format: ExportFormat,
    ) -> DbResult<String> {
        self.inner.export_structure(request, format).await
    }

    async fn export_table(
        &self,
        request: &PageRequest,
        format: ExportFormat,
        out: &mut (dyn Write + Send),
    ) -> DbResult<Exported> {
        self.inner.export_table(request, format, out).await
    }

    async fn import_database(
        &self,
        _: &DatabaseImport,
        _: &Path,
        _: &Progress,
    ) -> DbResult<DatabaseImported> {
        refuse("the file is not imported")
    }

    async fn import_csv(&self, _: &CsvImport, _: &mut (dyn BufRead + Send)) -> DbResult<u64> {
        refuse("the file is not imported")
    }

    async fn export_query(
        &self,
        session: &str,
        database: &str,
        sql: &str,
        format: ExportFormat,
        out: &mut (dyn Write + Send),
    ) -> DbResult<Exported> {
        self.inner
            .export_query(session, database, sql, format, out)
            .await
    }

    async fn cancel_query(&self, session: &str) -> DbResult<bool> {
        self.inner.cancel_query(session).await
    }

    async fn close(&self) {
        self.inner.close().await;
    }
}

#[cfg(test)]
mod tests {
    use super::check_statement;

    #[test]
    fn what_reads_runs() {
        let statements = [
            ("SELECT", "SELECT 1"),
            ("select", "select * from t where note = 'write global'"),
            ("WITH", "WITH a AS (SELECT 1) SELECT * FROM a"),
            ("(", "(SELECT 1) UNION (SELECT 2)"),
            ("SHOW", "SHOW TABLES"),
            ("USE", "USE shop"),
            ("SET", "SET @city = 'Roma'"),
            ("SET", "SET search_path TO shop"),
            ("SET", "SET TRANSACTION ISOLATION LEVEL REPEATABLE READ"),
            ("BEGIN", "BEGIN"),
            ("START", "START TRANSACTION READ ONLY"),
            ("ROLLBACK", "ROLLBACK"),
        ];
        for (word, statement) in statements {
            assert_eq!(check_statement(word, statement), Ok(()), "{statement}");
        }
    }

    #[test]
    fn what_writes_or_opens_the_lock_does_not() {
        let statements = [
            ("DELETE", "DELETE FROM t"),
            ("CALL", "CALL clean_up()"),
            ("DO", "DO $$ BEGIN DELETE FROM t; END $$"),
            ("VACUUM", "VACUUM"),
            ("PREPARE", "PREPARE s FROM 'DELETE FROM t'"),
            ("", "/*!40000 DELETE FROM t */"),
            ("SET", "SET SESSION TRANSACTION READ WRITE"),
            ("SET", "set transaction_read_only = off"),
            ("SET", "SET default_transaction_read_only TO off"),
            ("SET", "SET @@SESSION.tx_read_only = 0"),
            ("SET", "SET @a = 1, GLOBAL max_connections = 5"),
            ("SET", "SET @@global.max_connections = 5"),
            ("SET", "SET PERSIST max_connections = 5"),
            ("SET", "SET PASSWORD = 'x'"),
            ("SET", "SET DEFAULT ROLE ALL TO root"),
            ("BEGIN", "BEGIN READ WRITE"),
            ("START", "START TRANSACTION READ  WRITE"),
        ];
        for (word, statement) in statements {
            assert!(check_statement(word, statement).is_err(), "{statement}");
        }
    }
}
