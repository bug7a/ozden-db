// Bismillah
//
// menu.rs - Ozden DB v0.3
// The menu of the app on macOS: the menu of Tauri, with a Quit of its own.
// WHY: the Quit of the system (⌘Q) ends the app at once, so the page could not ask about an open transaction or the
// changes that are not saved. This Quit closes the window as its close button does: the page asks first
// (Backend.onWindowClose), and the app ends when its window is closed. The Quit of the Dock and a log out still end
// it at once (the system does not wait for an app); the open transaction is then taken back by the server.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use tauri::menu::MenuEvent;
#[cfg(target_os = "macos")]
use tauri::menu::{Menu, MenuItem, MenuItemKind};
use tauri::{AppHandle, Manager, Runtime};

pub const QUIT_ID: &str = "ozden-db-quit";
const MAIN_WINDOW: &str = "main";

/// The menu of Tauri, its Quit of the system replaced by one that asks the page first
// WHY macOS only: Windows and Linux have no menu of the app (Tauri gives them none), the close button is the way out
#[cfg(target_os = "macos")]
pub fn make<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<Menu<R>> {
    const QUIT_KEYS: &str = "CmdOrCtrl+Q";
    let menu = Menu::default(app)?;
    // WHY the first item: on macOS it is the menu of the app (About, Services, Hide..., Quit)
    let Some(MenuItemKind::Submenu(app_menu)) = menu.items()?.into_iter().next() else {
        return Ok(menu);
    };
    let items = app_menu.items()?;
    let Some(MenuItemKind::Predefined(last)) = items.last() else {
        return Ok(menu);
    };
    // WHY the text is checked: a later Tauri may order its menu otherwise, and only its Quit is replaced
    if !last.text()?.starts_with("Quit") {
        return Ok(menu);
    }
    app_menu.remove_at(items.len() - 1)?;
    let text = format!("Quit {}", app.package_info().name);
    let quit = MenuItem::with_id(app, QUIT_ID, text, true, Some(QUIT_KEYS))?;
    app_menu.append(&quit)?;
    Ok(menu)
}

/// A press of a menu item of the app: Quit closes the window, so the page asks first
pub fn on_event<R: Runtime>(app: &AppHandle<R>, event: MenuEvent) {
    if event.id() != QUIT_ID {
        return;
    }
    quit(app);
}

// WHY close(), not destroy(): close() is a request (CloseRequested), the one the close button of the window makes
pub fn quit<R: Runtime>(app: &AppHandle<R>) {
    match app.get_webview_window(MAIN_WINDOW) {
        Some(window) => {
            if window.close().is_err() {
                app.exit(0);
            }
        }
        None => app.exit(0),
    }
}
