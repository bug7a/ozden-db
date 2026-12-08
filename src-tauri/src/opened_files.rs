// Bismillah
//
// opened_files.rs - Ozden DB v0.4
// FILES OPENED FROM THE SYSTEM: a SQLite file the person double-clicks, or opens with "Open With" > Ozden DB. macOS
// sends its path as an event of the app (RunEvent::Opened); Windows and Linux start the program with it (a second
// start gives it to the first one: tauri-plugin-single-instance). The paths wait here until the page takes them: at
// its start, and when the event "files-opened" tells it one came.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
//
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use std::path::Path;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, RunEvent, State};

/// The event that tells the page a file came while it runs (it then calls take_opened_files)
const OPENED_EVENT: &str = "files-opened";
const MAIN_WINDOW: &str = "main";

/// The paths of the files opened from the system that the page has not taken yet (main.rs gives it to .manage())
#[derive(Default)]
pub struct OpenedFiles {
    paths: Mutex<Vec<String>>,
}

impl OpenedFiles {
    /// The files of the arguments the program was started with (Windows, Linux)
    pub fn from_args() -> Self {
        let folder = std::env::current_dir().unwrap_or_default();
        Self {
            paths: Mutex::new(files_of(std::env::args().skip(1), &folder)),
        }
    }

    fn add(&self, paths: Vec<String>) {
        if let Ok(mut kept) = self.paths.lock() {
            kept.extend(paths);
        }
    }
}

/// The arguments that are files, as whole paths (a relative one from folder). WHY not "-...": an option of a
/// launcher, never a file the person opened
pub fn files_of(args: impl IntoIterator<Item = String>, folder: &Path) -> Vec<String> {
    args.into_iter()
        .filter(|arg| !arg.starts_with('-'))
        .map(|arg| folder.join(arg))
        .filter(|path| path.is_file())
        .map(|path| path.to_string_lossy().into_owned())
        .collect()
}

/// Files that came while the app runs: kept for the page, which is told; the window comes to the front
pub fn arrive(app: &AppHandle, paths: Vec<String>) {
    if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
    if paths.is_empty() {
        return;
    }
    app.state::<OpenedFiles>().add(paths);
    let _ = app.emit_to(MAIN_WINDOW, OPENED_EVENT, ());
}

/// A second start of the program (Windows, Linux): its files go to the app that runs, which comes to the front
// WHY allowed: the window check does not add the plugin (an installed app of the same identifier would take its start)
#[cfg_attr(feature = "window-check", allow(dead_code))]
pub fn on_second_start(app: &AppHandle, args: Vec<String>, folder: String) {
    arrive(app, files_of(args.into_iter().skip(1), Path::new(&folder)));
}

/// The events of the running app: macOS sends the files opened from Finder as one
pub fn on_run_event(app: &AppHandle, event: RunEvent) {
    #[cfg(target_os = "macos")]
    if let RunEvent::Opened { urls } = event {
        let paths = urls
            .iter()
            .filter_map(|url| url.to_file_path().ok())
            .map(|path| path.to_string_lossy().into_owned())
            .collect();
        arrive(app, paths);
    }
    #[cfg(not(target_os = "macos"))]
    let _ = (app, event);
}

/// The files opened from the system since the page asked last, the oldest first
#[tauri::command]
pub fn take_opened_files(opened: State<'_, OpenedFiles>) -> Vec<String> {
    opened
        .paths
        .lock()
        .map(|mut paths| std::mem::take(&mut *paths))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_arguments_that_are_files_are_opened() {
        let folder = std::env::temp_dir().join("ozden-db-opened-files-test");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("shop.sqlite"), b"").unwrap();
        let args = ["--flag", "shop.sqlite", "missing.db", "."].map(str::to_string);
        let found = files_of(args, &folder);
        assert_eq!(
            found,
            vec![folder.join("shop.sqlite").to_string_lossy().into_owned()]
        );
        let whole = folder.join("shop.sqlite").to_string_lossy().into_owned();
        assert_eq!(
            files_of([whole.clone()], Path::new("/elsewhere")),
            vec![whole]
        );
    }
}
