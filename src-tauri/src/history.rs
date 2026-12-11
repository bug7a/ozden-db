// Bismillah
//
// history.rs - Ozden DB v0.3
// THE QUERY HISTORY: the queries the person ran, the newest first, in history.json of the folder of the settings
// (next to connections.json; OZDEN_DB_CONFIG_DIR moves both). A query that may hold a password (CREATE USER ...
// IDENTIFIED BY, SET PASSWORD) is never written: passwords stay out of files.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::settings::{settings_folder, write_whole};
use serde::{Deserialize, Serialize};
use std::fs;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::AppHandle;

const FILE_NAME: &str = "history.json";
// The queries kept for all the connections together (the oldest go)
const MAX_ITEMS: usize = 300;
// WHY whole words of SQL: the password of "IDENTIFIED BY 'x'" and "PASSWORD = 'x'"; a column named password_hash is
// skipped too, which loses a line of history and never a password
const SECRET_WORDS: &[&str] = &["identified", "password"];

// WHY a lock: two tabs that end their runs at once would read the file, and the second would write over the first
static FILE_LOCK: Mutex<()> = Mutex::new(());

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryItem {
    pub connection_id: String,
    /// The database the query ran in ("": the default of the connection)
    pub database: String,
    pub sql: String,
    /// When it ran: milliseconds since 1970
    pub ran_at: u64,
}

fn read_items(app: &AppHandle) -> Result<Vec<HistoryItem>, String> {
    let path = settings_folder(app)?.join(FILE_NAME);
    if !path.exists() {
        return Ok(Vec::new());
    }
    let text = fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    serde_json::from_str(&text).map_err(|error| format!("{}: {error}", path.display()))
}

fn write_items(app: &AppHandle, items: &[HistoryItem]) -> Result<(), String> {
    let folder = settings_folder(app)?;
    fs::create_dir_all(&folder).map_err(|error| format!("{}: {error}", folder.display()))?;
    let path = folder.join(FILE_NAME);
    let text = serde_json::to_string_pretty(items).map_err(|error| error.to_string())?;
    write_whole(&path, text.as_bytes()).map_err(|error| format!("{}: {error}", path.display()))
}

pub fn may_hold_password(sql: &str) -> bool {
    let lower = sql.to_lowercase();
    SECRET_WORDS.iter().any(|word| lower.contains(word))
}

fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|time| time.as_millis() as u64)
        .unwrap_or_default()
}

/// The queries of a connection, the newest first
#[tauri::command]
pub fn list_history(app: AppHandle, connection_id: String) -> Result<Vec<HistoryItem>, String> {
    let _lock = FILE_LOCK
        .lock()
        .map_err(|_| "The history is locked.".to_string())?;
    let mut items = read_items(&app)?;
    items.retain(|item| item.connection_id == connection_id);
    Ok(items)
}

/// Puts a query at the top (a query run again moves up). false: it is not kept (empty, or it may hold a password)
#[tauri::command]
pub fn add_history(
    app: AppHandle,
    connection_id: String,
    database: String,
    sql: String,
) -> Result<bool, String> {
    let sql = sql.trim().to_string();
    if sql.is_empty() || may_hold_password(&sql) {
        return Ok(false);
    }
    let _lock = FILE_LOCK
        .lock()
        .map_err(|_| "The history is locked.".to_string())?;
    let mut items = read_items(&app)?;
    items.retain(|item| {
        !(item.connection_id == connection_id && item.database == database && item.sql == sql)
    });
    items.insert(
        0,
        HistoryItem {
            connection_id,
            database,
            sql,
            ran_at: now_millis(),
        },
    );
    items.truncate(MAX_ITEMS);
    write_items(&app, &items)?;
    Ok(true)
}

/// Forgets the queries of a connection (the menu of the history; a deleted connection)
#[tauri::command]
pub fn clear_history(app: AppHandle, connection_id: String) -> Result<(), String> {
    let _lock = FILE_LOCK
        .lock()
        .map_err(|_| "The history is locked.".to_string())?;
    let mut items = read_items(&app)?;
    let count = items.len();
    items.retain(|item| item.connection_id != connection_id);
    if items.len() == count {
        return Ok(());
    }
    write_items(&app, &items)
}

#[cfg(test)]
mod tests {
    use super::may_hold_password;

    #[test]
    fn a_query_with_a_password_is_not_kept() {
        assert!(may_hold_password(
            "CREATE USER 'a'@'%' IDENTIFIED BY 'secret'"
        ));
        assert!(may_hold_password("SET PASSWORD FOR 'a' = 'secret'"));
        assert!(!may_hold_password(
            "SELECT city, COUNT(*) FROM customers GROUP BY city"
        ));
    }
}
