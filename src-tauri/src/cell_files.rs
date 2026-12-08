// Bismillah
//
// cell_files.rs - Ozden DB v0.4
// THE FILES OF CELLS OF BYTES: a file the person chooses for a cell is read here and kept by a token until the Save
// writes it (the page never holds its bytes, only their size and the first ones); the whole value of a cell is read
// here to be written to a file or shown as a picture.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
//
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::connections::OpenConnections;
use ozden_db_core::{CellEdit, CellRequest, TableEdits};
use serde::Serialize;
use std::collections::VecDeque;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use tauri::ipc::Response;
use tauri::State;

const MEGABYTE: u64 = 1024 * 1024;
/// The largest file a cell takes here. WHY a limit: the file is kept in memory until the Save, and a server takes a
/// statement of a limited size (max_allowed_packet of MySQL: 64 MB by default)
const FILE_LIMIT: u64 = 64 * MEGABYTE;
/// The most bytes of chosen files kept at once: an older file goes first (its Save then asks to choose it again)
const KEPT_LIMIT: u64 = 256 * MEGABYTE;
/// The largest value shown as a picture
const PICTURE_LIMIT: u64 = 16 * MEGABYTE;
/// The first bytes the page gets of a file, as of a value of bytes in a cell
const START_BYTES: usize = 16;

/// A chosen file: its token and its bytes
type KeptFile = (String, Arc<Vec<u8>>);

/// The files the person chose for cells, by their token, the oldest first (main.rs gives it to .manage())
#[derive(Default)]
pub struct ChosenFiles {
    last_token: AtomicU64,
    files: Mutex<VecDeque<KeptFile>>,
}

/// A chosen file as the page shows it in its cell
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChosenFile {
    token: String,
    /// The name of the file, without its folder
    name: String,
    /// Its size and the hex of its first bytes, as a value of bytes in a cell
    binary: u64,
    hex: String,
}

impl ChosenFiles {
    fn lock(&self) -> Result<MutexGuard<'_, VecDeque<KeptFile>>, String> {
        self.files
            .lock()
            .map_err(|_| "The chosen files are locked.".to_string())
    }

    fn keep(&self, bytes: Vec<u8>) -> Result<String, String> {
        self.keep_within(bytes, KEPT_LIMIT)
    }

    /// Keeps bytes; the oldest files go while all of them are more than limit
    fn keep_within(&self, bytes: Vec<u8>, limit: u64) -> Result<String, String> {
        let token = format!(
            "file-{}",
            self.last_token.fetch_add(1, Ordering::SeqCst) + 1
        );
        let mut files = self.lock()?;
        files.push_back((token.clone(), Arc::new(bytes)));
        let mut kept: u64 = files.iter().map(|(_, bytes)| bytes.len() as u64).sum();
        while kept > limit && files.len() > 1 {
            if let Some((_, oldest)) = files.pop_front() {
                kept -= oldest.len() as u64;
            }
        }
        Ok(token)
    }

    /// Puts the bytes of their files into the cells of edits. A token the app keeps no more stays without them: the
    /// Save refuses it.
    pub fn fill(&self, edits: &mut TableEdits) -> Result<(), String> {
        let files = self.lock()?;
        for cell in cells_of(edits) {
            let Some(token) = &cell.file else {
                continue;
            };
            cell.bytes = files
                .iter()
                .find(|(kept, _)| kept == token)
                .map(|(_, bytes)| bytes.clone());
        }
        Ok(())
    }

    /// Forgets the files of edits that were saved
    pub fn forget(&self, edits: &mut TableEdits) {
        let tokens: Vec<String> = cells_of(edits)
            .filter_map(|cell| cell.file.clone())
            .collect();
        if let Ok(mut files) = self.lock() {
            files.retain(|(token, _)| !tokens.contains(token));
        }
    }
}

/// The new values of edits: of the changed rows and of the new ones
fn cells_of(edits: &mut TableEdits) -> impl Iterator<Item = &mut CellEdit> {
    let changed = edits
        .updates
        .iter_mut()
        .flat_map(|change| change.values.iter_mut());
    changed.chain(edits.inserts.iter_mut().flatten())
}

fn hex_of(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02X}")).collect()
}

fn not_read(error: std::io::Error) -> String {
    format!("The file could not be read: {error}")
}

/// Reads a file the person chose for a cell of bytes and keeps it until the Save
#[tauri::command(async)]
pub fn keep_cell_file(files: State<'_, ChosenFiles>, path: String) -> Result<ChosenFile, String> {
    let size = fs::metadata(&path).map_err(not_read)?.len();
    if size > FILE_LIMIT {
        return Err(format!(
            "The file has {} MB: a cell takes a file of at most {} MB here.",
            size.div_ceil(MEGABYTE),
            FILE_LIMIT / MEGABYTE
        ));
    }
    let bytes = fs::read(&path).map_err(not_read)?;
    let name = Path::new(&path)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let binary = bytes.len() as u64;
    let hex = hex_of(&bytes[..bytes.len().min(START_BYTES)]);
    let token = files.keep(bytes)?;
    Ok(ChosenFile {
        token,
        name,
        binary,
        hex,
    })
}

/// Writes the whole value of a cell of bytes to the file at path (chosen by the person in the save dialog), when it
/// is still the value the page shows. The answer: its size.
#[tauri::command]
pub async fn save_cell_file(
    open: State<'_, OpenConnections>,
    handle: u32,
    database: String,
    table: String,
    cell: CellRequest,
    path: String,
) -> Result<u64, String> {
    let bytes = open
        .get(handle)?
        .cell_bytes(&database, &table, &cell)
        .await?;
    write_whole(&path, &bytes)?;
    Ok(bytes.len() as u64)
}

/// Writes bytes to a file. WHY a ".part" file first: a write cut in the middle (a full disk) must not leave half a
/// file that looks whole, and must not delete the file it was to replace
fn write_whole(path: &str, bytes: &[u8]) -> Result<(), String> {
    let part_path = format!("{path}.part");
    let written = fs::write(&part_path, bytes).and_then(|()| fs::rename(&part_path, path));
    written.map_err(|error| {
        let _ = fs::remove_file(&part_path);
        format!("The file could not be written: {error}")
    })
}

/// The whole value of a cell of bytes as an ArrayBuffer of the page, to be shown as a picture (the page knows a
/// picture by its first bytes)
#[tauri::command]
pub async fn cell_picture(
    open: State<'_, OpenConnections>,
    handle: u32,
    database: String,
    table: String,
    cell: CellRequest,
) -> Result<Response, String> {
    if cell.bytes_start.binary > PICTURE_LIMIT {
        return Err(format!(
            "The value has more than {} MB: it is not shown as a picture. Save it to a file.",
            PICTURE_LIMIT / MEGABYTE
        ));
    }
    let bytes = open
        .get(handle)?
        .cell_bytes(&database, &table, &cell)
        .await?;
    Ok(Response::new(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ozden_db_core::RowChange;

    fn file_cell(token: &str) -> CellEdit {
        CellEdit {
            column: "photo".to_string(),
            file: Some(token.to_string()),
            ..Default::default()
        }
    }

    #[test]
    fn a_save_gets_the_bytes_of_its_files_and_they_are_forgotten_after_it() {
        let files = ChosenFiles::default();
        let token = files.keep(vec![1, 2, 3]).unwrap();
        let mut edits = TableEdits {
            updates: vec![RowChange {
                key: vec![Some("1".to_string())],
                values: vec![file_cell(&token)],
                old: Vec::new(),
            }],
            inserts: vec![vec![file_cell("file-gone")]],
            ..TableEdits::default()
        };
        files.fill(&mut edits).unwrap();
        let bytes = edits.updates[0].values[0].bytes.clone().unwrap();
        assert_eq!(*bytes, vec![1, 2, 3]);
        assert!(
            edits.inserts[0][0].bytes.is_none(),
            "a token the app keeps no more"
        );
        files.forget(&mut edits);
        assert!(files.lock().unwrap().is_empty());
    }

    #[test]
    fn the_oldest_files_go_when_too_many_bytes_are_kept() {
        let files = ChosenFiles::default();
        let first = files.keep_within(vec![0; 50], 100).unwrap();
        files.keep_within(vec![0; 50], 100).unwrap();
        files.keep_within(vec![0; 10], 100).unwrap();
        let kept = files.lock().unwrap();
        assert_eq!(kept.len(), 2);
        assert!(kept.iter().all(|(token, _)| token != &first));
    }
}
