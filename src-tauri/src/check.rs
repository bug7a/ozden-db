// Bismillah
//
// check.rs - Ozden DB v0.4
// THE WINDOW CHECK: cargo run --features window-check (in src-tauri/; the test servers must run:
// ./tools/test-mysql.sh start, ./tools/test-postgres.sh start). The app opens its real window, the script checks/window-check.js plays the page in it
// (it adds a connection to the test server, opens a table, changes a cell and saves it, runs a query), every step is
// printed as PASS or FAIL and the app closes: exit code 0 when nothing failed. The list of the connections is kept in
// a folder of its own (OZDEN_DB_CONFIG_DIR), so the list of the person is not touched; no password is kept. An SSH
// server of the check (ozden_db_core::ssh_test_server, on a free port of 127.0.0.1) lets it open a tunnel; on macOS and
// Linux an SSH agent of the check holds its key (SSH_AUTH_SOCK of the app points to it: the agent of the person is not
// asked).
// WHY: the page in a browser shows sample data; only the real window tells that the page and Rust understand each
// other, on every system. This file is not in the app that is built: the feature is off by default.
//
// Started Date: November 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::connections::OpenConnections;
use ozden_db_core::ssh_test_server::{TestSshServer, PASSWORD, USER};
use ozden_db_core::{CellValue, Driver, Secrets, SshTrust};
use serde::Deserialize;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::menu::{MenuEvent, MenuId, MenuItemKind};
use tauri::webview::PageLoadEvent;
use tauri::{Emitter, Listener, Manager};

const SCRIPT: &str = include_str!("../../checks/window-check.js");
const DEFAULT_SERVER: &str = "127.0.0.1:3307";
const DEFAULT_POSTGRES: &str = "127.0.0.1:5433";
// The SSH server of the check, alive while the app runs
static SSH_SERVER: OnceLock<TestSshServer> = OnceLock::new();
// The SSH agent of the check (it holds the key of the user of SSH_SERVER), alive while the app runs
#[cfg(unix)]
static SSH_AGENT: OnceLock<ozden_db_core::ssh_test_server::TestSshAgent> = OnceLock::new();
// WHY: a page that never answers (an error in its code, a command that hangs) must not keep the window open. WHY 120:
// the check takes 15 s on a Mac, 42 s on a macOS runner of GitHub, and a slow one has needed more than 70
const TIME_LIMIT: Duration = Duration::from_secs(120);
// How long the page has to say what it waits for, after the time limit (a slow runner answers late too)
const WAIT_ANSWER: Duration = Duration::from_secs(5);
// How long a statement that is left behind has to begin (leave_runs_behind)
const LEFT_RUN_WAIT: Duration = Duration::from_millis(700);
// The lines the page sent so far ("check-line"): printed at the time limit, when its report never comes
static LINES: Mutex<Vec<String>> = Mutex::new(Vec::new());
// WHY these times: a hang on a runner of macOS left no line for its last 40 s and no answer to "check-time-limit". They
// tell a main thread that hangs (the page reaches Rust only through it) from a page that hangs: the milliseconds after
// STARTED when the main thread last ran a beat, and when a line came
static STARTED: OnceLock<Instant> = OnceLock::new();
static MAIN_THREAD_SEEN: AtomicU64 = AtomicU64::new(0);
static LINE_SEEN: AtomicU64 = AtomicU64::new(0);
const BEAT: Duration = Duration::from_millis(500);
// WHY: the beats stopped on a runner of macOS while the page still sent its lines and an async command never answered;
// where the main thread (and our code on the other threads) waits is seen only while it waits
#[cfg(target_os = "macos")]
const STALL_LIMIT_MILLIS: u64 = 4000;
#[cfg(target_os = "macos")]
const STACK_LINES: usize = 40;
// The last frames of another thread: where it waits
#[cfg(target_os = "macos")]
const OTHER_THREAD_LINES: usize = 6;
#[cfg(target_os = "macos")]
static SAMPLED_AT_FAIL: AtomicBool = AtomicBool::new(false);
// The errors of the page, kept from its first line (window-check.js reads them).
// WHY before the scripts of the page: an error while the page loads (a file that is not there or that the security
// policy stops, a mistake in a script) comes before window-check.js runs.
const PAGE_ERRORS_SCRIPT: &str = r#"
window.CHECK_PAGE_ERRORS = [];
// WHY: the browser says it when a ResizeObserver changed a size again in the same frame; the rest comes in the next
// frame, so one is no error (a slow runner of macOS had it once in many runs). More of them are a loop
const RESIZE_NOTICE_LIMIT = 5;
let resizeNoticeCount = 0;
function isResizeNotice(message) {
    if (!String(message).startsWith("ResizeObserver loop")) return false;
    resizeNoticeCount += 1;
    return resizeNoticeCount <= RESIZE_NOTICE_LIMIT;
}
// WHY true (the capture phase): the error of a file (a script, a picture) does not reach the window otherwise
window.addEventListener("error", function (event) {
    if (isResizeNotice(event.message)) return;
    const file = event.target && (event.target.src || event.target.href);
    window.CHECK_PAGE_ERRORS.push(file ? "a file did not load: " + file : String(event.message));
}, true);
window.addEventListener("unhandledrejection", function (event) {
    window.CHECK_PAGE_ERRORS.push(String(event.reason));
});
// A file or a style that the content security policy of tauri.conf.json stopped
window.addEventListener("securitypolicyviolation", function (event) {
    // WHY: "eval" is the try of WindowCheck.canRunTextAsCode() itself
    if (event.blockedURI == "eval") return;
    window.CHECK_PAGE_ERRORS.push("security policy: " + event.violatedDirective + " " + event.blockedURI);
});
// WHY: after one failed fetch of its custom protocol Tauri sends every command by postMessage, and says it only with
// console.warn; then every answer comes through the event loop of tao (webview.eval), which a busy main thread of macOS
// does not reach
window.CHECK_IPC_FALLBACK = "";
const checkRealWarn = console.warn;
console.warn = function () {
    const text = Array.from(arguments).map(String).join(" ");
    if (text.indexOf("IPC custom protocol failed") == 0 && !window.CHECK_IPC_FALLBACK) {
        window.CHECK_IPC_FALLBACK = (performance.now() / 1000).toFixed(1) + " s: " + text;
        window.CHECK_PAGE_ERRORS.push(text);
        if (window.__TAURI__) window.__TAURI__.event.emit("check-line", "IPC " + window.CHECK_IPC_FALLBACK);
    }
    return checkRealWarn.apply(console, arguments);
};
"#;

/// What the script sends with its "check-done" event
#[derive(Deserialize)]
struct Report {
    lines: Vec<String>, // "PASS the table is shown", "FAIL ..."
    failed: usize,
}

/// Adds the check to the app of main.rs: the script runs when the page is loaded, its report ends the app.
// WHY a plugin, not .setup() and .on_page_load() of the builder: the builder keeps only one of each, so a .setup() of
// main.rs would not run under the check. A plugin has its own, and its script runs in the page before the scripts
// of the page, at every load.
pub fn add_to(builder: tauri::Builder<tauri::Wry>) -> tauri::Builder<tauri::Wry> {
    let is_started = AtomicBool::new(false);
    let _ = fs::remove_dir_all(settings_folder());
    let _ = fs::create_dir_all(export_folder());
    // WHY here, before the app starts: settings.rs reads it at every command
    std::env::set_var("OZDEN_DB_CONFIG_DIR", settings_folder());
    // WHY here too: tunnel.rs reads it when a connection logs in with the SSH agent
    #[cfg(unix)]
    std::env::set_var("SSH_AUTH_SOCK", ssh_agent_socket());

    let check = tauri::plugin::Builder::<tauri::Wry>::new("window-check")
        .js_init_script(PAGE_ERRORS_SCRIPT)
        .setup(|app, _api| {
            let handle = app.clone();
            app.listen("check-done", move |event| {
                end_check(&handle, event.payload())
            });
            let quit_handle = app.clone();
            app.listen("check-quit", move |_| press_quit(&quit_handle));
            app.listen("check-line", |event| keep_line(event.payload()));
            let limit_handle = app.clone();
            std::thread::spawn(move || stop_at_the_time_limit(&limit_handle));
            let beat_handle = app.clone();
            std::thread::spawn(move || beat_on_the_main_thread(&beat_handle));
            #[cfg(target_os = "macos")]
            std::thread::spawn(watch_the_beats);
            let server = tauri::async_runtime::block_on(TestSshServer::start())?;
            server.write_client_key(&ssh_key_file(), None)?;
            #[cfg(unix)]
            {
                let keys = [server.client_key().clone()];
                let socket = ssh_agent_socket();
                let agent = ozden_db_core::ssh_test_server::TestSshAgent::start(&socket, &keys);
                let _ = SSH_AGENT.set(tauri::async_runtime::block_on(agent)?);
            }
            let _ = SSH_SERVER.set(server);
            Ok(())
        })
        .on_page_load(move |webview, payload| {
            let is_loaded = payload.event() == PageLoadEvent::Finished;
            // WHY main: a second window of the app (its own page) must not get the script of the check
            let is_main = webview.label() == "main";
            // WHY swap: the script runs once, also when the page is loaded again
            if !is_loaded || !is_main || is_started.swap(true, Ordering::SeqCst) {
                return;
            }
            let server =
                std::env::var("OZDEN_DB_TEST_MYSQL").unwrap_or_else(|_| DEFAULT_SERVER.to_string());
            let (host, port) = server.split_once(':').unwrap_or(("127.0.0.1", "3307"));
            let postgres = std::env::var("OZDEN_DB_TEST_POSTGRES")
                .unwrap_or_else(|_| DEFAULT_POSTGRES.to_string());
            let (postgres_host, postgres_port) =
                postgres.split_once(':').unwrap_or(("127.0.0.1", "5433"));
            let facts = serde_json::json!({
                "host": host,
                "port": port.parse::<u16>().unwrap_or(3307),
                "postgres": {
                    "host": postgres_host,
                    "port": postgres_port.parse::<u16>().unwrap_or(5433),
                },
                "exportFolder": export_folder(),
                "sqliteFile": settings_folder().join("check.sqlite"),
                "ssh": SSH_SERVER.get().map(|server| serde_json::json!({
                    "port": server.port,
                    "user": USER,
                    "password": PASSWORD,
                    "keyFile": ssh_key_file(),
                    "hasAgent": cfg!(unix),
                })),
            });
            let script = format!("window.CHECK = {facts};\n{SCRIPT}");
            // WHY on top: macOS does not bring the window of the check in front while the person works in another
            // app; behind it the page is hidden, WebKit runs no frame (requestAnimationFrame) and a step that waits
            // for one never comes
            let _ = webview.window().set_always_on_top(true);
            let _ = webview.eval(&script);
        })
        .build();

    builder.plugin(check)
}

fn millis_since_start() -> u64 {
    STARTED.get_or_init(Instant::now).elapsed().as_millis() as u64
}

// A beat on the main thread every BEAT: when it stops, the main thread hangs (see STARTED)
fn beat_on_the_main_thread(app: &tauri::AppHandle) {
    millis_since_start();
    loop {
        let _ = app.run_on_main_thread(|| {
            MAIN_THREAD_SEEN.store(millis_since_start(), Ordering::Relaxed);
        });
        std::thread::sleep(BEAT);
    }
}

// Once the beats stop for STALL_LIMIT_MILLIS: the stack of the main thread and the frames of our code (sample of macOS)
#[cfg(target_os = "macos")]
fn watch_the_beats() {
    loop {
        std::thread::sleep(BEAT);
        let seen = MAIN_THREAD_SEEN.load(Ordering::Relaxed);
        let now = millis_since_start();
        if seen == 0 || now.saturating_sub(seen) < STALL_LIMIT_MILLIS {
            continue;
        }
        println!(
            "STACK at {:.1} s: no beat of the main thread since {:.1} s",
            now as f64 / 1000.0,
            seen as f64 / 1000.0
        );
        for line in sample_stacks() {
            println!("STACK {line}");
        }
        return;
    }
}

// A report of /usr/bin/sample, short: the deep end of the heaviest path of the main thread (where it waits), then every
// other thread: the frames of Rust it is in (ours, tauri, wry, tokio) and the last frames, where it waits.
// WHY every thread: at a failure the main thread waits in WebKit for another thread (the one of scrolling) and no
// thread ran our code; an answer can wait in tauri or wry (a worker of tokio), and only the other threads tell which
#[cfg(target_os = "macos")]
fn sample_stacks() -> Vec<String> {
    let file = std::env::temp_dir().join(format!("ozden-db-check-{}.sample", std::process::id()));
    let ran = std::process::Command::new("/usr/bin/sample")
        .arg(std::process::id().to_string())
        .args(["1", "-file"])
        .arg(&file)
        .output();
    if let Err(error) = ran {
        return vec![format!("sample did not run: {error}")];
    }
    let report = fs::read_to_string(&file).unwrap_or_default();
    let _ = fs::remove_file(&file);
    let mut out = Vec::new();
    for (header, frames) in sampled_threads(&report) {
        let path = heaviest_path(&frames);
        let is_main = header.contains("com.apple.main-thread");
        // WHY not the threads of the check itself: they only wait (the beat, the time limit, this watch, the test
        // SSH server)
        let is_check = path
            .iter()
            .any(|frame| frame.contains("ozden_db::check::") || frame.contains("ssh_test_server"));
        if is_check {
            continue;
        }
        out.push(header);
        let shown: Vec<&String> = if is_main {
            path.iter().rev().take(STACK_LINES).rev().collect()
        } else {
            let last_start = path.len().saturating_sub(OTHER_THREAD_LINES);
            path.iter()
                .enumerate()
                .filter(|(index, frame)| *index >= last_start || is_rust_frame(frame))
                .map(|(_, frame)| frame)
                .collect()
        };
        out.extend(shown.into_iter().map(|frame| format!("  {frame}")));
    }
    out
}

// A frame of the code of the app (our crates, tauri, wry, tokio), not of the system
// WHY contains: a method of a trait is named <ozden_db_core::sqlite::Sqlite as ozden_db_core::Driver>::...
#[cfg(target_os = "macos")]
fn is_rust_frame(frame: &str) -> bool {
    ["ozden_db", "tauri", "wry::", "tokio::"]
        .iter()
        .any(|name| frame.contains(name))
}

// The threads of a report: (the line of the thread, the lines of its frames)
#[cfg(target_os = "macos")]
fn sampled_threads(report: &str) -> Vec<(String, Vec<String>)> {
    let is_thread = |line: &str| line.starts_with("    ") && line.contains(" Thread_");
    let call_graph = report
        .lines()
        .skip_while(|line| !line.starts_with("Call graph:"))
        .skip(1)
        .take_while(|line| !line.trim().is_empty());
    let mut threads: Vec<(String, Vec<String>)> = Vec::new();
    for line in call_graph {
        if is_thread(line) {
            threads.push((line.trim().to_string(), Vec::new()));
            continue;
        }
        if let Some((_, frames)) = threads.last_mut() {
            frames.push(line.to_string());
        }
    }
    threads
}

// The first child at each depth (sample puts the most seen first) down to the deepest frame, demangled
#[cfg(target_os = "macos")]
fn heaviest_path(frames: &[String]) -> Vec<String> {
    let mut path = Vec::new();
    let mut last_depth = 0;
    for line in frames {
        let Some(depth) = line.find(|letter: char| letter.is_ascii_digit()) else {
            break;
        };
        if depth <= last_depth && !path.is_empty() {
            break;
        }
        last_depth = depth;
        let text = line[depth..].split("  [0x").next().unwrap_or("");
        // "463 start  (in dyld) + 6688": the count, then the function
        let function = text.split_once(' ').map(|(_, rest)| rest).unwrap_or(text);
        let name = function.split("  (in ").next().unwrap_or(function);
        path.push(format!("{:#}", rustc_demangle::demangle(name)));
    }
    path
}

fn settings_folder() -> PathBuf {
    std::env::temp_dir().join(format!("ozden-db-check-{}", std::process::id()))
}

// The files the check exports (in the settings folder: deleted with it)
fn export_folder() -> PathBuf {
    settings_folder().join("export")
}

// The key of the user of the SSH server of the check (no passphrase; in the settings folder: deleted with it)
fn ssh_key_file() -> PathBuf {
    settings_folder().join("id_check")
}

// The socket of the SSH agent of the check (in the settings folder: deleted with it)
#[cfg(unix)]
fn ssh_agent_socket() -> PathBuf {
    settings_folder().join("agent.sock")
}

fn end_check(app: &tauri::AppHandle, payload: &str) {
    let _ = fs::remove_dir_all(settings_folder());

    let Ok(report) = serde_json::from_str::<Report>(payload) else {
        println!("FAIL the report of the page could not be read: {payload}");
        app.exit(1);
        return;
    };
    for line in &report.lines {
        println!("{line}");
    }
    if report.failed == 0 {
        println!("WINDOW CHECK: ALL PASS");
    } else {
        println!("WINDOW CHECK: {} FAILED", report.failed);
    }
    let app = app.clone();
    // WHY a thread: the event of the page comes on one of the runtime, which can not wait for the servers
    std::thread::spawn(move || {
        let left = tauri::async_runtime::block_on(leave_runs_behind(&app));
        match &left {
            Ok(()) => println!("PASS an UPDATE runs on each server while the app ends"),
            Err(error) => {
                println!("FAIL an UPDATE runs on each server while the app ends: {error}")
            }
        }
        let is_passed = report.failed == 0 && left.is_ok();
        app.exit(if is_passed { 0 } else { 1 });
    });
}

/// An UPDATE of 10 seconds that runs on each server when the app ends (main.rs closes the connections then). tests.yml
/// asks afterwards whether a row was changed: what_ran_when_the_app_ended_was_stopped of core/tests/saves.rs
async fn leave_runs_behind(app: &tauri::AppHandle) -> Result<(), String> {
    let servers = [
        (
            "mysql",
            std::env::var("OZDEN_DB_TEST_MYSQL").unwrap_or_else(|_| DEFAULT_SERVER.to_string()),
            "DROP DATABASE IF EXISTS ozden_safety_end; CREATE DATABASE ozden_safety_end; \
             CREATE TABLE ozden_safety_end.log (n INT)",
            "UPDATE ozden_safety_end.log SET n = 1 WHERE SLEEP(0.1) = 0",
            "SELECT count(*) FROM information_schema.processlist WHERE info LIKE 'UPDATE ozden_safety_end%'",
        ),
        (
            "postgres",
            std::env::var("OZDEN_DB_TEST_POSTGRES").unwrap_or_else(|_| DEFAULT_POSTGRES.to_string()),
            "DROP SCHEMA IF EXISTS ozden_safety_end CASCADE; CREATE SCHEMA ozden_safety_end; \
             CREATE TABLE ozden_safety_end.log (n INT)",
            "UPDATE ozden_safety_end.log SET n = 1 WHERE pg_sleep(0.1) IS NOT NULL",
            "SELECT count(*) FROM pg_stat_activity WHERE query LIKE 'UPDATE ozden_safety_end%' AND state = 'active'",
        ),
    ];
    for (kind, server, made, update, asked) in servers {
        let (host, port) = server.split_once(':').ok_or("host:port")?;
        let user = if kind == "mysql" { "root" } else { "postgres" };
        let database = if kind == "mysql" { "" } else { "ozden_test" };
        let settings = serde_json::json!({
            "kind": kind, "host": host, "port": port.parse::<u16>().unwrap_or_default(), "user": user,
            "file": "", "database": database, "useTls": false, "ssh": null, "readOnly": false,
        });
        let settings = serde_json::from_value(settings).map_err(|error| error.to_string())?;
        let (secrets, trust) = (Secrets::default(), SshTrust::default());
        let opened = ozden_db_core::connect(&settings, &secrets, &trust).await?;
        let driver: Arc<dyn Driver> = Arc::from(opened);
        let rows = vec!["(0)"; 100].join(", ");
        let made = format!("{made}; INSERT INTO ozden_safety_end.log VALUES {rows}");
        if let Some(error) = driver.run_query("", &made, true).await?.error {
            return Err(error);
        }
        app.state::<OpenConnections>().add(driver.clone())?;
        let runner = driver.clone();
        tauri::async_runtime::spawn(
            async move { runner.run_in_session("tab", "", update, true).await },
        );
        std::thread::sleep(LEFT_RUN_WAIT);
        let running = driver.run_query("", asked, true).await?;
        let count = running
            .results
            .first()
            .map(|result| result.rows[0][0].clone());
        if count != Some(CellValue::Text("1".to_string())) {
            return Err(format!("{kind}: {count:?} of them run"));
        }
    }
    Ok(())
}

// The Quit of the menu pressed (menu.rs): the page must ask before the window closes. The page is told first if the
// menu of the app holds that Quit and no Quit of the system (on macOS; the other systems have no menu of the app).
fn press_quit(app: &tauri::AppHandle) {
    let answer = serde_json::json!({
        "isMac": cfg!(target_os = "macos"),
        "hasOwnQuit": has_own_quit(app),
    });
    let _ = app.emit("check-quit-menu", answer);
    let event = MenuEvent {
        id: MenuId::new(crate::menu::QUIT_ID),
    };
    crate::menu::on_event(app, event);
}

fn has_own_quit(app: &tauri::AppHandle) -> bool {
    let Some(menu) = app.menu() else {
        return false;
    };
    let mut has_own = false;
    for item in menu.items().unwrap_or_default() {
        let MenuItemKind::Submenu(submenu) = item else {
            continue;
        };
        for inner in submenu.items().unwrap_or_default() {
            if inner.id() == crate::menu::QUIT_ID {
                has_own = true;
            }
            let MenuItemKind::Predefined(predefined) = inner else {
                continue;
            };
            if predefined.text().unwrap_or_default().starts_with("Quit") {
                return false;
            }
        }
    }
    has_own
}

// A line of the page (a JSON text): kept for the time limit
fn keep_line(payload: &str) {
    LINE_SEEN.store(millis_since_start(), Ordering::Relaxed);
    let line = serde_json::from_str::<String>(payload).unwrap_or_else(|_| payload.to_string());
    LINES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .push(line.clone());
    // WHY: a command that never answers waits somewhere in our code (a lock, SQLite), seen only while it waits
    #[cfg(target_os = "macos")]
    if line.contains("FAIL waited") && !SAMPLED_AT_FAIL.swap(true, Ordering::SeqCst) {
        std::thread::spawn(move || {
            println!(
                "STACK at {:.1} s: {line}",
                millis_since_start() as f64 / 1000.0
            );
            for stack_line in sample_stacks() {
                println!("STACK {stack_line}");
            }
        });
    }
}

// WHY the lines and the wait: a hang on a runner of CI (once, 2026-12-07) showed no step at all; now the steps that
// passed, the until() that waits and the commands of Rust not answered are printed
fn stop_at_the_time_limit(app: &tauri::AppHandle) {
    std::thread::sleep(TIME_LIMIT);
    let _ = app.emit("check-time-limit", ());
    std::thread::sleep(WAIT_ANSWER);
    let now = millis_since_start();
    println!(
        "TIMES at {:.1} s: the main thread ran its last beat at {:.1} s, the page sent its last line at {:.1} s",
        now as f64 / 1000.0,
        MAIN_THREAD_SEEN.load(Ordering::Relaxed) as f64 / 1000.0,
        LINE_SEEN.load(Ordering::Relaxed) as f64 / 1000.0
    );
    let _ = fs::remove_dir_all(settings_folder());
    let lines = LINES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone();
    for line in &lines {
        println!("{line}");
    }
    let failed = lines.iter().filter(|line| line.starts_with("FAIL")).count();
    println!(
        "FAIL the page did not answer in {} seconds",
        TIME_LIMIT.as_secs()
    );
    println!("WINDOW CHECK: {} FAILED", failed + 1);
    std::process::exit(1);
}
