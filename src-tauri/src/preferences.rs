// Bismillah
//
// preferences.rs - Ozden DB v0.4
// THE CHOICES OF SETTINGS (ui/settings-dialog.js): the theme of the window and the size of its text, in
// preferences.json of the folder of the settings (next to connections.json).
// - The page gets them before its own scripts (an initialization script of the window): the theme is chosen before
//   anything is drawn, so a change of the theme is taken when the app starts again. The window takes its look too:
//   the title bar dark in a dark theme, and on macOS in the color of a colored theme (Night blue, Warm brown,
//   Forest green, Deep teal); in a dark theme the window has its color before the page is drawn (no white flash).
// - The page asks to start the app again after a new theme was chosen (restart_app).
// - The size of the text is the zoom of the webview, as the ⌘+ of a browser: every part of the window grows together
//   and the places of the mouse stay right (page.zoom of basic.js is a CSS transform: the places would need a fix in
//   every component). It changes at once.
// - With them, the connection that was open when the app was closed (remember_open_connection): it opens again at the
//   start. Not the only saved one: that may be a server of production, opened without a word.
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
use tauri::utils::config::WindowConfig;
use tauri::window::Color;
use tauri::{AppHandle, LogicalSize, Webview, WebviewWindowBuilder};

const FILE_NAME: &str = "preferences.json";
// The zoom the page may ask (its steps are in settings-dialog.js)
const MIN_ZOOM: f64 = 0.5;
const MAX_ZOOM: f64 = 2.0;
const NO_ZOOM: f64 = 1.0;
const LOCKED: &str = "The choices are locked.";

// WHY a lock: Settings and a connection that opens may write the file at once
static FILE_LOCK: Mutex<()> = Mutex::new(());

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Theme {
    /// The look of the system when the app starts
    #[default]
    System,
    Light,
    Dark,
    /// Dark on a night blue ground, with meaningful colors (app.js: COLORED_THEMES)
    NightBlue,
    /// Dark on a warm brown ground, with meaningful colors
    WarmBrown,
    /// Dark on a forest green ground, with meaningful colors
    ForestGreen,
    /// Dark on a deep teal ground, with meaningful colors
    DeepTeal,
}

impl Theme {
    /// The look of the parts the system draws (the title bar, a menu): None follows the system
    fn window_theme(self) -> Option<tauri::Theme> {
        match self {
            Theme::System => None,
            Theme::Light => Some(tauri::Theme::Light),
            Theme::Dark
            | Theme::NightBlue
            | Theme::WarmBrown
            | Theme::ForestGreen
            | Theme::DeepTeal => Some(tauri::Theme::Dark),
        }
    }

    /// The color of the window before the page is drawn: the ground of the page (COLORS.ground of app.js). None: white,
    /// the color a window has by itself
    fn ground_color(self, is_system_dark: bool) -> Option<Color> {
        match self {
            Theme::System if is_system_dark => Theme::Dark.ground_color(true),
            Theme::System | Theme::Light => None,
            Theme::Dark => Some(Color(0x1A, 0x1A, 0x19, 0xFF)),
            Theme::NightBlue => Some(Color(0x16, 0x1B, 0x27, 0xFF)),
            Theme::WarmBrown => Some(Color(0x20, 0x1B, 0x15, 0xFF)),
            Theme::ForestGreen => Some(Color(0x14, 0x21, 0x1A, 0xFF)),
            Theme::DeepTeal => Some(Color(0x0D, 0x2A, 0x35, 0xFF)),
        }
    }

    /// The title bar of a colored theme: a tone lighter than its ground (the side of the page is a tone darker)
    // WHY: only macOS colors its title bar (with_title_bar_color)
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    fn title_bar_color(self) -> Option<Color> {
        match self {
            Theme::NightBlue => Some(Color(0x1E, 0x24, 0x33, 0xFF)),
            Theme::WarmBrown => Some(Color(0x2A, 0x24, 0x1C, 0xFF)),
            Theme::ForestGreen => Some(Color(0x1B, 0x2C, 0x23, 0xFF)),
            Theme::DeepTeal => Some(Color(0x14, 0x37, 0x46, 0xFF)),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Preferences {
    pub theme: Theme,
    /// The zoom of the window: 1 is 100 %
    pub zoom: f64,
    /// The id of the connection that was open when the app was closed ("": none). Not a choice of Settings: only
    /// remember_open_connection writes it, and save_preferences keeps it
    pub open_connection: String,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            theme: Theme::System,
            zoom: NO_ZOOM,
            open_connection: String::new(),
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
    write_whole(&path, text.as_bytes()).map_err(|error| format!("{}: {error}", path.display()))
}

/// The choices of the page, with the open connection Rust keeps
// WHY: the page has the open connection of its start, an older one
fn with_open_connection_of(preferences: Preferences, kept: &Preferences) -> Preferences {
    Preferences {
        open_connection: kept.open_connection.clone(),
        ..preferences
    }
}

/// The script that gives the choices to the page before its own scripts (app.js reads it)
fn page_script(preferences: &Preferences) -> String {
    let json = serde_json::to_string(preferences).unwrap_or_else(|_| "{}".to_string());
    format!("window.OZDEN_DB_PREFERENCES = {json};")
}

/// The smallest window for a size of text: the one of tauri.conf.json, grown with the zoom (None: it has none).
// WHY: a zoom makes the page narrower in CSS px (a window of 820 px at 125 % gives it 656), and the bar under the rows
// of a table (the changes, Save, the pages) no more fits: its buttons were squeezed and the count of the rows cut
fn min_size(config: &WindowConfig, zoom: f64) -> Option<LogicalSize<f64>> {
    let scale = zoom.max(NO_ZOOM);
    Some(LogicalSize::new(
        config.min_width? * scale,
        config.min_height? * scale,
    ))
}

/// The window of tauri.conf.json ("create": false there), made here so its page gets the choices first
pub fn open_main_window(app: &AppHandle) -> tauri::Result<()> {
    let preferences = read(app);
    let Some(config) = app.config().app.windows.first().cloned() else {
        return Ok(());
    };
    let follows_system = preferences.theme == Theme::System;
    let mut builder = WebviewWindowBuilder::from_config(app, &config)?
        .initialization_script(page_script(&preferences))
        .theme(preferences.theme.window_theme())
        // WHY hidden: only a window that is made knows the look of the system, and it would be seen white before that
        .visible(!follows_system);
    if let Some(size) = min_size(&config, preferences.zoom) {
        builder = builder.min_inner_size(size.width, size.height);
    }
    // WHY: a dark page came after a white window (the web view is white until its page is drawn)
    if let Some(color) = preferences.theme.ground_color(false) {
        builder = builder.background_color(color);
    }
    let window = with_title_bar_color(builder, preferences.theme).build()?;
    if follows_system {
        let is_dark = matches!(window.theme(), Ok(tauri::Theme::Dark));
        if let Some(color) = preferences.theme.ground_color(is_dark) {
            window.set_background_color(Some(color))?;
        }
        window.show()?;
        window.set_focus()?;
    }
    // WHY only another size: the zoom of WebKit needs macOS 11, and a window of 100 % needs none
    if preferences.zoom != NO_ZOOM {
        window.set_zoom(preferences.zoom)?;
    }
    Ok(())
}

/// macOS: the title bar of a colored theme in its color (a transparent title bar shows the color of the window).
/// WHY not on Windows and Linux: their title bar is drawn by the system, dark in a dark theme
#[cfg(target_os = "macos")]
fn with_title_bar_color<'a>(
    builder: WebviewWindowBuilder<'a, tauri::Wry, AppHandle>,
    theme: Theme,
) -> WebviewWindowBuilder<'a, tauri::Wry, AppHandle> {
    let Some(color) = theme.title_bar_color() else {
        return builder;
    };
    builder
        .title_bar_style(tauri::TitleBarStyle::Transparent)
        .background_color(color)
}

#[cfg(not(target_os = "macos"))]
fn with_title_bar_color<'a>(
    builder: WebviewWindowBuilder<'a, tauri::Wry, AppHandle>,
    _theme: Theme,
) -> WebviewWindowBuilder<'a, tauri::Wry, AppHandle> {
    builder
}

/// Keeps the choices and gives the window its new size of text at once, and the smallest size it needs (the theme waits
/// for the next start)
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
    let lock = FILE_LOCK.lock().map_err(|_| LOCKED.to_string())?;
    let preferences = with_open_connection_of(preferences, &read(&app));
    write(&app, &preferences)?;
    drop(lock);
    webview
        .set_zoom(preferences.zoom)
        .map_err(|error| format!("The size of the text is not changed: {error}"))?;
    let Some(size) = app
        .config()
        .app
        .windows
        .first()
        .and_then(|config| min_size(config, preferences.zoom))
    else {
        return Ok(());
    };
    // WHY: a window narrower than the new smallest size grows to it
    webview
        .window()
        .set_min_size(Some(size))
        .map_err(|error| format!("The smallest size of the window is not changed: {error}"))
}

/// The app ends and starts again: the new theme of Settings is taken at once. The page asked about its changes first, and
/// wrote its tabs (settings-dialog.js).
#[tauri::command]
pub fn restart_app(app: AppHandle) {
    app.request_restart();
}

/// The connection open now ("": none), so it opens again at the next start (app.js: rememberOpenConnection)
#[tauri::command]
pub fn remember_open_connection(app: AppHandle, connection_id: String) -> Result<(), String> {
    let _lock = FILE_LOCK.lock().map_err(|_| LOCKED.to_string())?;
    let mut preferences = read(&app);
    if preferences.open_connection == connection_id {
        return Ok(());
    }
    preferences.open_connection = connection_id;
    write(&app, &preferences)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_smallest_window_grows_with_the_text() {
        let config = WindowConfig {
            min_width: Some(820.0),
            min_height: Some(480.0),
            ..WindowConfig::default()
        };
        let at = |zoom| min_size(&config, zoom).map(|size| (size.width, size.height));
        assert_eq!(at(NO_ZOOM), Some((820.0, 480.0)));
        assert_eq!(at(1.25), Some((1025.0, 600.0)));
        assert_eq!(at(0.5), Some((820.0, 480.0)));
        assert_eq!(min_size(&WindowConfig::default(), 1.25), None);
    }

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
                ..Preferences::default()
            }
        );
    }

    #[test]
    fn the_colored_themes_are_read_and_make_a_dark_window() {
        assert_eq!(
            from_text(r#"{ "theme": "nightBlue", "zoom": 1.1 }"#).theme,
            Theme::NightBlue
        );
        assert_eq!(
            from_text(r#"{ "theme": "warmBrown" }"#).theme,
            Theme::WarmBrown
        );
        assert_eq!(
            from_text(r#"{ "theme": "forestGreen" }"#).theme,
            Theme::ForestGreen
        );
        assert_eq!(
            from_text(r#"{ "theme": "deepTeal" }"#).theme,
            Theme::DeepTeal
        );
        for colored in [
            Theme::NightBlue,
            Theme::WarmBrown,
            Theme::ForestGreen,
            Theme::DeepTeal,
        ] {
            assert_eq!(colored.window_theme(), Some(tauri::Theme::Dark));
            assert!(colored.title_bar_color().is_some());
        }
        assert_eq!(Theme::System.window_theme(), None);
        assert!(Theme::Dark.title_bar_color().is_none());
    }

    // The ground of each theme is written twice: here for the window, in app.js for the page
    #[test]
    fn a_dark_window_has_the_ground_of_its_page() {
        let page = include_str!("../../ui/app.js");
        for (theme, start) in [
            (Theme::Dark, "const DARK_COLORS = {"),
            (Theme::NightBlue, "    nightBlue: {"),
            (Theme::WarmBrown, "    warmBrown: {"),
            (Theme::ForestGreen, "    forestGreen: {"),
            (Theme::DeepTeal, "    deepTeal: {"),
        ] {
            let Some(Color(red, green, blue, _)) = theme.ground_color(false) else {
                panic!("{theme:?} has no color of the window");
            };
            let (_, colors) = page.split_once(start).expect("the theme in app.js");
            let (_, ground) = colors.split_once("ground: \"").expect("its ground");
            assert_eq!(&ground[..7], format!("#{red:02X}{green:02X}{blue:02X}"));
        }
        assert_eq!(Theme::Light.ground_color(true), None);
        assert_eq!(Theme::System.ground_color(false), None);
        assert_eq!(
            Theme::System.ground_color(true),
            Theme::Dark.ground_color(false)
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
            open_connection: "c7".to_string(),
        });
        assert_eq!(
            script,
            r#"window.OZDEN_DB_PREFERENCES = {"theme":"dark","zoom":1.1,"openConnection":"c7"};"#
        );
    }

    #[test]
    fn the_open_connection_is_kept_when_settings_are_saved() {
        let kept = from_text(r#"{ "theme": "dark", "zoom": 1.1, "openConnection": "c7" }"#);
        assert_eq!(kept.open_connection, "c7");
        assert_eq!(from_text(r#"{ "theme": "dark" }"#).open_connection, "");
        // the page sends the one of its start ("" here); Settings changes only the theme and the zoom
        let from_page = Preferences {
            theme: Theme::Light,
            zoom: 1.25,
            open_connection: String::new(),
        };
        let saved = with_open_connection_of(from_page, &kept);
        assert_eq!(
            (saved.theme, saved.zoom, saved.open_connection.as_str()),
            (Theme::Light, 1.25, "c7")
        );
    }
}
