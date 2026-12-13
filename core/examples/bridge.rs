// Bismillah
//
// bridge.rs - Ozden DB v0.4
// THE PAGE WITHOUT ITS WINDOW: a small HTTP server of 127.0.0.1 that gives the files of ui/ and answers the commands
// of the page with the drivers of the core, as src-tauri/src/connections.rs does in the app. checks/random-user/
// plays the page in a Chrome without a window through it, thousands of steps against the test servers. It is a tool
// of the tests: it keeps no password, and it answers only this computer.
//     cargo run -p ozden-db-core --example bridge -- <port> <page size>
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

#[path = "../tests/common/cable.rs"]
mod cable;

use cable::{Cable, CutAt};
use ozden_db_core::{
    connect, CellEdit, ConnectionSettings, Driver, ForeignKey, Secrets, SshTrust, TableEdits,
};
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};

const UI_FOLDER: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../ui");
/// The line of ui/table-tab.js that says how many rows a page has: a small page makes more pages of a small table
const PAGE_SIZE_LINE: &str = "const TABLE_PAGE_SIZE = 500;";
const START_BYTES: usize = 16;

#[derive(Default)]
struct Bridge {
    page_size: u64,
    last: AtomicU64,
    drivers: Mutex<HashMap<u64, Arc<dyn Driver>>>,
    /// What the app keeps in its files, by the client and the name of the thing
    kept: Mutex<HashMap<String, Value>>,
    files: Mutex<HashMap<String, Arc<Vec<u8>>>>,
    /// The networks between the app and its servers, by their port
    cables: Mutex<HashMap<u16, Cable>>,
}

type Answer = Result<Value, String>;

fn arg<T: DeserializeOwned>(args: &Value, name: &str) -> Result<T, String> {
    serde_json::from_value(args.get(name).cloned().unwrap_or(Value::Null))
        .map_err(|error| format!("bridge: the argument {name}: {error}"))
}

fn json_of<T: Serialize>(answer: T) -> Answer {
    serde_json::to_value(answer).map_err(|error| error.to_string())
}

impl Bridge {
    fn next(&self) -> u64 {
        self.last.fetch_add(1, Ordering::SeqCst) + 1
    }

    fn driver(&self, args: &Value) -> Result<Arc<dyn Driver>, String> {
        let handle: u64 = arg(args, "handle")?;
        let drivers = self.drivers.lock().unwrap();
        let driver = drivers.get(&handle).cloned();
        driver.ok_or_else(|| "The connection is closed: open it again.".to_string())
    }

    async fn open(&self, settings: &ConnectionSettings) -> Answer {
        let driver: Arc<dyn Driver> =
            Arc::from(connect(settings, &Secrets::default(), &SshTrust::default()).await?);
        let version = driver.server_version();
        let handle = self.next();
        self.drivers.lock().unwrap().insert(handle, driver);
        Ok(json!({ "handle": handle, "serverVersion": version }))
    }

    fn fill(&self, edits: &mut TableEdits) {
        let files = self.files.lock().unwrap();
        let changed = edits.updates.iter_mut().flat_map(|row| &mut row.values);
        let cells: Vec<&mut CellEdit> = changed.chain(edits.inserts.iter_mut().flatten()).collect();
        for cell in cells {
            if let Some(token) = &cell.file {
                cell.bytes = files.get(token).cloned();
            }
        }
    }

    /// The files of the app: the connections, the tabs, the history, the choices
    fn keep(&self, client: &str, command: &str, args: &Value) -> Option<Answer> {
        let mut kept = self.kept.lock().unwrap();
        let list = format!("{client} connections");
        let tabs_of = |id: &Value| format!("{client} tabs {id}");
        Some(match command {
            "list_connections" => Ok(kept.get(&list).cloned().unwrap_or(json!([]))),
            "save_connection" => {
                let mut connection = args["connection"].clone();
                if connection["id"].as_str().unwrap_or_default().is_empty() {
                    connection["id"] = json!(format!("c{}", self.next()));
                }
                let saved = kept
                    .entry(list)
                    .or_insert(json!([]))
                    .as_array_mut()
                    .unwrap();
                saved.retain(|other| other["id"] != connection["id"]);
                saved.push(connection.clone());
                Ok(connection)
            }
            "load_tabs" => Ok(kept
                .get(&tabs_of(&args["connectionId"]))
                .cloned()
                .unwrap_or(json!({ "tabs": [], "active": 0 }))),
            "save_tabs" => {
                kept.insert(tabs_of(&args["connectionId"]), args["saved"].clone());
                Ok(json!([]))
            }
            "list_history" | "take_opened_files" => Ok(json!([])),
            "add_history" | "clear_history" | "save_preferences" | "remember_open_connection" => {
                Ok(Value::Null)
            }
            _ => return None,
        })
    }

    async fn answer(&self, client: &str, command: &str, args: &Value) -> Answer {
        if let Some(answer) = self.keep(client, command, args) {
            return answer;
        }
        match command {
            "open_connection" => {
                let list = self.keep(client, "list_connections", args).unwrap()?;
                let saved = list.as_array().unwrap().iter();
                let mut found = saved.filter(|connection| connection["id"] == args["id"]);
                let connection = found.next().ok_or("bridge: no such connection")?.clone();
                return self
                    .open(&serde_json::from_value(connection).map_err(|error| error.to_string())?)
                    .await;
            }
            // The test itself: a connection past the page, and the bytes of a chosen file
            "bridge_open" => return self.open(&arg(args, "settings")?).await,
            "bridge_new_file" => {
                let file = std::env::temp_dir().join(arg::<String>(args, "name")?);
                let _ = std::fs::remove_file(&file);
                let file = file.to_string_lossy().to_string();
                ozden_db_core::create_sqlite_file(&file)?;
                return json_of(file);
            }
            // A network of its own for an app: { port } to connect to in place of the server
            "bridge_cable" => {
                let server = format!(
                    "{}:{}",
                    arg::<String>(args, "host")?,
                    arg::<u16>(args, "port")?
                );
                let cable = Cable::to(server).await;
                let port = cable.port;
                self.cables.lock().unwrap().insert(port, cable);
                return json_of(port);
            }
            // at: "before" or "after" the server does the next COMMIT, or "mend"
            "bridge_cut" => {
                let cables = self.cables.lock().unwrap();
                let cable = cables
                    .get(&arg(args, "port")?)
                    .ok_or("bridge: no such cable")?;
                let stays_cut = args["staysCut"].as_bool().unwrap_or(false);
                match args["at"].as_str().unwrap_or_default() {
                    "before" => cable.cut_at_commit(CutAt::BeforeCommit, stays_cut),
                    "after" => cable.cut_at_commit(CutAt::AfterCommit, stays_cut),
                    _ => cable.mend(),
                }
                return Ok(Value::Null);
            }
            "bridge_keep_file" => {
                let bytes: Vec<u8> = arg(args, "bytes")?;
                let token = format!("file-{}", self.next());
                let start = &bytes[..bytes.len().min(START_BYTES)];
                let hex: String = start.iter().map(|byte| format!("{byte:02X}")).collect();
                let size = bytes.len();
                let mut files = self.files.lock().unwrap();
                files.insert(token.clone(), Arc::new(bytes));
                return Ok(json!({ "token": token, "name": "a.bin", "binary": size, "hex": hex }));
            }
            "close_connection" => {
                let handle: u64 = arg(args, "handle")?;
                let driver = self.drivers.lock().unwrap().remove(&handle);
                if let Some(driver) = driver {
                    driver.close().await;
                }
                return Ok(Value::Null);
            }
            _ => {}
        }
        let driver = self.driver(args)?;
        let database = args["database"].as_str().unwrap_or_default();
        let table = args["table"].as_str().unwrap_or_default();
        let session = args["session"].as_str().unwrap_or_default();
        match command {
            "tree_children" => json_of(driver.children(&arg::<Vec<String>>(args, "path")?).await?),
            "table_page" => json_of(driver.table_page(&arg(args, "request")?).await?),
            "table_structure" => json_of(driver.table_structure(database, table).await?),
            "database_columns" => json_of(driver.database_columns(database).await?),
            "database_foreign_keys" => json_of(driver.database_foreign_keys(database).await?),
            "page_sql" => json_of(driver.page_sql(&arg(args, "request")?).await?),
            "row_filter" => {
                let values = arg::<Vec<_>>(args, "values")?;
                json_of(match arg::<Option<ForeignKey>>(args, "key")? {
                    Some(key) => driver.link_filter(&key, &values)?,
                    None => driver.row_filter(&arg::<Vec<String>>(args, "columns")?, &values)?,
                })
            }
            "search_filter" => json_of(driver.search_filter(
                &arg::<Vec<String>>(args, "columns")?,
                args["text"].as_str().unwrap_or_default(),
            )?),
            "value_filter" => json_of(driver.value_filter(
                args["filter"].as_str().unwrap_or_default(),
                args["column"].as_str().unwrap_or_default(),
                args["typeName"].as_str().unwrap_or_default(),
                &arg(args, "value")?,
            )?),
            "filter_text" => json_of(driver.filter_text(
                &arg::<Vec<_>>(args, "columns")?,
                &arg::<Vec<_>>(args, "rows")?,
            )),
            "filter_rows" => json_of(driver.filter_rows(
                &arg::<Vec<_>>(args, "columns")?,
                args["filter"].as_str().unwrap_or_default(),
            )),
            "column_values" => json_of(driver.column_values(&arg(args, "request")?).await?),
            "save_changes" => {
                let mut edits: TableEdits = arg(args, "edits")?;
                self.fill(&mut edits);
                json_of(driver.save_changes(database, table, &edits).await?)
            }
            "save_sql" => {
                let mut edits: TableEdits = arg(args, "edits")?;
                self.fill(&mut edits);
                json_of(driver.save_sql(database, table, &edits).await?)
            }
            "schema_sql" => json_of(
                driver
                    .schema_sql(database, table, &arg(args, "change")?)
                    .await?,
            ),
            "change_schema" => json_of(
                driver
                    .change_schema(database, table, &arg(args, "change")?)
                    .await?,
            ),
            "run_query" => {
                let sql = args["sql"].as_str().unwrap_or_default();
                let is_allowed = args["allowEveryRow"].as_bool().unwrap_or(false);
                match session {
                    "" => json_of(driver.run_query(database, sql, is_allowed).await?),
                    key => json_of(
                        driver
                            .run_in_session(key, database, sql, is_allowed)
                            .await?,
                    ),
                }
            }
            "cancel_query" => json_of(driver.cancel_query(session).await?),
            "close_query_session" => {
                driver.close_session(session).await;
                Ok(Value::Null)
            }
            _ => Err(format!("bridge: no command {command}")),
        }
    }
}

// *** HTTP: one request a connection

fn file_type(path: &str) -> &'static str {
    match path.rsplit('.').next().unwrap_or_default() {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "css" => "text/css",
        "png" => "image/png",
        "svg" => "image/svg+xml",
        "woff2" => "font/woff2",
        _ => "application/octet-stream",
    }
}

fn read_ui_file(bridge: &Bridge, path: &str) -> Option<Vec<u8>> {
    let is_outside = path.split('/').any(|part| part == "..");
    if is_outside {
        return None;
    }
    let bytes = std::fs::read(PathBuf::from(UI_FOLDER).join(path)).ok()?;
    if path != "table-tab.js" {
        return Some(bytes);
    }
    let text = String::from_utf8(bytes).ok()?;
    assert!(
        text.contains(PAGE_SIZE_LINE),
        "ui/table-tab.js has no line {PAGE_SIZE_LINE}"
    );
    let line = format!("const TABLE_PAGE_SIZE = {};", bridge.page_size);
    Some(text.replace(PAGE_SIZE_LINE, &line).into_bytes())
}

async fn serve(bridge: Arc<Bridge>, stream: TcpStream) -> std::io::Result<()> {
    let mut stream = BufReader::new(stream);
    let mut first = String::new();
    stream.read_line(&mut first).await?;
    let mut size = 0;
    loop {
        let mut line = String::new();
        if stream.read_line(&mut line).await? <= 2 {
            break;
        }
        if let Some(text) = line.to_lowercase().strip_prefix("content-length:") {
            size = text.trim().parse().unwrap_or(0);
        }
    }
    let mut body = vec![0; size];
    stream.read_exact(&mut body).await?;
    let path = first.split(' ').nth(1).unwrap_or("/");
    let path = path.split('?').next().unwrap_or_default();
    let (status, kind, bytes) = if path == "/invoke" {
        let request: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
        let client = request["client"].as_str().unwrap_or_default();
        let command = request["command"].as_str().unwrap_or_default();
        let answer = match bridge.answer(client, command, &request["args"]).await {
            Ok(answer) => json!({ "answer": answer }),
            Err(error) => json!({ "error": error }),
        };
        (
            "200 OK",
            "application/json",
            answer.to_string().into_bytes(),
        )
    } else {
        match read_ui_file(&bridge, path.trim_start_matches('/')) {
            Some(bytes) => ("200 OK", file_type(path), bytes),
            None => ("404 Not Found", "text/plain", Vec::new()),
        }
    };
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        bytes.len()
    );
    stream.write_all(head.as_bytes()).await?;
    stream.write_all(&bytes).await?;
    stream.flush().await
}

#[tokio::main]
async fn main() {
    let mut args = std::env::args().skip(1);
    let port = args.next().unwrap_or_else(|| "8794".to_string());
    let page_size = args.next().and_then(|size| size.parse().ok()).unwrap_or(8);
    let bridge = Arc::new(Bridge {
        page_size,
        ..Bridge::default()
    });
    let listener = TcpListener::bind(format!("127.0.0.1:{port}"))
        .await
        .expect("a free port");
    println!("bridge: http://127.0.0.1:{port}/index.html");
    loop {
        if let Ok((stream, _)) = listener.accept().await {
            tokio::spawn(serve(bridge.clone(), stream));
        }
    }
}
