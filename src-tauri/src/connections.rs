// Bismillah
//
// connections.rs - Ozden DB v0.2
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

use crate::settings;
use ozden_db_core::{
    ConnectionSettings, DbResult, Driver, ExportFormat, PageRequest, QueryRun, TableEdits,
    TablePage, TableStructure, TreeNode,
};
use serde::Serialize;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::BufWriter;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, State};

/// The drivers of the open connections, by their handle (main.rs gives it to .manage())
#[derive(Default)]
pub struct OpenConnections {
    last_handle: AtomicU32,
    drivers: Mutex<HashMap<u32, Arc<dyn Driver>>>,
}

impl OpenConnections {
    fn get(&self, handle: u32) -> Result<Arc<dyn Driver>, String> {
        let drivers = self
            .drivers
            .lock()
            .map_err(|_| "The connections are locked.".to_string())?;
        drivers
            .get(&handle)
            .cloned()
            .ok_or_else(|| "The connection is closed: open it again.".to_string())
    }

    fn add(&self, driver: Arc<dyn Driver>) -> Result<u32, String> {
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
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenAnswer {
    handle: u32,
    server_version: String,
}

/// The password of a connection: the one the page gives, or the kept one
fn password_of(id: &str, given: Option<String>) -> Result<Option<String>, String> {
    if given.is_some() || id.is_empty() {
        return Ok(given);
    }
    settings::kept_password(id)
}

/// Opens a connection and closes it: the version of the server, or the error. id: the kept password of a saved
/// connection when no password is given ("": a new connection).
#[tauri::command]
pub async fn test_connection(
    settings: ConnectionSettings,
    password: Option<String>,
    id: String,
) -> Result<String, String> {
    let password = password_of(&id, password)?;
    let driver = ozden_db_core::connect(&settings, password).await?;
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
) -> Result<OpenAnswer, String> {
    let saved = settings::find_connection(&app, &id)?;
    let password = password_of(&id, password)?;
    let driver: Arc<dyn Driver> =
        Arc::from(ozden_db_core::connect(&saved.settings, password).await?);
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

#[tauri::command]
pub async fn save_changes(
    open: State<'_, OpenConnections>,
    handle: u32,
    database: String,
    table: String,
    edits: TableEdits,
) -> Result<u64, String> {
    open.get(handle)?
        .save_changes(&database, &table, &edits)
        .await
}

#[tauri::command]
pub async fn run_query(
    open: State<'_, OpenConnections>,
    handle: u32,
    database: String,
    sql: String,
) -> Result<QueryRun, String> {
    open.get(handle)?.run_query(&database, &sql).await
}

/// true: the running query was asked to stop; false: no query was running (yet)
#[tauri::command]
pub async fn cancel_query(open: State<'_, OpenConnections>, handle: u32) -> Result<bool, String> {
    open.get(handle)?.cancel_query().await
}

/// Writes every row of a table that matches the condition of request, in its order, to the file at path (chosen by
/// the person in the save dialog); format: "csv" or "sql". The answer: the count of the rows.
#[tauri::command]
pub async fn export_table(
    open: State<'_, OpenConnections>,
    handle: u32,
    request: PageRequest,
    format: String,
    path: String,
) -> Result<u64, String> {
    let format = ExportFormat::parse(&format)?;
    let driver = open.get(handle)?;
    let mut file = ExportFile::create(&path)?;
    let exported = driver.export_table(&request, format, &mut file.out).await;
    file.finish(exported)
}

/// Runs again one statement that reads rows (it can not change data) and writes all its rows to the file at path
#[tauri::command]
pub async fn export_query(
    open: State<'_, OpenConnections>,
    handle: u32,
    database: String,
    sql: String,
    format: String,
    path: String,
) -> Result<u64, String> {
    let format = ExportFormat::parse(&format)?;
    let driver = open.get(handle)?;
    let mut file = ExportFile::create(&path)?;
    let exported = driver
        .export_query(&database, &sql, format, &mut file.out)
        .await;
    file.finish(exported)
}

/// The file of an export. WHY a ".part" file first: an export cut in the middle (a lost connection, a full disk)
/// must not leave half a file that looks whole, and must not delete the file it was to replace
struct ExportFile {
    out: BufWriter<File>,
    path: String,
    part_path: String,
}

impl ExportFile {
    fn create(path: &str) -> DbResult<Self> {
        let part_path = format!("{path}.part");
        let file = File::create(&part_path)
            .map_err(|error| format!("The file could not be made: {error}"))?;
        Ok(Self {
            out: BufWriter::new(file),
            path: path.to_string(),
            part_path,
        })
    }

    fn finish(self, exported: DbResult<u64>) -> DbResult<u64> {
        drop(self.out);
        let moved = exported.and_then(|count| {
            fs::rename(&self.part_path, &self.path)
                .map(|_| count)
                .map_err(|error| format!("The file could not be saved: {error}"))
        });
        if moved.is_err() {
            let _ = fs::remove_file(&self.part_path);
        }
        moved
    }
}
