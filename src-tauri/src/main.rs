// Bismillah
//
// main.rs - Ozden DB v0.3
// A small editor of MySQL databases: the window shows ui/index.html, its code calls the commands of this program.
// settings.rs keeps the list of the connections (the passwords in the store of the system), connections.rs opens
// them and calls the core (../core: the databases, without a window).
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

// WHY: no console window next to the app on Windows (the release build)
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod cell_files;
#[cfg(feature = "window-check")]
mod check;
mod connections;
mod history;
// WHY the window check too: it presses the Quit of the menu on every system
#[cfg(any(target_os = "macos", feature = "window-check"))]
mod menu;
mod notices;
mod opened_files;
mod preferences;
mod settings;
mod tabs;
mod whole_database;

use tauri::{Manager, RunEvent};

// WHY: in a snap the plugin needs a D-Bus name of its own (a dbus slot), which the Snap Store gives only after a review
// by people; without the plugin a second start opens its own window (the settings are read again at every change)
#[cfg(not(feature = "window-check"))]
fn is_in_snap() -> bool {
    cfg!(target_os = "linux") && std::env::var_os("SNAP_NAME").is_some()
}

fn main() {
    let builder = tauri::Builder::default();

    // WHY first: the plugin must be the first one (its docs). WHY not in the window check: an installed Ozden DB of the
    // same identifier would take the start of the check
    #[cfg(not(feature = "window-check"))]
    let builder = if is_in_snap() {
        builder
    } else {
        builder.plugin(tauri_plugin_single_instance::init(|app, args, folder| {
            opened_files::on_second_start(app, args, folder)
        }))
    };

    let builder = builder
        // The dialogs of the system to choose a file: the page may use only "save" and "open" (capabilities/default.json)
        .plugin(tauri_plugin_dialog::init())
        // WHY not the links of the page by themselves: a link opens only through Backend.openLink, and only an address
        // the capability allows (the About dialog)
        .plugin(
            tauri_plugin_opener::Builder::new()
                .open_js_links_on_click(false)
                .build(),
        )
        // The drivers of the open connections: a command gets it as State<connections::OpenConnections>
        .manage(connections::OpenConnections::default())
        // The files the person chose for cells of bytes, kept until the Save: State<cell_files::ChosenFiles>
        .manage(cell_files::ChosenFiles::default())
        // The SQLite files opened from the system that the page has not taken yet (the ones of the start first)
        .manage(opened_files::OpenedFiles::from_args())
        // The exports and imports of whole databases that run now: State<whole_database::RunningWorks>
        .manage(whole_database::RunningWorks::default())
        // The commands the page can call. A new one: write it with #[tauri::command], then add it here.
        .invoke_handler(tauri::generate_handler![
            settings::list_connections,
            settings::save_connection,
            settings::delete_connection,
            connections::test_connection,
            connections::new_sqlite_file,
            connections::sample_sqlite_file,
            connections::open_connection,
            connections::close_connection,
            connections::tree_children,
            connections::table_page,
            connections::table_structure,
            connections::database_columns,
            connections::database_foreign_keys,
            connections::page_sql,
            connections::row_filter,
            connections::value_filter,
            connections::search_filter,
            connections::filter_text,
            connections::filter_rows,
            connections::column_values,
            connections::save_changes,
            connections::save_sql,
            connections::schema_sql,
            connections::change_schema,
            connections::database_content,
            connections::database_sql,
            connections::change_database,
            connections::run_query,
            connections::cancel_query,
            connections::close_query_session,
            connections::export_table,
            connections::export_query,
            whole_database::export_database,
            whole_database::copy_database,
            whole_database::read_database_file,
            whole_database::import_database,
            whole_database::import_to_sqlite_file,
            whole_database::work_progress,
            whole_database::stop_work,
            connections::preview_csv,
            connections::import_csv,
            cell_files::keep_cell_file,
            cell_files::save_cell_file,
            cell_files::cell_picture,
            opened_files::take_opened_files,
            history::list_history,
            history::add_history,
            history::clear_history,
            tabs::load_tabs,
            tabs::save_tabs,
            preferences::save_preferences,
            preferences::remember_open_connection,
            preferences::restart_app,
            notices::third_party_notices
        ])
        // The window is made here, not by tauri.conf.json: its page gets the choices of Settings before its scripts
        .setup(|app| Ok(preferences::open_main_window(app.handle())?));

    // macOS: the menu of the app, its Quit (⌘Q) asks the page first, as the close button of the window (menu.rs)
    #[cfg(target_os = "macos")]
    let builder = builder.menu(menu::make).on_menu_event(menu::on_event);

    // cargo run --features window-check: the page is played in its real window, then the app closes (check.rs)
    #[cfg(feature = "window-check")]
    let builder = check::add_to(builder);

    builder
        .build(tauri::generate_context!())
        .expect("the app could not start")
        .run(|app, event| {
            // (every end comes here: the window, the Quit of the menu and of the Dock, a log out, a restart)
            if let RunEvent::Exit = event {
                app.state::<connections::OpenConnections>().close_all();
            }
            opened_files::on_run_event(app, event);
        });
}
