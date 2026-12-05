// Bismillah
//
// project.rs - Ozden DB v0.1
// THE TESTS OF THE PROJECT: the page (ui/*.js) and the Rust side (src/) are written in two languages, so the compiler
// can not see a name that is in one of them only. These tests read the files and tell it before the app runs:
// a command the page calls that Rust does not have, a command that is not in generate_handler!, a plugin without
// its permission, a script written into a page of ui/ or loaded from the web. Run them in src-tauri/:  cargo test
//
// Started Date: November 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use std::fs;
use std::path::{Path, PathBuf};

// The parts of window.__TAURI__ that Tauri itself brings; every other one is a plugin
const CORE_PARTS: [&str; 12] = [
    "app",
    "core",
    "dpi",
    "event",
    "image",
    "menu",
    "mocks",
    "path",
    "tray",
    "webview",
    "webviewWindow",
    "window",
];

fn project_folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).to_path_buf()
}

/// The texts of the files of a folder that end with the extension (not of the folders inside it)
fn texts_of(folder: &Path, extension: &str) -> Vec<String> {
    let mut paths: Vec<_> = fs::read_dir(folder)
        .unwrap()
        .flatten()
        .map(|item| item.path())
        .collect();
    // WHY: read_dir has no order (Linux gives another one than macOS): the same text on every system
    paths.sort();
    let mut texts = Vec::new();
    for path in paths {
        let is_wanted = path.extension().is_some_and(|found| found == extension);
        if path.is_file() && is_wanted {
            texts.push(fs::read_to_string(&path).unwrap());
        }
    }
    texts
}

/// The code of the page: ui/*.js (the library and the components are in folders of ui/, so they are not read)
fn page_code() -> String {
    without_comments(&texts_of(&project_folder().join("../ui"), "js").join("\n"))
}

/// WHY: a comment may show a command that is not written yet (the "A NEW COMMAND" note of ui/backend.js)
fn without_comments(code: &str) -> String {
    let mut kept = String::new();
    let mut is_in_block = false;
    for line in code.lines() {
        let trimmed = line.trim_start();
        if is_in_block {
            is_in_block = !trimmed.contains("*/");
            continue;
        }
        if trimmed.starts_with("/*") {
            is_in_block = !trimmed.contains("*/");
            continue;
        }
        if trimmed.starts_with("//") {
            continue;
        }
        kept.push_str(line);
        kept.push('\n');
    }
    kept
}

/// WHY without comments: "write it with #[tauri::command]" in a comment would take the next fn as a command
fn rust_code() -> String {
    without_comments(&texts_of(&project_folder().join("src"), "rs").join("\n"))
}

/// The words that come right after a text: words_after("a.b(\"x\") a.b(\"y\")", "a.b(\"") gives ["x", "y"]
fn words_after(text: &str, before: &str) -> Vec<String> {
    let mut words = Vec::new();
    for part in text.split(before).skip(1) {
        let word: String = part
            .chars()
            .take_while(|letter| letter.is_alphanumeric() || *letter == '_')
            .collect();
        if !word.is_empty() && !words.contains(&word) {
            words.push(word);
        }
    }
    words
}

/// The commands of tauri::generate_handler![files::list_folder, ...]: ["list_folder", ...]
fn commands_of_the_app() -> Vec<String> {
    let code = rust_code();
    let list = code
        .split("generate_handler![")
        .nth(1)
        .and_then(|after| after.split(']').next())
        .expect("src/main.rs has no tauri::generate_handler![...]");
    list.split(',')
        .map(|command| command.trim().rsplit("::").next().unwrap().to_string())
        .filter(|command| !command.is_empty())
        .collect()
}

/// The functions written under #[tauri::command]
fn commands_of_rust() -> Vec<String> {
    let code = rust_code();
    let mut commands = Vec::new();
    for part in code.split("#[tauri::command").skip(1) {
        let name = part.split("fn ").nth(1).map(|after| {
            after
                .chars()
                .take_while(|letter| letter.is_alphanumeric() || *letter == '_')
                .collect::<String>()
        });
        commands.extend(name);
    }
    commands
}

/// The opening <script ...> tags of the pages of ui/ (ui/*.html); a tag in an HTML comment is left out
fn script_tags() -> Vec<String> {
    let mut tags = Vec::new();
    for page in texts_of(&project_folder().join("../ui"), "html") {
        let mut without_comments = String::new();
        for (index, part) in page.split("<!--").enumerate() {
            let after_comment = if index == 0 {
                part
            } else {
                part.split_once("-->").map_or("", |(_, after)| after)
            };
            without_comments.push_str(after_comment);
        }
        for part in without_comments.split("<script").skip(1) {
            tags.push(format!("<script{}>", part.split('>').next().unwrap_or("")));
        }
    }
    tags
}

/// "clipboardManager" (the name in the page) is "clipboard-manager" in Cargo.toml and in the permissions
fn kebab_case(name: &str) -> String {
    let mut kebab = String::new();
    for letter in name.chars() {
        if letter.is_uppercase() {
            kebab.push('-');
        }
        kebab.extend(letter.to_lowercase());
    }
    kebab
}

/// The commands the page names: Backend.call("name", ...) of ui/backend.js (the one place that calls Rust)
fn commands_the_page_calls() -> Vec<String> {
    let page = page_code();
    let mut called = words_after(&page, "Backend.call(\"");
    called.extend(words_after(&page, "invoke(\""));
    called
}

#[test]
fn every_command_the_page_calls_is_a_command_of_the_app() {
    let called = commands_the_page_calls();
    let registered = commands_of_the_app();

    assert!(
        !called.is_empty(),
        "no Backend.call(\"...\") was found in ui/*.js"
    );
    for command in called {
        assert!(
            registered.contains(&command),
            "the page calls {command}, but generate_handler! of src/main.rs has no {command}"
        );
    }
}

// WHY: a command the page never calls is a part of the API that nobody tries (docs/api.md lists them all)
#[test]
fn every_command_of_the_app_is_called_by_the_page() {
    let called = commands_the_page_calls();

    for command in commands_of_the_app() {
        assert!(
            called.contains(&command),
            "{command} is in generate_handler!, but ui/backend.js does not call it"
        );
    }
}

#[test]
fn every_command_of_rust_is_in_generate_handler() {
    let registered = commands_of_the_app();

    for command in commands_of_rust() {
        assert!(
            registered.contains(&command),
            "{command} is written with #[tauri::command], but it is not in generate_handler! of src/main.rs: \
             the page can not call it"
        );
    }
}

#[test]
fn every_plugin_the_page_uses_is_added_and_has_its_permission() {
    let cargo_toml = fs::read_to_string(project_folder().join("Cargo.toml")).unwrap();
    let capabilities = texts_of(&project_folder().join("capabilities"), "json").join("\n");

    for part in words_after(&page_code(), "__TAURI__.") {
        if CORE_PARTS.contains(&part.as_str()) {
            continue;
        }
        let plugin = kebab_case(&part);
        assert!(
            cargo_toml.contains(&format!("tauri-plugin-{plugin}")),
            "the page uses window.__TAURI__.{part}, but Cargo.toml has no tauri-plugin-{plugin}: \
             run \"cargo tauri add {plugin}\" in src-tauri/"
        );
        assert!(
            capabilities.contains(&format!("\"{plugin}:")),
            "the page uses window.__TAURI__.{part}, but capabilities/ gives no \"{plugin}:...\" permission"
        );
    }
}

// WHY a test: the security policy does not stop these two. When the app is compiled, Tauri adds the hash of a script
// written into the page and a nonce of a <script src="https://..."> to the policy, so both run in the window.
#[test]
fn the_pages_load_scripts_only_from_the_files_of_the_app() {
    for tag in script_tags() {
        let Some(source) = tag.split("src=").nth(1) else {
            panic!(
                "{tag} in ui/*.html: a script written into the page; put its code into a .js file of ui/ and \
                 load it with <script src=\"...\">"
            );
        };
        let address = source.trim_start_matches(['"', '\'']).to_lowercase();
        let is_from_the_web = address.starts_with("http:")
            || address.starts_with("https:")
            || address.starts_with("//");
        assert!(
            !is_from_the_web,
            "{tag} in ui/*.html: a script from the web would run in the app with all that the page may do; \
             save a copy of it into ui/ and load that"
        );
    }
}
