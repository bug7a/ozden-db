// Bismillah
//
// tabs.rs - Ozden DB v0.3
// THE OPEN TABS of each connection, in tabs.json of the folder of the settings (next to connections.json): the tables
// with their condition (and the widths a drag gave to their columns) and the SQL tabs with their text, so they come
// back when the connection is opened again. A
// text that may hold a password is never written (the rule of history.rs), nor a very long one.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::history::may_hold_password;
use crate::settings::{settings_folder, write_whole};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::sync::Mutex;
use tauri::AppHandle;

const FILE_NAME: &str = "tabs.json";
const MAX_TABS: usize = 40;
// The bytes of the text of an SQL tab (a bigger one is a file, not a tab to bring back)
const MAX_TEXT_BYTES: usize = 200_000;

// WHY a lock: the tabs of two connections may be written at once (one closes, the other opens)
static FILE_LOCK: Mutex<()> = Mutex::new(());

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedTab {
    /// "table" or "query"
    pub kind: String,
    /// The database of the table, or of the SQL tab ("": the default of the connection)
    #[serde(default)]
    pub database: String,
    #[serde(default)]
    pub table: String,
    /// The condition of a table ("": all its rows)
    #[serde(default)]
    pub filter: String,
    /// The text of an SQL tab
    #[serde(default)]
    pub sql: String,
    /// The tab of a link of a foreign key
    #[serde(default)]
    pub is_link: bool,
    /// The widths a drag gave to the columns of a table: the name of a column -> px
    #[serde(default)]
    pub widths: BTreeMap<String, u32>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedTabs {
    pub tabs: Vec<SavedTab>,
    /// The place of the tab that was shown
    #[serde(default)]
    pub active: usize,
}

/// The id of a connection -> its tabs
type TabsFile = BTreeMap<String, SavedTabs>;

// WHY nothing on an error: the tabs are a help, and a file that can not be read is written again
fn read_file(app: &AppHandle) -> TabsFile {
    let Ok(folder) = settings_folder(app) else {
        return TabsFile::new();
    };
    fs::read_to_string(folder.join(FILE_NAME))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn write_file(app: &AppHandle, file: &TabsFile) -> Result<(), String> {
    let folder = settings_folder(app)?;
    fs::create_dir_all(&folder).map_err(|error| format!("{}: {error}", folder.display()))?;
    let path = folder.join(FILE_NAME);
    let text = serde_json::to_string_pretty(file).map_err(|error| error.to_string())?;
    write_whole(&path, text.as_bytes()).map_err(|error| format!("{}: {error}", path.display()))
}

fn is_kept(tab: &SavedTab) -> bool {
    match tab.kind.as_str() {
        "table" => !tab.table.is_empty() && !may_hold_password(&tab.filter),
        "query" => tab.sql.len() <= MAX_TEXT_BYTES && !may_hold_password(&tab.sql),
        _ => false,
    }
}

/// The tabs that are written: a tab with a text that may hold a password goes, and the shown one is still the shown one
fn kept_tabs(saved: SavedTabs) -> SavedTabs {
    let mut active = 0;
    let mut tabs = Vec::new();
    for (place, tab) in saved.tabs.into_iter().enumerate() {
        if tabs.len() == MAX_TABS || !is_kept(&tab) {
            continue;
        }
        if place == saved.active {
            active = tabs.len();
        }
        tabs.push(tab);
    }
    SavedTabs { tabs, active }
}

/// The tabs of a connection as they were when it was closed (none: the first time)
#[tauri::command]
pub fn load_tabs(app: AppHandle, connection_id: String) -> Result<SavedTabs, String> {
    let _lock = FILE_LOCK
        .lock()
        .map_err(|_| "The tabs are locked.".to_string())?;
    Ok(read_file(&app).remove(&connection_id).unwrap_or_default())
}

#[tauri::command]
pub fn save_tabs(app: AppHandle, connection_id: String, saved: SavedTabs) -> Result<(), String> {
    let _lock = FILE_LOCK
        .lock()
        .map_err(|_| "The tabs are locked.".to_string())?;
    let mut file = read_file(&app);
    let kept = kept_tabs(saved);
    if kept.tabs.is_empty() {
        if file.remove(&connection_id).is_none() {
            return Ok(());
        }
    } else {
        file.insert(connection_id, kept);
    }
    write_file(&app, &file)
}

/// A deleted connection leaves no tabs behind
pub fn forget_tabs(app: &AppHandle, connection_id: &str) -> Result<(), String> {
    let _lock = FILE_LOCK
        .lock()
        .map_err(|_| "The tabs are locked.".to_string())?;
    let mut file = read_file(app);
    if file.remove(connection_id).is_none() {
        return Ok(());
    }
    write_file(app, &file)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn query(sql: &str) -> SavedTab {
        SavedTab {
            kind: "query".to_string(),
            sql: sql.to_string(),
            ..SavedTab::default()
        }
    }

    fn table(name: &str, filter: &str) -> SavedTab {
        SavedTab {
            kind: "table".to_string(),
            database: "shop".to_string(),
            table: name.to_string(),
            filter: filter.to_string(),
            ..SavedTab::default()
        }
    }

    #[test]
    fn a_tab_that_may_hold_a_password_is_not_written() {
        let saved = SavedTabs {
            tabs: vec![
                table("customers", "city = 'İzmir'"),
                query("CREATE USER 'a' IDENTIFIED BY 'secret'"),
                table("users", "password = 'x'"),
                query("SELECT 1"),
                query(&"x".repeat(MAX_TEXT_BYTES + 1)),
                SavedTab {
                    kind: "other".to_string(),
                    ..SavedTab::default()
                },
            ],
            active: 3,
        };
        let kept = kept_tabs(saved);
        assert_eq!(
            kept.tabs,
            vec![table("customers", "city = 'İzmir'"), query("SELECT 1")]
        );
        assert_eq!(kept.active, 1, "the shown tab is still the shown one");
        let first = kept_tabs(SavedTabs {
            tabs: vec![query("SET PASSWORD = 'x'"), query("SELECT 2")],
            active: 0,
        });
        assert_eq!((first.tabs.len(), first.active), (1, 0));
    }

    #[test]
    fn the_widths_of_the_columns_are_kept_and_an_older_file_without_them_is_read() {
        let older = r#"{ "tabs": [{ "kind": "table", "database": "shop", "table": "customers", "filter": "" }], "active": 0 }"#;
        let read: SavedTabs = serde_json::from_str(older).expect("a file of v0.3");
        assert!(read.tabs[0].widths.is_empty());
        let mut tab = table("customers", "");
        tab.widths.insert("name".to_string(), 240);
        let kept = kept_tabs(SavedTabs {
            tabs: vec![tab.clone()],
            active: 0,
        });
        let text = serde_json::to_string(&kept).expect("written");
        let again: SavedTabs = serde_json::from_str(&text).expect("read again");
        assert_eq!(again.tabs, vec![tab]);
        assert!(text.contains(r#""widths":{"name":240}"#), "{text}");
    }
}
