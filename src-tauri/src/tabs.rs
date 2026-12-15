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
use crate::settings::{lock_file, settings_folder, write_whole};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::AppHandle;

const FILE_NAME: &str = "tabs.json";
const MAX_TABS: usize = 40;
// The bytes of the text of an SQL tab (a bigger one is a file, not a tab to bring back)
const MAX_TEXT_BYTES: usize = 200_000;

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

/// An SQL tab whose text is not written: its place in the tabs the page gave, and why ("password", "long", "many")
#[derive(Debug, PartialEq, Serialize)]
pub struct TextNotKept {
    pub place: usize,
    pub reason: &'static str,
}

/// The id of a connection -> its tabs
type TabsFile = BTreeMap<String, SavedTabs>;

fn read_file(folder: &Path) -> Result<TabsFile, String> {
    read_tabs(&folder.join(FILE_NAME))
}

/// The tabs of every connection. WHY an error is not "no tabs": the next write would put the tabs of one connection in
/// the place of them all (on Windows another program may hold the file for a moment). A file with a text nobody can read
/// is put aside under another name, and a new one begins
fn read_tabs(path: &Path) -> Result<TabsFile, String> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(TabsFile::new()),
        Err(error) => return Err(format!("{}: {error}", path.display())),
    };
    if let Ok(file) = serde_json::from_slice(&bytes) {
        return Ok(file);
    }
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs());
    let aside = path.with_file_name(format!("tabs-not-read-{seconds}.json"));
    fs::rename(path, &aside).map_err(|error| format!("{}: {error}", path.display()))?;
    Ok(TabsFile::new())
}

fn write_file(folder: &Path, file: &TabsFile) -> Result<(), String> {
    fs::create_dir_all(folder).map_err(|error| format!("{}: {error}", folder.display()))?;
    let path = folder.join(FILE_NAME);
    let text = serde_json::to_string_pretty(file).map_err(|error| error.to_string())?;
    write_whole(&path, text.as_bytes()).map_err(|error| format!("{}: {error}", path.display()))
}

/// Why a tab is not written (None: it is)
fn why_not_kept(tab: &SavedTab) -> Option<&'static str> {
    let text = match tab.kind.as_str() {
        "table" if tab.table.is_empty() => return Some("other"),
        "table" => &tab.filter,
        "query" => &tab.sql,
        _ => return Some("other"),
    };
    if may_hold_password(text) {
        return Some("password");
    }
    (text.len() > MAX_TEXT_BYTES).then_some("long")
}

/// The tabs that are written: a tab with a text that may hold a password goes, and the shown one is still the shown one.
/// With them each SQL tab whose text goes: the page says it before the text is gone
fn kept_tabs(saved: SavedTabs) -> (SavedTabs, Vec<TextNotKept>) {
    let mut active = 0;
    let mut tabs = Vec::new();
    let mut not_kept = Vec::new();
    for (place, tab) in saved.tabs.into_iter().enumerate() {
        let is_full = tabs.len() == MAX_TABS;
        if let Some(reason) = why_not_kept(&tab).or(is_full.then_some("many")) {
            if tab.kind == "query" && !tab.sql.trim().is_empty() {
                not_kept.push(TextNotKept { place, reason });
            }
            continue;
        }
        if place == saved.active {
            active = tabs.len();
        }
        tabs.push(tab);
    }
    (SavedTabs { tabs, active }, not_kept)
}

/// The tabs of a connection as they were when it was closed (none: the first time)
#[tauri::command]
pub fn load_tabs(app: AppHandle, connection_id: String) -> Result<SavedTabs, String> {
    load_tabs_in(&settings_folder(&app)?, &connection_id)
}

fn load_tabs_in(folder: &Path, connection_id: &str) -> Result<SavedTabs, String> {
    let _lock = lock_file(folder, FILE_NAME)?;
    Ok(read_file(folder)?.remove(connection_id).unwrap_or_default())
}

/// The answer: the SQL tabs whose text is not written
#[tauri::command]
pub fn save_tabs(
    app: AppHandle,
    connection_id: String,
    saved: SavedTabs,
) -> Result<Vec<TextNotKept>, String> {
    save_tabs_in(&settings_folder(&app)?, connection_id, saved)
}

pub(crate) fn save_tabs_in(
    folder: &Path,
    connection_id: String,
    saved: SavedTabs,
) -> Result<Vec<TextNotKept>, String> {
    let _lock = lock_file(folder, FILE_NAME)?;
    let mut file = read_file(folder)?;
    let (kept, not_kept) = kept_tabs(saved);
    if kept.tabs.is_empty() {
        if file.remove(&connection_id).is_none() {
            return Ok(not_kept);
        }
    } else {
        file.insert(connection_id, kept);
    }
    write_file(folder, &file)?;
    Ok(not_kept)
}

/// A deleted connection leaves no tabs behind
pub fn forget_tabs(app: &AppHandle, connection_id: &str) -> Result<(), String> {
    let folder = settings_folder(app)?;
    let _lock = lock_file(&folder, FILE_NAME)?;
    let mut file = read_file(&folder)?;
    if file.remove(connection_id).is_none() {
        return Ok(());
    }
    write_file(&folder, &file)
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

    fn text_not_kept(place: usize, reason: &'static str) -> TextNotKept {
        TextNotKept { place, reason }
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
        let (kept, not_kept) = kept_tabs(saved);
        assert_eq!(
            not_kept,
            [text_not_kept(1, "password"), text_not_kept(4, "long")],
            "said before they are gone"
        );
        assert_eq!(
            kept.tabs,
            vec![table("customers", "city = 'İzmir'"), query("SELECT 1")]
        );
        assert_eq!(kept.active, 1, "the shown tab is still the shown one");
        let (first, _) = kept_tabs(SavedTabs {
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
        let (kept, _) = kept_tabs(SavedTabs {
            tabs: vec![tab.clone()],
            active: 0,
        });
        let text = serde_json::to_string(&kept).expect("written");
        let again: SavedTabs = serde_json::from_str(&text).expect("read again");
        assert_eq!(again.tabs, vec![tab]);
        assert!(text.contains(r#""widths":{"name":240}"#), "{text}");
    }

    #[test]
    fn more_tabs_than_are_kept_are_said() {
        let tabs = (0..MAX_TABS + 2).map(|number| query(&format!("SELECT {number}")));
        let (kept, not_kept) = kept_tabs(SavedTabs {
            tabs: tabs.chain([query("  ")]).collect(),
            active: 0,
        });
        assert_eq!(kept.tabs.len(), MAX_TABS);
        let after_the_last = [MAX_TABS, MAX_TABS + 1].map(|place| text_not_kept(place, "many"));
        assert_eq!(not_kept, after_the_last);
    }

    #[test]
    fn a_file_that_can_not_be_read_is_not_written_over() {
        let folder = std::env::temp_dir().join(format!("ozden-db-tabs-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join(FILE_NAME);
        assert_eq!(read_tabs(&path), Ok(TabsFile::new()), "the first time");
        // (a folder of that name: there, and not read)
        fs::create_dir(&path).unwrap();
        assert!(read_tabs(&path).is_err());
        fs::remove_dir(&path).unwrap();

        fs::write(&path, "{ \"shop\": { \"tabs\": [ { \"sql\": \"SELECT 1").unwrap();
        assert_eq!(read_tabs(&path), Ok(TabsFile::new()));
        let aside: Vec<_> = fs::read_dir(&folder).unwrap().flatten().collect();
        assert_eq!(aside.len(), 1);
        let text = fs::read_to_string(aside[0].path()).unwrap();
        assert!(text.contains("SELECT 1") && !path.exists());
        fs::remove_dir_all(&folder).unwrap();
    }
}
