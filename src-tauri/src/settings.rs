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
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager};

const FILE_NAME: &str = "connections.json";
const KNOWN_HOSTS_NAME: &str = "known_hosts";
// The end of the name of the SSH secret of a connection in the store of the system
const SSH_SECRET_SUFFIX: &str = ":ssh";
// The name of the passwords of the app in the store of the system
const KEYCHAIN_SERVICE: &str = "io.github.bug7a.ozden-db";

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
    fs::write(&path, text).map_err(|error| format!("{}: {error}", path.display()))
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
    let mut list = read_list(&app)?;
    let mut saved = connection;
    if saved.id.is_empty() {
        saved.id = new_id();
    }
    // WHY: a file has no password and no SSH server to keep
    if saved.settings.uses_file() {
        saved.keep_password = false;
        saved.settings.ssh = None;
    }
    let ssh_name = ssh_entry_name(&saved.id);
    if !saved.keep_password {
        forget_password(&saved.id)?;
        forget_password(&ssh_name)?;
    }
    // WHY: no SSH server, or the SSH agent, has no secret to keep (a key file chosen before may have kept one)
    let has_ssh_secret = saved
        .settings
        .ssh
        .as_ref()
        .is_some_and(SshSettings::needs_secret);
    if !has_ssh_secret {
        forget_password(&ssh_name)?;
    }
    if let (true, Some(password)) = (saved.keep_password, &password) {
        keep_password(&saved.id, password)?;
    }
    if let (true, true, Some(secret)) = (saved.keep_password, has_ssh_secret, &ssh_secret) {
        keep_password(&ssh_name, secret)?;
    }
    match list.iter_mut().find(|connection| connection.id == saved.id) {
        Some(old) => *old = saved.clone(),
        None => list.push(saved.clone()),
    }
    write_list(&app, &list)?;
    Ok(saved)
}

#[tauri::command(async)]
pub fn delete_connection(app: AppHandle, id: String) -> Result<(), String> {
    let mut list = read_list(&app)?;
    list.retain(|connection| connection.id != id);
    write_list(&app, &list)?;
    crate::tabs::forget_tabs(&app, &id)?;
    crate::history::clear_history(app, id.clone())?;
    forget_password(&ssh_entry_name(&id))?;
    forget_password(&id)
}
