// Bismillah
//
// connections.rs - Ozden DB v0.3
// THE OPEN CONNECTIONS: the page opens a saved connection and gets a number (a handle); every other command names
// it. A command here only finds the driver of the handle and calls ozden-db-core: the work with the database is
// there, so a web server could call the same functions.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::cell_files::ChosenFiles;
use crate::settings;
use ozden_db_core::{
    CellValue, ColumnValues, ConnectionSettings, CsvFile, CsvImport, CsvPreview, DatabaseChange,
    DatabaseContent, DbResult, Driver, ExportFormat, Exported, FilterColumn, FilterRow, FilterText,
    ForeignKey, LinkAsk, PageRequest, QueryRun, SchemaChange, Secrets, SshSettings, SshTrust,
    TableColumn, TableEdits, TablePage, TableStructure, TreeNode, ValuesRequest,
};
use serde::Serialize;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, State};

/// How long the end of the app waits for its servers. WHY a limit: one that does not answer must not keep the app open
const END_LIMIT: Duration = Duration::from_secs(3);

/// The drivers of the open connections, by their handle (main.rs gives it to .manage())
#[derive(Default)]
pub struct OpenConnections {
    last_handle: AtomicU32,
    drivers: Mutex<HashMap<u32, Arc<dyn Driver>>>,
}

impl OpenConnections {
    pub(crate) fn get(&self, handle: u32) -> Result<Arc<dyn Driver>, String> {
        let drivers = self
            .drivers
            .lock()
            .map_err(|_| "The connections are locked.".to_string())?;
        drivers
            .get(&handle)
            .cloned()
            .ok_or_else(|| "The connection is closed: open it again.".to_string())
    }

    pub(crate) fn add(&self, driver: Arc<dyn Driver>) -> Result<u32, String> {
        let handle = self.last_handle.fetch_add(1, Ordering::SeqCst) + 1;
        let mut drivers = self
            .drivers
            .lock()
            .map_err(|_| "The connections are locked.".to_string())?;
        drivers.insert(handle, driver);
        Ok(handle)
    }

    fn take(&self, handle: u32) -> Option<Arc<dyn Driver>> {
        self.drivers
            .lock()
            .ok()
            .and_then(|mut drivers| drivers.remove(&handle))
    }

    /// The app ends (RunEvent::Exit of main.rs): what still runs is stopped, and an open transaction is taken back. WHY: a
    /// server whose client is gone runs a statement to its end, so the rows of an UPDATE the person was told is stopped
    /// would be changed
    pub fn close_all(&self) {
        let drivers: Vec<Arc<dyn Driver>> = match self.drivers.lock() {
            Ok(mut drivers) => drivers.drain().map(|(_, driver)| driver).collect(),
            Err(_) => return,
        };
        let (closing, all_closed) = mpsc::channel::<()>();
        for driver in drivers {
            let closing = closing.clone();
            tauri::async_runtime::spawn(async move {
                driver.close().await;
                drop(closing);
            });
        }
        drop(closing);
        // (nothing is sent: the wait ends when every connection has dropped its end of the channel)
        let _ = all_closed.recv_timeout(END_LIMIT);
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenAnswer {
    handle: u32,
    server_version: String,
}

/// The secrets of a connection: the ones the page gives, else the kept ones of a saved connection (id "": a new one)
fn secrets_of(
    id: &str,
    settings: &ConnectionSettings,
    password: Option<String>,
    ssh_secret: Option<String>,
) -> Result<Secrets, String> {
    // WHY first: a file has no password, and the store of the system is not asked (macOS may ask the person)
    if settings.uses_file() {
        return Ok(Secrets::default());
    }
    let is_saved = !id.is_empty();
    let password = match password {
        None if is_saved => settings::kept_password(id)?,
        given => given,
    };
    let ssh_secret = match ssh_secret {
        None if is_saved && settings.ssh.as_ref().is_some_and(SshSettings::needs_secret) => {
            settings::kept_ssh_secret(id)?
        }
        given => given,
    };
    Ok(Secrets {
        password,
        ssh_secret,
    })
}

/// accepted_host_key: the fingerprint of the key of the SSH server the person accepted (after the error
/// SSH_UNKNOWN_HOST_KEY); it is kept in known_hosts of the folder of the settings
fn trust_of(app: &AppHandle, accepted_host_key: Option<String>) -> Result<SshTrust, String> {
    Ok(SshTrust {
        known_hosts_file: Some(settings::known_hosts_file(app)?),
        accepted: accepted_host_key,
    })
}

/// Makes a new empty SQLite database file (path: from the save dialog of the system; a file that is there is never
/// written over)
#[tauri::command(async)]
pub fn new_sqlite_file(path: String) -> Result<(), String> {
    ozden_db_core::create_sqlite_file(&path)
}

const SAMPLE_FILE_NAME: &str = "sample-shop.sqlite";

/// The path of the sample database (a shop in a SQLite file, in the folder of the data of the app), made the first
/// time; later it is the same file, with what the person changed in it
#[tauri::command]
pub async fn sample_sqlite_file(app: AppHandle) -> Result<String, String> {
    let folder = settings::data_folder(&app)?;
    // WHY a thread of its own: the rows of the sample take a moment to write, the window keeps moving
    tauri::async_runtime::spawn_blocking(move || {
        fs::create_dir_all(&folder)
            .map_err(|error| format!("{} is not made: {error}", folder.display()))?;
        let file = folder.join(SAMPLE_FILE_NAME);
        if !file.exists() {
            ozden_db_core::create_sample_sqlite_file(&file)?;
        }
        Ok(file.to_string_lossy().into_owned())
    })
    .await
    .map_err(|error| format!("The sample database is not made: {error}"))?
}

/// Opens a connection and closes it: the version of the server, or the error. id: the kept secrets of a saved
/// connection when none are given ("": a new connection).
#[tauri::command]
pub async fn test_connection(
    app: AppHandle,
    settings: ConnectionSettings,
    password: Option<String>,
    ssh_secret: Option<String>,
    id: String,
    accepted_host_key: Option<String>,
) -> Result<String, String> {
    let secrets = secrets_of(&id, &settings, password, ssh_secret)?;
    let trust = trust_of(&app, accepted_host_key)?;
    let driver = ozden_db_core::connect(&settings, &secrets, &trust).await?;
    let version = driver.server_version();
    driver.close().await;
    Ok(version)
}

#[tauri::command]
pub async fn open_connection(
    app: AppHandle,
    open: State<'_, OpenConnections>,
    id: String,
    password: Option<String>,
    ssh_secret: Option<String>,
    accepted_host_key: Option<String>,
) -> Result<OpenAnswer, String> {
    let saved = settings::find_connection(&app, &id)?;
    let secrets = secrets_of(&id, &saved.settings, password, ssh_secret)?;
    let trust = trust_of(&app, accepted_host_key)?;
    let driver: Arc<dyn Driver> =
        Arc::from(ozden_db_core::connect(&saved.settings, &secrets, &trust).await?);
    let server_version = driver.server_version();
    let handle = open.add(driver)?;
    Ok(OpenAnswer {
        handle,
        server_version,
    })
}

#[tauri::command]
pub async fn close_connection(open: State<'_, OpenConnections>, handle: u32) -> Result<(), String> {
    if let Some(driver) = open.take(handle) {
        driver.close().await;
    }
    Ok(())
}

/// The rows under a row of the tree: [] the databases, [database] its tables and views
#[tauri::command]
pub async fn tree_children(
    open: State<'_, OpenConnections>,
    handle: u32,
    path: Vec<String>,
) -> Result<Vec<TreeNode>, String> {
    open.get(handle)?.children(&path).await
}

#[tauri::command]
pub async fn table_page(
    open: State<'_, OpenConnections>,
    handle: u32,
    request: PageRequest,
) -> Result<TablePage, String> {
    open.get(handle)?.table_page(&request).await
}

/// The columns of a table as the server describes them, and the statement that makes it
#[tauri::command]
pub async fn table_structure(
    open: State<'_, OpenConnections>,
    handle: u32,
    database: String,
    table: String,
) -> Result<TableStructure, String> {
    open.get(handle)?.table_structure(&database, &table).await
}

/// The names a query editor offers: the columns of every table and view of a database
#[tauri::command]
pub async fn database_columns(
    open: State<'_, OpenConnections>,
    handle: u32,
    database: String,
) -> Result<Vec<TableColumn>, String> {
    open.get(handle)?.database_columns(&database).await
}

/// The foreign keys of every table of a database (the JOIN ... ON the SQL editor offers)
#[tauri::command]
pub async fn database_foreign_keys(
    open: State<'_, OpenConnections>,
    handle: u32,
    database: String,
) -> Result<Vec<ForeignKey>, String> {
    open.get(handle)?.database_foreign_keys(&database).await
}

/// The SELECT of the rows a table page shows (its condition, its order, its page): "Open as SQL"
#[tauri::command]
pub async fn page_sql(
    open: State<'_, OpenConnections>,
    handle: u32,
    request: PageRequest,
) -> Result<String, String> {
    open.get(handle)?.page_sql(&request).await
}

/// The condition of the rows the link of a row opens (a foreign key, in both directions)
#[tauri::command]
pub fn row_filter(
    open: State<'_, OpenConnections>,
    handle: u32,
    link: LinkAsk,
) -> Result<String, String> {
    open.get(handle)?.link_filter(&link)
}

/// The condition of the rows whose columns hold a text: the list of the rows a foreign key can point at
#[tauri::command]
pub fn search_filter(
    open: State<'_, OpenConnections>,
    handle: u32,
    columns: Vec<String>,
    text: String,
) -> Result<String, String> {
    open.get(handle)?.search_filter(&columns, &text)
}

/// The condition of the rows whose column has the value of a cell, after the condition of the rows shown
#[tauri::command]
pub fn value_filter(
    open: State<'_, OpenConnections>,
    handle: u32,
    filter: String,
    column: String,
    type_name: String,
    value: CellValue,
) -> Result<String, String> {
    open.get(handle)?
        .value_filter(&filter, &column, &type_name, &value)
}

/// The conditions of the window of the WHERE as a text, and the error of each (no text while one is wrong)
#[tauri::command]
pub fn filter_text(
    open: State<'_, OpenConnections>,
    handle: u32,
    columns: Vec<FilterColumn>,
    rows: Vec<FilterRow>,
) -> Result<FilterText, String> {
    Ok(open.get(handle)?.filter_text(&columns, &rows))
}

/// The text after WHERE as the conditions of the window: what is no condition of it stays a text of SQL
#[tauri::command]
pub fn filter_rows(
    open: State<'_, OpenConnections>,
    handle: u32,
    columns: Vec<FilterColumn>,
    filter: String,
) -> Result<Vec<FilterRow>, String> {
    Ok(open.get(handle)?.filter_rows(&columns, &filter))
}

/// The values of a column, each once, for the list of a condition (cancel_query stops it by its cancelKey)
#[tauri::command]
pub async fn column_values(
    open: State<'_, OpenConnections>,
    handle: u32,
    request: ValuesRequest,
) -> Result<ColumnValues, String> {
    open.get(handle)?.column_values(&request).await
}

/// Writes the edits of a table, all or nothing; the bytes of a chosen file go into its cell (cell_files.rs)
#[tauri::command]
pub async fn save_changes(
    open: State<'_, OpenConnections>,
    files: State<'_, ChosenFiles>,
    handle: u32,
    database: String,
    table: String,
    mut edits: TableEdits,
) -> Result<u64, String> {
    files.fill(&mut edits)?;
    let saved = open
        .get(handle)?
        .save_changes(&database, &table, &edits)
        .await?;
    files.forget(&mut edits);
    Ok(saved)
}

/// What a Save of edits would run, as a text to read: its statements with their values written in (the page shows
/// it before the Save). Nothing runs.
#[tauri::command]
pub async fn save_sql(
    open: State<'_, OpenConnections>,
    files: State<'_, ChosenFiles>,
    handle: u32,
    database: String,
    table: String,
    mut edits: TableEdits,
) -> Result<String, String> {
    files.fill(&mut edits)?;
    open.get(handle)?.save_sql(&database, &table, &edits).await
}

/// The statement a change of the structure would run: the page shows it before the person says yes
#[tauri::command]
pub async fn schema_sql(
    open: State<'_, OpenConnections>,
    handle: u32,
    database: String,
    table: String,
    change: SchemaChange,
) -> Result<String, String> {
    open.get(handle)?
        .schema_sql(&database, &table, &change)
        .await
}

#[tauri::command]
pub async fn change_schema(
    open: State<'_, OpenConnections>,
    handle: u32,
    database: String,
    table: String,
    change: SchemaChange,
) -> Result<(), String> {
    open.get(handle)?
        .change_schema(&database, &table, &change)
        .await
}

/// What is in a database, and why it can not be dropped when it can not
#[tauri::command]
pub async fn database_content(
    open: State<'_, OpenConnections>,
    handle: u32,
    database: String,
) -> Result<DatabaseContent, String> {
    open.get(handle)?.database_content(&database).await
}

/// The statement of a new database, or of the drop of one: the page shows it before the person says yes
#[tauri::command]
pub fn database_sql(
    open: State<'_, OpenConnections>,
    handle: u32,
    database: String,
    change: DatabaseChange,
) -> Result<String, String> {
    open.get(handle)?.database_sql(&database, change)
}

#[tauri::command]
pub async fn change_database(
    open: State<'_, OpenConnections>,
    handle: u32,
    database: String,
    change: DatabaseChange,
) -> Result<(), String> {
    open.get(handle)?.change_database(&database, change).await
}

#[tauri::command]
pub async fn run_query(
    open: State<'_, OpenConnections>,
    handle: u32,
    database: String,
    sql: String,
    allow_every_row: Option<bool>,
    session: Option<String>,
) -> Result<QueryRun, String> {
    let driver = open.get(handle)?;
    let allow_every_row = allow_every_row.unwrap_or(false);
    match session.filter(|key| !key.is_empty()) {
        Some(key) => {
            driver
                .run_in_session(&key, &database, &sql, allow_every_row)
                .await
        }
        None => driver.run_query(&database, &sql, allow_every_row).await,
    }
}

/// true: the running query was asked to stop; false: no query was running (yet)
#[tauri::command]
pub async fn cancel_query(
    open: State<'_, OpenConnections>,
    handle: u32,
    session: Option<String>,
) -> Result<bool, String> {
    open.get(handle)?
        .cancel_query(&session.unwrap_or_default())
        .await
}

/// The end of the session of an SQL tab (the tab is closed): a transaction still open is taken back
#[tauri::command]
pub async fn close_query_session(
    open: State<'_, OpenConnections>,
    handle: u32,
    session: String,
) -> Result<(), String> {
    open.get(handle)?.close_session(&session).await;
    Ok(())
}

/// Writes every row of a table that matches the condition of request, in its order, to the file at path (chosen by
/// the person in the save dialog); format: "csv", "sql" or "sqlWithStructure" (its CREATE TABLE first). The answer:
/// the count of the rows.
#[tauri::command]
pub async fn export_table(
    open: State<'_, OpenConnections>,
    handle: u32,
    request: PageRequest,
    format: String,
    path: String,
) -> Result<Exported, String> {
    let format = ExportFormat::parse(&format)?;
    let driver = open.get(handle)?;
    let mut file = ExportFile::create(driver.as_ref(), &path)?;
    let exported = driver.export_table(&request, format, &mut file.out).await;
    file.finish(exported)
}

/// The first rows of a CSV file the person chose. delimiter: "" finds it from the first line.
#[tauri::command(async)]
pub fn preview_csv(
    path: String,
    delimiter: String,
    has_header: bool,
) -> Result<CsvPreview, String> {
    CsvFile::open(&path)?.preview(&delimiter, has_header)
}

/// Writes the rows of a CSV file into a table, all or none; the count of the rows. stamp: of the preview the columns
/// were chosen from (a file that changed since is refused)
#[tauri::command]
pub async fn import_csv(
    open: State<'_, OpenConnections>,
    handle: u32,
    import: CsvImport,
    path: String,
    stamp: String,
) -> Result<u64, String> {
    let driver = open.get(handle)?;
    let mut file = CsvFile::open(&path)?;
    file.check_stamp(&stamp)?;
    driver.import_csv(&import, &mut file.input).await
}

/// Runs again one statement that reads rows (it can not change data) and writes all its rows to the file at path.
/// session: the SQL tab that showed them (none: a connection of its own)
#[tauri::command]
pub async fn export_query(
    open: State<'_, OpenConnections>,
    handle: u32,
    session: Option<String>,
    database: String,
    sql: String,
    format: String,
    path: String,
) -> Result<Exported, String> {
    let format = ExportFormat::parse(&format)?;
    if format == ExportFormat::SqlWithStructure {
        return Err(
            "A result of a query has no table of its own: export it as INSERT statements."
                .to_string(),
        );
    }
    let driver = open.get(handle)?;
    let mut file = ExportFile::create(driver.as_ref(), &path)?;
    let exported = driver
        .export_query(
            &session.unwrap_or_default(),
            &database,
            &sql,
            format,
            &mut file.out,
        )
        .await;
    file.finish(exported)
}

/// The file of an export. WHY a ".part" file first: an export cut in the middle (a lost connection, a full disk)
/// must not leave half a file that looks whole, and must not delete the file it was to replace
pub(crate) struct ExportFile {
    pub(crate) out: BufWriter<File>,
    path: String,
    pub(crate) part_path: PathBuf,
}

impl ExportFile {
    pub(crate) fn create(driver: &dyn Driver, path: &str) -> DbResult<Self> {
        if driver.is_own_file(Path::new(path)) {
            return Err(
                "This is the file of the database itself: choose another name.".to_string(),
            );
        }
        let (part_path, file) = ozden_db_core::create_part_file(Path::new(path))
            .map_err(|error| format!("The file could not be made: {error}"))?;
        Ok(Self {
            out: BufWriter::new(file),
            path: path.to_string(),
            part_path,
        })
    }

    pub(crate) fn finish<T>(self, exported: DbResult<T>) -> DbResult<T> {
        // WHY the file is closed before its new name: Windows does not rename an open one
        let written = match self.out.into_inner() {
            Ok(file) => ozden_db_core::write_to_disk(&file),
            Err(error) => Err(error.into_error()),
        };
        let moved = exported.and_then(|answer| {
            written
                .and_then(|()| fs::rename(&self.part_path, &self.path))
                .map(|()| answer)
                .map_err(|error| format!("The file could not be saved: {error}"))
        });
        if moved.is_err() {
            let _ = fs::remove_file(&self.part_path);
        }
        moved
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    // Long, but it ends: the test fails, it does not wait for ever
    const LONG_INSERT: &str =
        "INSERT INTO log WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 50000000) \
         SELECT i FROM n";

    #[test]
    fn the_end_of_the_app_stops_what_runs() {
        let file = std::env::temp_dir().join(format!("ozden-db-end-{}.sqlite", std::process::id()));
        let _ = fs::remove_file(&file);
        let path = file.to_string_lossy().to_string();
        ozden_db_core::create_sqlite_file(&path).unwrap();
        let settings = ConnectionSettings {
            kind: "sqlite".to_string(),
            host: String::new(),
            port: 0,
            user: String::new(),
            file: path,
            database: String::new(),
            use_tls: false,
            ssh: None,
            read_only: false,
        };
        let (secrets, trust) = (Secrets::default(), SshTrust::default());
        let connect = || ozden_db_core::connect(&settings, &secrets, &trust);
        let driver = tauri::async_runtime::block_on(connect()).unwrap();
        let driver: Arc<dyn Driver> = Arc::from(driver);
        let made = driver.run_query("", "CREATE TABLE log (n)", true);
        tauri::async_runtime::block_on(made).unwrap();
        let open = OpenConnections::default();
        open.add(driver.clone()).unwrap();

        let runner = driver.clone();
        let run = tauri::async_runtime::spawn(async move {
            runner.run_in_session("tab", "", LONG_INSERT, true).await
        });
        std::thread::sleep(Duration::from_millis(300));
        let started = Instant::now();
        open.close_all();
        assert!(started.elapsed() < END_LIMIT, "the limit was not needed");
        let run = tauri::async_runtime::block_on(run).unwrap().unwrap();
        assert!(run.error.is_some(), "the INSERT ran to its end");

        let driver = tauri::async_runtime::block_on(connect()).unwrap();
        let count = driver.run_query("", "SELECT count(*) FROM log", true);
        let count = tauri::async_runtime::block_on(count).unwrap();
        assert_eq!(
            count.results[0].rows[0][0],
            CellValue::Text("0".to_string())
        );
        tauri::async_runtime::block_on(driver.close());
        let _ = fs::remove_file(&file);
    }
}
