// Bismillah
//
// whole_database.rs - Ozden DB v0.4
// A WHOLE DATABASE AND A FILE: the export as SQL, the copy of a SQLite file, and the import of a file an export wrote. Such
// a work may take minutes, so the page gives it a name (a key of its own for each): it reads how far the work is by it, and
// stops it. The work itself is in ozden-db-core (dump.rs, restore.rs).
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::connections::{ExportFile, OpenConnections};
use ozden_db_core::{
    DatabaseExport, DatabaseExported, DatabaseImport, DatabaseImported, DumpFile, Progress,
    ProgressState,
};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use tauri::State;

/// The works that run now, by the key of the page (main.rs gives it to .manage())
#[derive(Default)]
pub struct RunningWorks {
    works: Mutex<HashMap<String, Arc<Progress>>>,
}

impl RunningWorks {
    fn lock(&self) -> MutexGuard<'_, HashMap<String, Arc<Progress>>> {
        self.works
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn start(&self, work: &str) -> Arc<Progress> {
        let progress = Arc::new(Progress::default());
        self.lock().insert(work.to_string(), progress.clone());
        progress
    }

    fn get(&self, work: &str) -> Option<Arc<Progress>> {
        self.lock().get(work).cloned()
    }

    fn end(&self, work: &str) {
        self.lock().remove(work);
    }
}

/// Writes a database, or the chosen tables of it, to the file at path (chosen by the person in the save dialog) as SQL.
/// The answer: the rows of each table, and what is not in the file
#[tauri::command]
pub async fn export_database(
    open: State<'_, OpenConnections>,
    works: State<'_, RunningWorks>,
    handle: u32,
    request: DatabaseExport,
    path: String,
    work: String,
) -> Result<DatabaseExported, String> {
    let driver = open.get(handle)?;
    let mut file = ExportFile::create(driver.as_ref(), &path)?;
    let request = DatabaseExport {
        cancel_key: work.clone(),
        ..request
    };
    let progress = works.start(&work);
    let exported = driver
        .export_database(&request, &progress, &mut file.out)
        .await;
    works.end(&work);
    file.finish(exported)
}

/// Copies the file of a SQLite database to path, page by page
#[tauri::command]
pub async fn copy_database(
    open: State<'_, OpenConnections>,
    works: State<'_, RunningWorks>,
    handle: u32,
    path: String,
    work: String,
) -> Result<(), String> {
    let driver = open.get(handle)?;
    check_no_log(Path::new(&path))?;
    let file = ExportFile::create(driver.as_ref(), &path)?;
    let progress = works.start(&work);
    let copied = driver.copy_database(&file.part_path, &progress).await;
    works.end(&work);
    file.finish(copied)
}

/// WHY: SQLite reads the log beside a database into it, so the log of an older file would go into the copy that takes its
/// place. A log is there while another program has the file open, or when one ended in the middle of a write
fn check_no_log(path: &Path) -> Result<(), String> {
    for ending in ["-wal", "-journal"] {
        let mut name = path.as_os_str().to_owned();
        name.push(ending);
        let log = PathBuf::from(name);
        if log.metadata().is_ok_and(|file| file.len() > 0) {
            return Err(format!(
                "The file {} is in use (there is a {ending} file beside it): choose another name.",
                path.display()
            ));
        }
    }
    Ok(())
}

/// What the file at path (chosen by the person in the open dialog) says of itself: the page asks then where it goes
#[tauri::command(async)]
pub fn read_database_file(path: String) -> Result<DumpFile, String> {
    ozden_db_core::read_dump_file(Path::new(&path))
}

/// Reads the file into a new database, or its rows into the tables of one that is there. The answer: the rows of each table,
/// and what to know of them
#[tauri::command]
pub async fn import_database(
    open: State<'_, OpenConnections>,
    works: State<'_, RunningWorks>,
    handle: u32,
    database: String,
    path: String,
    work: String,
) -> Result<DatabaseImported, String> {
    let driver = open.get(handle)?;
    let request = DatabaseImport {
        database,
        cancel_key: work.clone(),
    };
    let progress = works.start(&work);
    let imported = driver
        .import_database(&request, Path::new(&path), &progress)
        .await;
    works.end(&work);
    imported
}

/// Reads the file into a new SQLite database file (new_path: from the save dialog; a file that is there is never written
/// over). No connection is needed
#[tauri::command]
pub async fn import_to_sqlite_file(
    works: State<'_, RunningWorks>,
    path: String,
    new_path: String,
    work: String,
) -> Result<DatabaseImported, String> {
    let progress = works.start(&work);
    // WHY a thread of its own: the rows may take minutes to write
    let imported = tauri::async_runtime::spawn_blocking(move || {
        ozden_db_core::import_to_new_sqlite_file(Path::new(&path), Path::new(&new_path), &progress)
    })
    .await;
    works.end(&work);
    imported.map_err(|error| format!("The file is not imported: {error}"))?
}

/// How far a work is; None: it does not run (it has not started, or it is done)
#[tauri::command]
pub fn work_progress(works: State<'_, RunningWorks>, work: String) -> Option<ProgressState> {
    works.get(&work).map(|progress| progress.read())
}

/// Stops a work: between two statements, and in the middle of a long one. false: it does not run. handle: its connection,
/// None for a work without one
#[tauri::command]
pub async fn stop_work(
    open: State<'_, OpenConnections>,
    works: State<'_, RunningWorks>,
    handle: Option<u32>,
    work: String,
) -> Result<bool, String> {
    let Some(progress) = works.get(&work) else {
        return Ok(false);
    };
    progress.stop();
    if let Some(handle) = handle {
        open.get(handle)?.cancel_query(&work).await?;
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_with_a_log_beside_it_is_not_written_over() {
        let name = format!("ozden-db-test-log-{}.sqlite", std::process::id());
        let file = std::env::temp_dir().join(name);
        let log = PathBuf::from(format!("{}-wal", file.display()));
        assert!(check_no_log(&file).is_ok());
        std::fs::write(&log, "").unwrap();
        assert!(check_no_log(&file).is_ok());
        std::fs::write(&log, "a write on its way").unwrap();
        assert!(check_no_log(&file).unwrap_err().contains("-wal"));
        std::fs::remove_file(log).unwrap();
    }

    #[test]
    fn a_work_is_found_only_while_it_runs() {
        let works = RunningWorks::default();
        let progress = works.start("export-1");
        assert!(Arc::ptr_eq(&works.get("export-1").unwrap(), &progress));
        assert!(works.get("export-2").is_none());
        works.end("export-1");
        assert!(works.get("export-1").is_none());
    }
}
