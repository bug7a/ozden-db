// Bismillah
//
// whole_database.rs - Ozden DB v0.4
// A WHOLE DATABASE AND A FILE: the export as SQL and the copy of a SQLite file. Such a work may take minutes, so the page
// gives it a name (a key of its own for each): it reads how far the work is by it, and stops it. The work itself is in
// ozden-db-core (dump.rs).
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::connections::{ExportFile, OpenConnections};
use ozden_db_core::{DatabaseExport, DatabaseExported, Progress, ProgressState};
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

/// How far a work is; None: it does not run (it has not started, or it is done)
#[tauri::command]
pub fn work_progress(works: State<'_, RunningWorks>, work: String) -> Option<ProgressState> {
    works.get(&work).map(|progress| progress.read())
}

/// Stops a work: between two statements, and in the middle of a long read. false: it does not run
#[tauri::command]
pub async fn stop_work(
    open: State<'_, OpenConnections>,
    works: State<'_, RunningWorks>,
    handle: u32,
    work: String,
) -> Result<bool, String> {
    let Some(progress) = works.get(&work) else {
        return Ok(false);
    };
    progress.stop();
    open.get(handle)?.cancel_query(&work).await?;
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
