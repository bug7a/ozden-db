// Bismillah
//
// settings.rs - Ozden DB v0.3
// THE SAVED CONNECTIONS: a JSON file in the folder of the settings of the app (connections.json), and the passwords
// in the store of the system (the Keychain of macOS, the Credential Manager of Windows, the Secret Service of Linux),
// never in the file: the password of the database under the id of the connection, the secret of its SSH server (a
// password or the passphrase of a key file; none with the SSH agent) under "<id>:ssh". A connection without kept
// passwords asks them each time it opens. known_hosts: the keys of the SSH servers the person accepted.
// OZDEN_DB_CONFIG_DIR=<folder> puts the file elsewhere (the window check uses a folder of its own).
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use ozden_db_core::{ConnectionSettings, SshSettings, KINDS};
use serde::{Deserialize, Serialize};
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager};

const FILE_NAME: &str = "connections.json";
const KNOWN_HOSTS_NAME: &str = "known_hosts";
// The end of the name of the SSH secret of a connection in the store of the system
const SSH_SECRET_SUFFIX: &str = ":ssh";
// The name of the passwords of the app in the store of the system
const KEYCHAIN_SERVICE: &str = "io.github.bug7a.ozden-db";

// WHY a lock: two connections saved at once would both read the list, and the second would write over the first
static FILE_LOCK: Mutex<()> = Mutex::new(());
// The number of the last part file (create_part_file), and how many names it tries that other files have
static LAST_PART: AtomicU32 = AtomicU32::new(0);
const PART_TRIES: u32 = 100;

/// A connection in the list of the app
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedConnection {
    /// "": a new one (save_connection gives it an id)
    #[serde(default)]
    pub id: String,
    pub name: String,
    #[serde(flatten)]
    pub settings: ConnectionSettings,
    /// Its password is in the store of the system
    #[serde(default)]
    pub keep_password: bool,
}

pub fn settings_folder(app: &AppHandle) -> Result<PathBuf, String> {
    if let Ok(folder) = std::env::var("OZDEN_DB_CONFIG_DIR") {
        return Ok(PathBuf::from(folder));
    }
    app.path()
        .app_config_dir()
        .map_err(|error| format!("The folder of the settings is not found: {error}"))
}

/// The folder of the files the app makes itself (the sample database); OZDEN_DB_CONFIG_DIR too, so a check never
/// writes into the folders of the person
pub fn data_folder(app: &AppHandle) -> Result<PathBuf, String> {
    if let Ok(folder) = std::env::var("OZDEN_DB_CONFIG_DIR") {
        return Ok(PathBuf::from(folder));
    }
    app.path()
        .app_data_dir()
        .map_err(|error| format!("The folder of the data of the app is not found: {error}"))
}

/// The keys of the SSH servers the person accepted in the app (the format of ~/.ssh/known_hosts, which is only read)
pub fn known_hosts_file(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(settings_folder(app)?.join(KNOWN_HOSTS_NAME))
}

fn ssh_entry_name(id: &str) -> String {
    format!("{id}{SSH_SECRET_SUFFIX}")
}

fn read_list(app: &AppHandle) -> Result<Vec<SavedConnection>, String> {
    let path = settings_folder(app)?.join(FILE_NAME);
    if !path.exists() {
        return Ok(Vec::new());
    }
    let text = fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    serde_json::from_str(&text).map_err(|error| format!("{}: {error}", path.display()))
}

fn write_list(app: &AppHandle, list: &[SavedConnection]) -> Result<(), String> {
    let folder = settings_folder(app)?;
    fs::create_dir_all(&folder).map_err(|error| format!("{}: {error}", folder.display()))?;
    let path = folder.join(FILE_NAME);
    let text = serde_json::to_string_pretty(list).map_err(|error| error.to_string())?;
    write_whole(&path, text.as_bytes()).map_err(|error| format!("{}: {error}", path.display()))
}

/// Writes bytes to a file, all or nothing. WHY a ".part" file first: a write cut in the middle (a full disk) must not
/// leave half a file that looks whole, and must not delete the file it was to replace
pub fn write_whole(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let (part, mut file) = create_part_file(path)?;
    let written = file.write_all(bytes);
    drop(file);
    let moved = written.and_then(|()| fs::rename(&part, path));
    if moved.is_err() {
        let _ = fs::remove_file(&part);
    }
    moved
}

/// A new file next to path, written before it takes the place of path: "rows.csv.4512-3.part". WHY a name of its own,
/// made only when no file has it: a file of the name "rows.csv.part" may be another's (Firefox downloads into one),
/// and two writes of one file at once (two exports) must not write into the same file
pub fn create_part_file(path: &Path) -> std::io::Result<(PathBuf, File)> {
    let mut tries = 0;
    loop {
        let number = LAST_PART.fetch_add(1, Ordering::Relaxed);
        let mut name = path.as_os_str().to_owned();
        name.push(format!(".{}-{number}.part", std::process::id()));
        let part = PathBuf::from(name);
        match OpenOptions::new().write(true).create_new(true).open(&part) {
            Ok(file) => return Ok((part, file)),
            Err(error) if error.kind() == ErrorKind::AlreadyExists && tries < PART_TRIES => {
                tries += 1;
            }
            Err(error) => return Err(error),
        }
    }
}

/// Reads the list, changes it and writes it again
fn change_list(
    app: &AppHandle,
    change: impl FnOnce(&mut Vec<SavedConnection>),
) -> Result<(), String> {
    let _lock = FILE_LOCK
        .lock()
        .map_err(|_| "The connections are locked.".to_string())?;
    let mut list = read_list(app)?;
    change(&mut list);
    write_list(app, &list)
}

/// true: the passwords of the connection are in the store of the system
fn keeps_password(app: &AppHandle, id: &str) -> Result<bool, String> {
    let list = read_list(app)?;
    Ok(list
        .iter()
        .any(|connection| connection.id == id && connection.keep_password))
}

fn new_id() -> String {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|time| time.as_millis())
        .unwrap_or_default();
    format!("c{millis}")
}

/// Runs work on the entry of id in the store of the system, in a thread of its own
// WHY a thread: on Linux the store is the Secret Service, reached through zbus, which blocks on a tokio runtime of its
// own; on a thread of the runtime of Tauri (an async command) that panics ("Cannot start a runtime from within a
// runtime") and the command never answers
fn in_keychain<T: Send>(
    id: &str,
    work: impl FnOnce(keyring::Entry) -> keyring::Result<T> + Send,
) -> Result<keyring::Result<T>, String> {
    std::thread::scope(|scope| {
        let thread = scope.spawn(|| keyring::Entry::new(KEYCHAIN_SERVICE, id).and_then(work));
        thread
            .join()
            .map_err(|_| "The password store stopped.".to_string())
    })
}

fn store_error(error: keyring::Error) -> String {
    format!("The password store: {error}")
}

/// The kept password of a connection (None: it has none)
pub fn kept_password(id: &str) -> Result<Option<String>, String> {
    match in_keychain(id, |entry| entry.get_password())? {
        Ok(password) => Ok(Some(password)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(error) => Err(store_error(error)),
    }
}

fn keep_password(id: &str, password: &str) -> Result<(), String> {
    in_keychain(id, |entry| entry.set_password(password))?.map_err(store_error)
}

fn forget_password(id: &str) -> Result<(), String> {
    match in_keychain(id, |entry| entry.delete_credential())? {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(error) => Err(store_error(error)),
    }
}

pub fn find_connection(app: &AppHandle, id: &str) -> Result<SavedConnection, String> {
    read_list(app)?
        .into_iter()
        .find(|connection| connection.id == id)
        .ok_or_else(|| "The connection is not in the list any more.".to_string())
}

fn check_connection(connection: &SavedConnection) -> Result<(), String> {
    if connection.name.trim().is_empty() {
        return Err("A connection needs a name.".to_string());
    }
    if connection.settings.uses_file() {
        if connection.settings.file.trim().is_empty() {
            return Err("A connection needs the file of its database.".to_string());
        }
    } else if connection.settings.host.trim().is_empty() {
        return Err("A connection needs a host.".to_string());
    }
    if !KINDS.contains(&connection.settings.kind.as_str()) {
        return Err(format!(
            "Ozden DB can not open a \"{}\" database yet.",
            connection.settings.kind
        ));
    }
    Ok(())
}

#[tauri::command]
pub fn list_connections(app: AppHandle) -> Result<Vec<SavedConnection>, String> {
    read_list(&app)
}

/// The kept SSH secret of a connection (None: it has none)
pub fn kept_ssh_secret(id: &str) -> Result<Option<String>, String> {
    kept_password(&ssh_entry_name(id))
}

/// Adds or changes a connection. password, ssh_secret: None keeps a kept one as it is (an edit without a new one).
// WHY async: the store of the system may wait for the person (macOS asks to allow the app)
#[tauri::command(async)]
pub fn save_connection(
    app: AppHandle,
    connection: SavedConnection,
    password: Option<String>,
    ssh_secret: Option<String>,
) -> Result<SavedConnection, String> {
    check_connection(&connection)?;
    let mut saved = connection;
    if saved.id.is_empty() {
        saved.id = new_id();
    }
    // WHY: a file has no password and no SSH server to keep
    if saved.settings.uses_file() {
        saved.keep_password = false;
        saved.settings.ssh = None;
    }
    let had_kept = keeps_password(&app, &saved.id)?;
    change_secrets(&saved, had_kept, password, ssh_secret)?;
    change_list(&app, |list| {
        match list.iter_mut().find(|connection| connection.id == saved.id) {
            Some(old) => *old = saved.clone(),
            None => list.push(saved.clone()),
        }
    })?;
    Ok(saved)
}

/// Puts the secrets of a saved connection into the store of the system, or takes them out of it. had_kept: they were
/// kept before this change.
// WHY the store is not asked when nothing is or was kept: a Linux without a Secret Service has none, and not even a
// SQLite file could be opened there
fn change_secrets(
    saved: &SavedConnection,
    had_kept: bool,
    password: Option<String>,
    ssh_secret: Option<String>,
) -> Result<(), String> {
    if !saved.keep_password {
        return forget_secrets(&saved.id, had_kept);
    }
    let ssh_name = ssh_entry_name(&saved.id);
    // WHY: no SSH server, or the SSH agent, has no secret to keep (a key file chosen before may have kept one)
    let has_ssh_secret = saved
        .settings
        .ssh
        .as_ref()
        .is_some_and(SshSettings::needs_secret);
    if had_kept && !has_ssh_secret {
        forget_password(&ssh_name)?;
    }
    if let Some(password) = &password {
        keep_password(&saved.id, password)?;
    }
    if let (true, Some(secret)) = (has_ssh_secret, &ssh_secret) {
        keep_password(&ssh_name, secret)?;
    }
    Ok(())
}

/// Takes the secrets of a connection out of the store, when they were kept there
fn forget_secrets(id: &str, had_kept: bool) -> Result<(), String> {
    if !had_kept {
        return Ok(());
    }
    let ssh_secret = forget_password(&ssh_entry_name(id));
    forget_password(id).and(ssh_secret)
}

#[tauri::command(async)]
pub fn delete_connection(app: AppHandle, id: String) -> Result<(), String> {
    let had_kept = keeps_password(&app, &id)?;
    change_list(&app, |list| list.retain(|connection| connection.id != id))?;
    // WHY each one, and the error after them: a history that can not be read must not leave the passwords behind
    let secrets = forget_secrets(&id, had_kept);
    let tabs = crate::tabs::forget_tabs(&app, &id);
    let history = crate::history::clear_history(app, id);
    secrets.and(tabs).and(history)
}

#[cfg(test)]
mod tests {
    use super::*;
    use keyring::credential::{Credential, CredentialBuilderApi};

    /// A computer without a store of passwords (Linux with no Secret Service running)
    struct NoStore;

    impl CredentialBuilderApi for NoStore {
        fn build(&self, _: Option<&str>, _: &str, _: &str) -> keyring::Result<Box<Credential>> {
            Err(keyring::Error::NoStorageAccess("no store runs".into()))
        }

        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
    }

    fn connection(kind: &str, keep_password: bool) -> SavedConnection {
        let text = format!(
            r#"{{ "id": "c1", "name": "shop", "kind": "{kind}", "host": "127.0.0.1", "port": 3307, "user": "root",
                 "file": "/tmp/shop.sqlite", "database": "", "useTls": false, "keepPassword": {keep_password} }}"#
        );
        serde_json::from_str(&text).expect("a connection")
    }

    #[test]
    fn a_connection_that_keeps_no_password_needs_no_store() {
        keyring::set_default_credential_builder(Box::new(NoStore));
        assert_eq!(
            change_secrets(&connection("sqlite", false), false, None, None),
            Ok(())
        );
        assert_eq!(
            change_secrets(&connection("mysql", false), false, None, None),
            Ok(())
        );
        // a password to keep, or a kept one to take out, needs the store: the person is told
        let secret = Some("secret".to_string());
        assert!(change_secrets(&connection("mysql", true), false, secret, None).is_err());
        assert!(change_secrets(&connection("mysql", false), true, None, None).is_err());
    }

    #[test]
    #[cfg(unix)]
    fn a_write_that_fails_leaves_the_file_it_was_to_replace() {
        use std::os::unix::fs::PermissionsExt;
        let folder = std::env::temp_dir().join("ozden-db-write-whole-test");
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        let file = folder.join(FILE_NAME);
        write_whole(&file, b"[1]").unwrap();
        write_whole(&file, b"[1, 2]").unwrap();
        // a folder no file can be made in: the new file can not be written
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o555)).unwrap();
        let failed = write_whole(&file, b"[1, 2, 3]");
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(failed.is_err());
        assert_eq!(fs::read(&file).unwrap(), b"[1, 2]");
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_write_leaves_a_file_of_another_and_no_part_of_its_own() {
        let folder = std::env::temp_dir().join("ozden-db-part-file-test");
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        let file = folder.join("rows.csv");
        let download = folder.join("rows.csv.part");
        fs::write(&download, b"a download of the browser").unwrap();
        write_whole(&file, b"id\n1\n").unwrap();
        assert_eq!(fs::read(&download).unwrap(), b"a download of the browser");
        // two writes of one file at once: each has its own part file
        let (first, _) = create_part_file(&file).unwrap();
        let (second, _) = create_part_file(&file).unwrap();
        assert_ne!(first, second);
        fs::remove_file(first).unwrap();
        fs::remove_file(second).unwrap();
        let names: Vec<String> = fs::read_dir(&folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().to_string())
            .collect();
        assert_eq!(names.len(), 2, "{names:?}");
        fs::remove_dir_all(&folder).unwrap();
    }
}
