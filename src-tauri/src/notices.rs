// Bismillah
//
// notices.rs - Ozden DB v0.4
// THE LICENSES of the open source parts of the app, for the About dialog: THIRD-PARTY-NOTICES.txt (made by
// tools/make-notices.py), a resource of every package with LICENSE.txt and NOTICE.txt (bundle.resources of
// tauri.conf.json), so a copy of the app always carries them.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use tauri::path::BaseDirectory;
use tauri::{AppHandle, Manager};

const NOTICES_FILE: &str = "THIRD-PARTY-NOTICES.txt";

// The text of THIRD-PARTY-NOTICES.txt, from the resources of the app (in a build of cargo, tauri-build puts them next
// to the program)
// WHY async: a command without it runs on the main thread, which draws the window
#[tauri::command]
pub async fn third_party_notices(app: AppHandle) -> Result<String, String> {
    let path = app
        .path()
        .resolve(NOTICES_FILE, BaseDirectory::Resource)
        .map_err(|error| error.to_string())?;
    std::fs::read_to_string(&path).map_err(|error| {
        format!(
            "The licenses could not be read ({}): {}",
            path.display(),
            error
        )
    })
}
