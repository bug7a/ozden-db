// Bismillah
//
// tabs.rs - Ozden DB v0.3
// THE OPEN TABS of each connection, in tabs.json of the folder of the settings (next to connections.json): the tables
// with their condition (and the widths a drag gave to their columns) and the SQL tabs with their text, so they come
// back when the connection is opened again. A
// text that may hold a password is never written (the rule of history.rs), nor a very long one. A tab another window
// (in a snap a second start is an app of its own) wrote since this one read the file is kept after the tabs of this one.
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
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::AppHandle;

const FILE_NAME: &str = "tabs.json";
const MAX_TABS: usize = 40;
// The bytes of the text of an SQL tab (a bigger one is a file, not a tab to bring back)
const MAX_TEXT_BYTES: usize = 200_000;

// The tabs of each connection as the window of this app last read or wrote them (the id of a connection -> its tabs).
// WHY: a tab of the file that is not among them was written there by another window since, and must not be lost when
// this window writes its list
static SEEN_TABS: Mutex<BTreeMap<String, Vec<SavedTab>>> = Mutex::new(BTreeMap::new());

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedTab {
    /// The id the page gave the tab at its first write, kept with it: two tabs of one text in two windows stay two tabs
    /// ("": a tab of a file of v0.4.5, which gets one at its next write)
    #[serde(default)]
    pub id: String,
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
    let saved = read_file(folder)?.remove(connection_id).unwrap_or_default();
    seen_tabs().insert(connection_id.to_string(), saved.tabs.clone());
    Ok(saved)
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
    let in_file = file.remove(&connection_id);
    let was_in_file = in_file.is_some();
    let written = {
        let seen = seen_tabs();
        let seen = seen.get(&connection_id).map_or(&[][..], Vec::as_slice);
        with_tabs_of_another_window(&kept, in_file.unwrap_or_default().tabs, seen)
    };
    let has_tabs = !written.tabs.is_empty();
    if has_tabs {
        file.insert(connection_id.clone(), written);
    }
    if has_tabs || was_in_file {
        write_file(folder, &file)?;
    }
    seen_tabs().insert(connection_id, kept.tabs);
    Ok(not_kept)
}

fn seen_tabs() -> MutexGuard<'static, BTreeMap<String, Vec<SavedTab>>> {
    SEEN_TABS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The tabs of this window, then the ones another window wrote into the file since this one saw it (a tab this window
/// does not have, also one with the same text, or another text of one of its tabs: both texts are kept)
fn with_tabs_of_another_window(
    kept: &SavedTabs,
    in_file: Vec<SavedTab>,
    seen: &[SavedTab],
) -> SavedTabs {
    let is_known = |tab: &SavedTab| {
        seen.iter()
            .chain(&kept.tabs)
            .any(|known| is_same_tab(tab, known))
    };
    let others: Vec<SavedTab> = in_file.into_iter().filter(|tab| !is_known(tab)).collect();
    SavedTabs {
        tabs: [kept.tabs.clone(), others].concat(),
        active: kept.active,
    }
}

/// The same tab with the same content, whatever the widths of its columns: a drag in one window does not make it a second
/// tab. WHY the id: a query pasted into a new tab of another window has the same text, and is another tab
fn is_same_tab(tab: &SavedTab, other: &SavedTab) -> bool {
    tab.id == other.id
        && tab.kind == other.kind
        && tab.database == other.database
        && tab.table == other.table
        && tab.filter == other.filter
        && tab.sql == other.sql
        && tab.is_link == other.is_link
}

/// A deleted connection leaves no tabs behind
pub fn forget_tabs(app: &AppHandle, connection_id: &str) -> Result<(), String> {
    let folder = settings_folder(app)?;
    let _lock = lock_file(&folder, FILE_NAME)?;
    let mut file = read_file(&folder)?;
    seen_tabs().remove(connection_id);
    if file.remove(connection_id).is_none() {
        return Ok(());
    }
    write_file(&folder, &file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::two_apps::{
        meet, new_folder, run_both, set_mark, this_app, wait_for_mark, FIRST,
    };

    // A connection both windows show, the text of its SQL tab, and the two texts the first window writes there
    const SHARED: &str = "c-of-two-windows";
    const OLD_TEXT: &str = "SELECT 0";
    const DRAFT: &str = "SELECT 123 AS draft";
    const NEWER_DRAFT: &str = "SELECT 124 AS draft";
    const WINDOW: &str = "tabs::tests::a_window_of_the_shared_connection";
    // A copy of the file before the last write of the first window
    const BEFORE_LAST: &str = "tabs-before-last.json";
    // The connection of two windows with one query each, one of them a copy of the other
    const COPIED: &str = "c-of-two-copies";
    const COPY_WINDOW: &str = "tabs::tests::a_window_with_a_copy_of_a_query";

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

    fn save(folder: &Path, tabs: Vec<SavedTab>) {
        let saved = SavedTabs { tabs, active: 0 };
        assert_eq!(save_tabs_in(folder, SHARED.into(), saved), Ok(Vec::new()));
    }

    /// Two windows (two apps) show one connection. The first writes a draft into its SQL tab, the second opens a table
    /// after it, then the first writes a newer draft
    #[test]
    fn a_window_keeps_the_tabs_another_window_wrote() {
        let folder = new_folder("ozden-db-two-windows");
        save(&folder, vec![query(OLD_TEXT)]);
        run_both(WINDOW, &folder);
        let before_last: TabsFile =
            serde_json::from_slice(&fs::read(folder.join(BEFORE_LAST)).unwrap()).unwrap();
        let first_closes_now = &before_last[SHARED].tabs;
        let products = table("products", "");
        for tab in [query(OLD_TEXT), products.clone(), query(DRAFT)] {
            assert!(
                first_closes_now.contains(&tab),
                "{tab:?} lost: {first_closes_now:?}"
            );
        }
        let last = read_file(&folder).unwrap().remove(SHARED).unwrap().tabs;
        assert_eq!(last, vec![query(NEWER_DRAFT), query(OLD_TEXT), products]);
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_tab_closed_here_stays_closed_and_a_table_is_not_doubled_by_its_widths() {
        let folder = new_folder("ozden-db-one-window");
        let id = "c-of-one-window";
        let write =
            |tabs: Vec<SavedTab>| save_tabs_in(&folder, id.into(), SavedTabs { tabs, active: 0 });
        let (customers, mut wider) = (table("customers", ""), table("customers", ""));
        wider.widths.insert("name".to_string(), 240);
        write(vec![query(OLD_TEXT), customers.clone()]).unwrap();
        load_tabs_in(&folder, id).unwrap();
        // (another window drags a column of the table)
        let mut file = read_file(&folder).unwrap();
        file.insert(
            id.to_string(),
            SavedTabs {
                tabs: vec![query(OLD_TEXT), wider],
                active: 0,
            },
        );
        write_file(&folder, &file).unwrap();
        write(vec![customers.clone()]).unwrap();
        assert_eq!(load_tabs_in(&folder, id).unwrap().tabs, vec![customers]);
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn the_tabs_of_a_file_without_ids_are_not_doubled_when_they_get_them() {
        let folder = new_folder("ozden-db-tabs-of-v045");
        let id = "c-of-v045";
        let older = r#"{ "c-of-v045": { "tabs": [{ "kind": "query", "sql": "SELECT 1" }, { "kind": "table", "database": "shop", "table": "orders" }], "active": 0 } }"#;
        fs::write(folder.join(FILE_NAME), older).unwrap();
        let read = load_tabs_in(&folder, id).unwrap().tabs;
        assert!(read.iter().all(|tab| tab.id.is_empty()));
        let with_ids = vec![with_id(read[0].clone(), "a"), with_id(read[1].clone(), "b")];
        let saved = SavedTabs {
            tabs: with_ids.clone(),
            active: 0,
        };
        save_tabs_in(&folder, id.into(), saved).unwrap();
        assert_eq!(load_tabs_in(&folder, id).unwrap().tabs, with_ids);
        fs::remove_dir_all(&folder).unwrap();
    }

    fn with_id(tab: SavedTab, id: &str) -> SavedTab {
        SavedTab {
            id: id.to_string(),
            ..tab
        }
    }

    /// Two windows (two apps) show one connection. The first writes a query, the second pastes it into an SQL tab of its
    /// own, the first opens a table, the second changes its copy; then both close (the first writes nothing more)
    #[test]
    fn a_copy_of_a_query_in_another_window_is_a_tab_of_its_own() {
        let folder = new_folder("ozden-db-two-copies");
        run_both(COPY_WINDOW, &folder);
        let last = read_file(&folder).unwrap().remove(COPIED).unwrap().tabs;
        let [first, copy, changed_copy, orders] = copy_window_tabs();
        assert!(first.sql == copy.sql && first.id != copy.id);
        assert_eq!(last, vec![changed_copy, first, orders]);
        fs::remove_dir_all(&folder).unwrap();
    }

    /// The tabs of a_copy_of_a_query_in_another_window_is_a_tab_of_its_own, with the ids their pages gave them
    fn copy_window_tabs() -> [SavedTab; 4] {
        let query_2025 = "SELECT * FROM orders WHERE year = 2025";
        [
            with_id(query(query_2025), "first-1"),
            with_id(query(query_2025), "second-1"),
            with_id(query("SELECT * FROM orders WHERE year = 2026"), "second-1"),
            with_id(table("orders", ""), "first-2"),
        ]
    }

    /// One of the two windows of a_copy_of_a_query_in_another_window_is_a_tab_of_its_own (alone it does nothing)
    #[test]
    fn a_window_with_a_copy_of_a_query() {
        let Some((folder, name)) = this_app() else {
            return;
        };
        let [first, copy, changed_copy, orders] = copy_window_tabs();
        let save = |tabs: Vec<SavedTab>| {
            let saved = SavedTabs { tabs, active: 0 };
            assert_eq!(save_tabs_in(&folder, COPIED.into(), saved), Ok(Vec::new()));
        };
        load_tabs_in(&folder, COPIED).unwrap();
        meet(&folder, &name, "opened");
        if name == FIRST {
            save(vec![first.clone()]);
            set_mark(&folder, "query written");
            wait_for_mark(&folder, "copy written");
            save(vec![first, orders]);
            set_mark(&folder, "table written");
            return;
        }
        wait_for_mark(&folder, "query written");
        save(vec![copy]);
        set_mark(&folder, "copy written");
        wait_for_mark(&folder, "table written");
        save(vec![changed_copy]);
    }

    /// One of the two windows of a_window_keeps_the_tabs_another_window_wrote (alone it does nothing)
    #[test]
    fn a_window_of_the_shared_connection() {
        let Some((folder, name)) = this_app() else {
            return;
        };
        let opened = load_tabs_in(&folder, SHARED).unwrap();
        meet(&folder, &name, "opened");
        if name == FIRST {
            save(&folder, vec![query(DRAFT)]);
            set_mark(&folder, "draft written");
            wait_for_mark(&folder, "table opened");
            fs::copy(folder.join(FILE_NAME), folder.join(BEFORE_LAST)).unwrap();
            save(&folder, vec![query(NEWER_DRAFT)]);
            return;
        }
        wait_for_mark(&folder, "draft written");
        save(&folder, [opened.tabs, vec![table("products", "")]].concat());
        set_mark(&folder, "table opened");
    }
}
