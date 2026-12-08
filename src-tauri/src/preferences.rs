// Bismillah
//
// preferences.rs - Ozden DB v0.4
// THE CHOICES OF SETTINGS (ui/settings-dialog.js): the theme of the window and the size of its text, in
// preferences.json of the folder of the settings (next to connections.json).
// - The page gets them before its own scripts (an initialization script of the window): the theme is chosen before
//   anything is drawn, so a change of the theme is taken when the app starts again.
// - The size of the text is the zoom of the webview, as the ⌘+ of a browser: every part of the window grows together
//   and the places of the mouse stay right (page.zoom of basic.js is a CSS transform: the places would need a fix in
//   every component). It changes at once.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::settings::settings_folder;
use serde::{Deserialize, Serialize};
use std::fs;
use tauri::{AppHandle, Webview, WebviewWindowBuilder};

const FILE_NAME: &str = "preferences.json";
// The zoom the page may ask (its steps are in settings-dialog.js)
const MIN_ZOOM: f64 = 0.5;
const MAX_ZOOM: f64 = 2.0;
const NO_ZOOM: f64 = 1.0;

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    /// The look of the system when the app starts
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Preferences {
    pub theme: Theme,
    /// The zoom of the window: 1 is 100 %
    pub zoom: f64,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            theme: Theme::System,
            zoom: NO_ZOOM,
        }
    }
}

fn is_allowed_zoom(zoom: f64) -> bool {
    (MIN_ZOOM..=MAX_ZOOM).contains(&zoom)
}

// WHY the defaults on an error: the choices are a help, and a file that can not be read is written again at the next
// change
fn from_text(text: &str) -> Preferences {
    let read: Preferences = serde_json::from_str(text).unwrap_or_default();
    if !is_allowed_zoom(read.zoom) {
        return Preferences {
            zoom: NO_ZOOM,
            ..read
        };
    }
    read
}

pub fn read(app: &AppHandle) -> Preferences {
    let Ok(folder) = settings_folder(app) else {
        return Preferences::default();
    };
    fs::read_to_string(folder.join(FILE_NAME))
        .map(|text| from_text(&text))
        .unwrap_or_default()
}

fn write(app: &AppHandle, preferences: &Preferences) -> Result<(), String> {
    let folder = settings_folder(app)?;
    fs::create_dir_all(&folder).map_err(|error| format!("{}: {error}", folder.display()))?;
    let path = folder.join(FILE_NAME);
    let text = serde_json::to_string_pretty(preferences).map_err(|error| error.to_string())?;
    fs::write(&path, text).map_err(|error| format!("{}: {error}", path.display()))
}

/// The script that gives the choices to the page before its own scripts (app.js reads it)
fn page_script(preferences: &Preferences) -> String {
    let json = serde_json::to_string(preferences).unwrap_or_else(|_| "{}".to_string());
    format!("window.OZDEN_DB_PREFERENCES = {json};")
}

/// The window of tauri.conf.json ("create": false there), made here so its page gets the choices first
pub fn open_main_window(app: &AppHandle) -> tauri::Result<()> {
    let preferences = read(app);
    let Some(config) = app.config().app.windows.first().cloned() else {
        return Ok(());
    };
    let window = WebviewWindowBuilder::from_config(app, &config)?
        .initialization_script(page_script(&preferences))
        .build()?;
    // WHY only another size: the zoom of WebKit needs macOS 11, and a window of 100 % needs none
    if preferences.zoom != NO_ZOOM {
        window.set_zoom(preferences.zoom)?;
    }
    Ok(())
}

/// Keeps the choices and gives the window its new size of text at once (the theme waits for the next start)
#[tauri::command]
pub fn save_preferences(
    app: AppHandle,
    webview: Webview,
    preferences: Preferences,
) -> Result<(), String> {
    if !is_allowed_zoom(preferences.zoom) {
        return Err(format!(
            "The size of the text must be between {}% and {}%.",
            MIN_ZOOM * 100.0,
            MAX_ZOOM * 100.0
        ));
    }
    write(&app, &preferences)?;
    webview
        .set_zoom(preferences.zoom)
        .map_err(|error| format!("The size of the text is not changed: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_that_can_not_be_read_gives_the_defaults() {
        assert_eq!(from_text(""), Preferences::default());
        assert_eq!(from_text("not json"), Preferences::default());
        // WHY: a theme of a newer version is not known here
        assert_eq!(
            from_text(r#"{ "theme": "colorful", "zoom": 1.1 }"#),
            Preferences::default()
        );
        assert_eq!(
            from_text(r#"{ "theme": "dark" }"#),
            Preferences {
                theme: Theme::Dark,
                zoom: NO_ZOOM
            }
        );
    }

    #[test]
    fn a_zoom_out_of_its_range_is_read_as_100() {
        let read = from_text(r#"{ "theme": "light", "zoom": 9 }"#);
        assert_eq!((read.theme, read.zoom), (Theme::Light, NO_ZOOM));
        assert!(is_allowed_zoom(1.25) && !is_allowed_zoom(0.1) && !is_allowed_zoom(f64::NAN));
    }

    #[test]
    fn the_page_gets_the_choices_as_the_page_writes_them() {
        let script = page_script(&Preferences {
            theme: Theme::Dark,
            zoom: 1.1,
        });
        assert_eq!(
            script,
            r#"window.OZDEN_DB_PREFERENCES = {"theme":"dark","zoom":1.1};"#
        );
    }
}
