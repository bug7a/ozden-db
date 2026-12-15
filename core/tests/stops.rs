// Bismillah
//
// stops.rs - Ozden DB v0.4
// WHAT IS STOPPED WRITES NO MORE, also when it is not alone: the scripts of all the tabs of a connection that closes
// (the end of the app closes them all), a KILL of MySQL while pages of tables fill the pool, and a script whose SQLite
// file is held by another program when the tab opens it or reads the plan of a statement; a statement of PostgreSQL that
// waits for the lock of another tab when its connection closes (a slow wire holds back its cancel).
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use ozden_db_core::{
    connect, create_sqlite_file, CellValue, ConnectionSettings, Driver, PageRequest, QueryRun,
    Secrets, SshTrust, TablePage,
};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;

/// The kinds that are reached over a network
const SERVERS: &[&str] = &["mysql", "postgres"];
/// The time the scripts of a test get to start on the server
const STARTING: Duration = Duration::from_millis(300);
/// The connections of the pool of the MySQL driver (MAX_CONNECTIONS of mysql.rs)
const MYSQL_POOL: usize = 4;
/// The condition of a page of a table of one row that is read for 5 s
const SLOW_PAGE_FILTER: &str = "SLEEP(5) = 0";
/// How long the end of the app waits for its connections (END_LIMIT of src-tauri/src/connections.rs)
const END_LIMIT: Duration = Duration::from_secs(3);
/// An UPDATE of 60 rows that takes 4.8 s
const LONG_UPDATE: &str = "UPDATE tasks SET v = 7 + SLEEP(0.08)";
const UPDATE_ROWS: u32 = 60;
/// The ways a script is stopped
const WAYS: &[&str] = &["a Stop", "a closed tab", "a closed connection"];
/// How long another program holds the SQLite file after the stop of a script that waits for it
const HELD_AFTER_THE_STOP: Duration = Duration::from_millis(200);
/// How long the slow wire holds what it is told to hold
const HOLD: Duration = Duration::from_millis(500);
/// The start of a cancel request of PostgreSQL, before its process id: its length (16) and its code (80877102)
const PG_CANCEL_START: [u8; 8] = [0, 0, 0, 16, 0x04, 0xD2, 0x16, 0x2E];
/// One way of a wire to a server far away (200 ms a round trip), and how long it holds the cancel of the waiting tab
const FAR: Duration = Duration::from_millis(100);
const FAR_HOLD: Duration = Duration::from_millis(100);
/// A login on a slow server (an SSH tunnel, a slow TLS)
const SLOW_LOGIN: Duration = Duration::from_secs(2);
/// The logins of the KILLs of a close of two queries: one quick, one slow (a test of each: the slow one comes after the
/// lock of the other session goes, or after the 3 s of the end of the app)
const UNEVEN_LOGINS: &[Duration] = &[Duration::from_millis(50), Duration::from_millis(1200)];
const UNEVEN_LOGINS_AT_THE_END: &[Duration] =
    &[Duration::from_millis(50), Duration::from_millis(3600)];
/// When the other session lets its rows go, after the close began
const LET_GO_AFTER: Duration = Duration::from_millis(650);
/// How long a connection the wire cuts waits for it: the other KILL of the close is answered, and its connection has
/// ended, by then
const CUT_AFTER: Duration = Duration::from_millis(300);
/// The logins of a close whose first connection is cut: the other one comes after the end of the app, a new one at once
const CUT_AND_SLOW_LOGINS: &[Duration] =
    &[Duration::ZERO, Duration::from_millis(3600), Duration::ZERO];

/// A routine that takes 1 s, and 2 s more after its first cancel (it catches the cancel, as a routine of a person may):
/// the script cancelled first ends long after the other one
const SLOW_WHEN_STOPPED_POSTGRES: &str = "CREATE FUNCTION slow_when_stopped() RETURNS void \
     LANGUAGE plpgsql AS $$ \
     DECLARE ends timestamptz := clock_timestamp() + interval '1 second'; stops int := 0; \
     BEGIN LOOP \
     BEGIN \
     WHILE clock_timestamp() < ends LOOP PERFORM pg_sleep(0.02); END LOOP; \
     RETURN; \
     EXCEPTION WHEN query_canceled THEN \
     IF stops = 0 THEN ends := ends + interval '2 seconds'; stops := 1; END IF; \
     END; \
     END LOOP; END $$";

struct Place {
    settings: ConnectionSettings,
    driver: Box<dyn Driver>,
    /// The database (MySQL), the schema (PostgreSQL) or "main"
    name: String,
}

async fn open(settings: &ConnectionSettings) -> Box<dyn Driver> {
    match connect(settings, &Secrets::default(), &SshTrust::default()).await {
        Ok(driver) => driver,
        Err(error) => panic!(
            "The test server of {} does not answer ({error}). Start it: ./tools/test-{}.sh start",
            settings.kind, settings.kind
        ),
    }
}

/// A place of its own for a test, empty: a database of the test server of MySQL, a schema of the one of PostgreSQL, a
/// SQLite file in the folder for temporary files
async fn make_place(kind: &str, test: &str) -> Place {
    let (variable, server, user, database) = match kind {
        "mysql" => ("OZDEN_DB_TEST_MYSQL", "127.0.0.1:3307", "root", ""),
        "postgres" => (
            "OZDEN_DB_TEST_POSTGRES",
            "127.0.0.1:5433",
            "postgres",
            "ozden_test",
        ),
        _ => ("", "127.0.0.1:0", "", ""),
    };
    let server = std::env::var(variable).unwrap_or_else(|_| server.to_string());
    let (host, port) = server.split_once(':').expect("host:port");
    let mut settings = ConnectionSettings {
        kind: kind.to_string(),
        host: host.to_string(),
        port: port.parse().expect("a port number"),
        user: user.to_string(),
        file: String::new(),
        database: database.to_string(),
        use_tls: false,
        ssh: None,
        read_only: false,
    };
    if kind == "sqlite" {
        let file = std::env::temp_dir().join(format!("ozden-db-test-{test}.sqlite"));
        let _ = std::fs::remove_file(&file);
        settings.file = file.to_string_lossy().to_string();
        create_sqlite_file(&settings.file).expect("a new file");
        let driver = open(&settings).await;
        return Place {
            settings,
            driver,
            name: "main".to_string(),
        };
    }
    if kind == "postgres" {
        // WHY its error is not looked at: the database is there already, or the next line says it is not
        let server = ConnectionSettings {
            database: "postgres".to_string(),
            ..settings.clone()
        };
        let driver = open(&server).await;
        let _ = driver
            .run_query("", "CREATE DATABASE ozden_test", false)
            .await;
        driver.close().await;
    }
    let name = format!("ozden_safety_{test}");
    let driver = open(&settings).await;
    let sql = match kind {
        "mysql" => format!("DROP DATABASE IF EXISTS {name}; CREATE DATABASE {name}"),
        _ => format!("DROP SCHEMA IF EXISTS {name} CASCADE; CREATE SCHEMA {name}"),
    };
    let run = driver.run_query("", &sql, true).await.unwrap();
    assert_eq!(run.error, None, "{sql}");
    Place {
        settings,
        driver,
        name,
    }
}

impl Place {
    async fn run(&self, sql: &str) {
        let run = self.driver.run_query(&self.name, sql, true).await.unwrap();
        assert_eq!(run.error, None, "{sql}");
    }

    /// The first value of each row of a SELECT
    async fn rows(&self, sql: &str) -> Vec<String> {
        let run = self.driver.run_query(&self.name, sql, true).await.unwrap();
        assert_eq!(run.error, None, "{sql}");
        let text_of = |row: &Vec<CellValue>| match &row[0] {
            CellValue::Text(text) => text.clone(),
            other => format!("{other:?}"),
        };
        run.results[0].rows.iter().map(text_of).collect()
    }

    async fn close(self) {
        match self.settings.kind.as_str() {
            "mysql" => self.run(&format!("DROP DATABASE {}", self.name)).await,
            "postgres" => {
                self.run(&format!("DROP SCHEMA {} CASCADE", self.name))
                    .await
            }
            _ => {}
        }
        self.driver.close().await;
        if !self.settings.file.is_empty() {
            let _ = std::fs::remove_file(&self.settings.file);
        }
    }
}

/// The script of an SQL tab, run on driver while the test goes on (a statement of every row is not asked about)
fn run_in_tab(
    driver: &Arc<dyn Driver>,
    tab: &str,
    place: &Place,
    sql: String,
) -> JoinHandle<QueryRun> {
    run_asked_in_tab(driver, tab, place, sql, true)
}

/// run_in_tab; allow_every_row false: an UPDATE or a DELETE is asked first whether it changes every row
fn run_asked_in_tab(
    driver: &Arc<dyn Driver>,
    tab: &str,
    place: &Place,
    sql: String,
    allow_every_row: bool,
) -> JoinHandle<QueryRun> {
    let (driver, tab, name) = (driver.clone(), tab.to_string(), place.name.clone());
    tokio::spawn(async move {
        driver
            .run_in_session(&tab, &name, &sql, allow_every_row)
            .await
            .unwrap()
    })
}

/// Pages of a table of one row that fill the pool of the MySQL driver for 5 s (as tabs of big tables read at once)
fn fill_the_pool(
    driver: &Arc<dyn Driver>,
    place: &Place,
) -> Vec<JoinHandle<Result<TablePage, String>>> {
    let page = |number: usize| PageRequest {
        database: place.name.clone(),
        table: "items".to_string(),
        filter: SLOW_PAGE_FILTER.to_string(),
        order_by: String::new(),
        descending: false,
        offset: 0,
        limit: 50,
        known_total: None,
        cancel_key: format!("page-{number}"),
        skip_count: true,
        listed_for: None,
    };
    let read = |request: PageRequest| {
        let driver = driver.clone();
        tokio::spawn(async move { driver.table_page(&request).await })
    };
    (0..MYSQL_POOL).map(page).map(read).collect()
}

/// Two tabs run a script that deletes a row and commits, and the connection closes (as at the end of the app): neither
/// may go on to its DELETE. WHY a cancel that takes a while: one that frees a lock lets the script that waited for it go
/// on at once, and the other tab must be stopped by then. PostgreSQL: a routine that catches its first cancel; MySQL: a
/// pool that pages of tables fill
#[tokio::test]
async fn a_closed_connection_stops_its_scripts_at_once() {
    let mut wrong = Vec::new();
    for kind in SERVERS {
        let place = make_place(kind, "stops_all").await;
        place
            .run("CREATE TABLE tasks (id INT PRIMARY KEY); INSERT INTO tasks VALUES (1), (2)")
            .await;
        let driver: Arc<dyn Driver> = Arc::from(open(&place.settings).await);
        let (slow, pages) = match *kind {
            "mysql" => {
                place
                    .run("CREATE TABLE items (id INT PRIMARY KEY); INSERT INTO items VALUES (1)")
                    .await;
                ("DO SLEEP(1)", fill_the_pool(&driver, &place))
            }
            _ => {
                place.run(SLOW_WHEN_STOPPED_POSTGRES).await;
                ("SELECT slow_when_stopped()", Vec::new())
            }
        };
        let script = |id: u32| {
            format!("START TRANSACTION; {slow}; DELETE FROM tasks WHERE id = {id}; COMMIT")
        };
        let first = run_in_tab(&driver, "tab-1", &place, script(1));
        let second = run_in_tab(&driver, "tab-2", &place, script(2));
        tokio::time::sleep(STARTING).await;
        let is_running = |page: &JoinHandle<_>| !page.is_finished();
        assert!(pages.iter().all(is_running), "{kind}: a page");
        assert!(!first.is_finished() && !second.is_finished(), "{kind}");
        driver.close().await;
        let runs = [first.await.unwrap(), second.await.unwrap()];
        let rows = place.rows("SELECT id FROM tasks ORDER BY id").await;
        if rows != ["1", "2"] {
            let ends: Vec<_> = runs.iter().map(|run| (&run.error, run.millis)).collect();
            wrong.push(format!(
                "{kind}: the rows {rows:?}, the runs (error, ms) {ends:?}"
            ));
        }
        for page in pages {
            let _ = page.await;
        }
        place.close().await;
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// An UPDATE runs in an SQL tab while pages of tables fill the pool, and the app ends: its KILL must reach the server in
/// the time the end of the app gives. WHY: a server runs the statement of a client that is gone to its end
#[tokio::test]
async fn the_stop_at_the_end_of_the_app_does_not_wait_for_the_pool() {
    let place = make_place("mysql", "stops_pool").await;
    let values: Vec<String> = (1..=UPDATE_ROWS).map(|id| format!("({id}, 0)")).collect();
    place
        .run(&format!(
            "CREATE TABLE tasks (id INT PRIMARY KEY, v INT); INSERT INTO tasks VALUES {}; \
             CREATE TABLE items (id INT PRIMARY KEY); INSERT INTO items VALUES (1)",
            values.join(", ")
        ))
        .await;
    let driver: Arc<dyn Driver> = Arc::from(open(&place.settings).await);
    let update = run_in_tab(&driver, "tab", &place, LONG_UPDATE.to_string());
    let pages = fill_the_pool(&driver, &place);
    tokio::time::sleep(STARTING).await;
    assert!(pages.iter().all(|page| !page.is_finished()), "a page");
    assert!(!update.is_finished());
    // (what is not done at the limit is dropped: the app ends)
    let _ = tokio::time::timeout(END_LIMIT, driver.close()).await;
    let update = update.await.unwrap();
    let changed = place.rows("SELECT count(*) FROM tasks WHERE v <> 0").await;
    assert_eq!(changed, ["0"], "the UPDATE ran on: {:?}", update.error);
    for page in pages {
        let _ = page.await;
    }
    place.close().await;
}

/// Another program holds the SQLite file of place (BEGIN EXCLUSIVE: nobody reads it)
async fn hold_the_file(place: &Place) {
    let held = place
        .driver
        .run_in_session("other", "main", "BEGIN EXCLUSIVE", true);
    assert!(held.await.unwrap().in_transaction);
}

/// Stops the script of "tab" in a way of WAYS while the file is held, and lets the file go after the stop; the answer
/// of a Stop (a closed tab or connection says nothing)
async fn stop_and_let_go(
    way: &str,
    driver: &Arc<dyn Driver>,
    place: &Place,
) -> Result<bool, String> {
    let let_go = async {
        tokio::time::sleep(HELD_AFTER_THE_STOP).await;
        let ended = place
            .driver
            .run_in_session("other", "main", "ROLLBACK", true);
        assert_eq!(ended.await.unwrap().error, None, "{way}");
    };
    match way {
        "a Stop" => tokio::join!(driver.cancel_query("tab"), let_go).0,
        "a closed tab" => {
            tokio::join!(driver.close_session("tab"), let_go);
            Ok(true)
        }
        _ => {
            tokio::join!(driver.close(), let_go);
            Ok(true)
        }
    }
}

/// The first run of a tab opens its SQLite file, and waits there while another program holds the file (BEGIN EXCLUSIVE);
/// the script is stopped then, and the file is let go after the stop: no statement of the script may run
#[tokio::test]
async fn a_script_that_waits_to_open_its_file_is_stopped() {
    let mut wrong = Vec::new();
    let place = make_place("sqlite", "stops_opening").await;
    place
        .run("CREATE TABLE tasks (id INTEGER PRIMARY KEY)")
        .await;
    let script = "BEGIN; DELETE FROM tasks WHERE id = 1; INSERT INTO tasks VALUES (2); COMMIT";
    for way in WAYS {
        place
            .run("DELETE FROM tasks; INSERT INTO tasks VALUES (1)")
            .await;
        // (before the file is held: a connection reads the file when it opens)
        let driver: Arc<dyn Driver> = Arc::from(open(&place.settings).await);
        hold_the_file(&place).await;
        let run = run_in_tab(&driver, "tab", &place, script.to_string());
        tokio::time::sleep(STARTING).await;
        assert!(!run.is_finished(), "{way}: the file is held");
        let answer = stop_and_let_go(way, &driver, &place).await;
        let run = run.await.unwrap();
        let rows = place.rows("SELECT id FROM tasks").await;
        if answer != Ok(true) || rows != ["1"] || run.error.is_none() {
            wrong.push(format!(
                "{way}: {answer:?}, the rows {rows:?}, {:?}",
                run.error
            ));
        }
        driver.close().await;
    }
    place.close().await;
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A tab whose session is open runs a DELETE, which is asked first whether it changes every row: that ask reads the plan
/// of SQLite, and waits while another program holds the file. The script is stopped then, and the file let go after the
/// stop: no statement of the script may run
#[tokio::test]
async fn a_script_stopped_while_its_plan_waits_for_the_file_runs_nothing() {
    let mut wrong = Vec::new();
    let place = make_place("sqlite", "stops_plan").await;
    place
        .run("CREATE TABLE tasks (id INTEGER PRIMARY KEY)")
        .await;
    let script = "DELETE FROM tasks WHERE id = 1; INSERT INTO tasks VALUES (2)";
    for way in WAYS {
        place
            .run("DELETE FROM tasks; INSERT INTO tasks VALUES (1)")
            .await;
        let driver: Arc<dyn Driver> = Arc::from(open(&place.settings).await);
        let opened = driver.run_in_session("tab", "main", "SELECT * FROM tasks", false);
        assert_eq!(opened.await.unwrap().error, None, "{way}");
        hold_the_file(&place).await;
        let run = run_asked_in_tab(&driver, "tab", &place, script.to_string(), false);
        tokio::time::sleep(STARTING).await;
        assert!(!run.is_finished(), "{way}: the file is held");
        let answer = stop_and_let_go(way, &driver, &place).await;
        let run = run.await.unwrap();
        let rows = place.rows("SELECT id FROM tasks").await;
        let ran = run.results.len();
        if answer != Ok(true) || rows != ["1"] || ran > 0 || run.error.is_none() {
            wrong.push(format!(
                "{way}: {answer:?}, the rows {rows:?}, {ran} statements ran, {:?}",
                run.error
            ));
        }
        driver.close().await;
    }
    place.close().await;
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A statement of tab 1 that changes row 1 of waits and holds it for seconds. WHY the name of the place in the statements:
/// two tests run at once, and the server shows them by their text
fn holding_sql(place: &Place, seconds: u32) -> String {
    let name = &place.name;
    format!("UPDATE {name}.waits SET data = 9 WHERE id = 1 RETURNING pg_sleep({seconds})")
}

/// The script of tab 2, each statement saved by itself: its DELETE waits for the lock of tab 1
fn waiting_sql(place: &Place) -> String {
    let name = &place.name;
    format!("DELETE FROM {name}.waits WHERE id = 1; UPDATE {name}.waits SET data = data + 1 WHERE id = 2")
}

/// A port of 127.0.0.1 whose connections go on to the test server: each part of what goes either way arrives one_way
/// late, and what a client sends with the bytes it is told to hold arrives hold later. WHY: the cancel of one tab is made
/// to land after the cancel of another, also from a server far away
struct SlowWire {
    port: u16,
    held: Arc<Mutex<Vec<u8>>>,
    /// What the first connection that sends it is cut for, CUT_AFTER later, the bytes not passed on (cut_at)
    cut: Arc<Mutex<Vec<u8>>>,
    /// How late the next new connections come, in turn; the last one stays for the ones after (make_logins_late)
    late: Arc<Mutex<Vec<Duration>>>,
}

impl SlowWire {
    /// server: "host:port"
    async fn to(server: String, one_way: Duration, hold: Duration) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let held: Arc<Mutex<Vec<u8>>> = Arc::default();
        let cut: Arc<Mutex<Vec<u8>>> = Arc::default();
        let late: Arc<Mutex<Vec<Duration>>> = Arc::default();
        let (looked_at, cut_at, late_now) = (held.clone(), cut.clone(), late.clone());
        tokio::spawn(async move {
            while let Ok((near, _)) = listener.accept().await {
                let wire = Wire {
                    one_way,
                    hold,
                    held: looked_at.clone(),
                    cut: cut_at.clone(),
                };
                let late = next_late(&mut late_now.lock().unwrap());
                let server = server.clone();
                tokio::spawn(async move {
                    tokio::time::sleep(late).await;
                    carry_slowly(near, server, wire).await;
                });
            }
        });
        Self {
            port,
            held,
            cut,
            late,
        }
    }

    fn hold(&self, bytes: Vec<u8>) {
        *self.held.lock().unwrap() = bytes;
    }

    /// From now on the first connection that sends bytes is cut CUT_AFTER later, and they do not reach the server
    fn cut_at(&self, bytes: Vec<u8>) {
        *self.cut.lock().unwrap() = bytes;
    }

    /// From now on the new connections come late, the first late[0], the next late[1]... and the ones after the last as
    /// it (a slow login: an SSH tunnel, a slow TLS)
    fn make_logins_late(&self, late: &[Duration]) {
        *self.late.lock().unwrap() = late.to_vec();
    }
}

/// How late the next new connection comes (none: at once)
fn next_late(late: &mut Vec<Duration>) -> Duration {
    match late.len() {
        0 => Duration::ZERO,
        1 => late[0],
        _ => late.remove(0),
    }
}

/// How a slow wire carries a connection
struct Wire {
    one_way: Duration,
    hold: Duration,
    held: Arc<Mutex<Vec<u8>>>,
    cut: Arc<Mutex<Vec<u8>>>,
}

impl Wire {
    fn is_held(&self, sent: &[u8]) -> bool {
        has_bytes(sent, &self.held.lock().unwrap())
    }

    /// (once: the bytes sent again on another connection go through)
    fn is_cut(&self, sent: &[u8]) -> bool {
        let mut cut = self.cut.lock().unwrap();
        let is_cut = has_bytes(sent, &cut);
        if is_cut {
            cut.clear();
        }
        is_cut
    }
}

fn has_bytes(sent: &[u8], looked_for: &[u8]) -> bool {
    !looked_for.is_empty()
        && sent
            .windows(looked_for.len())
            .any(|part| part == looked_for)
}

async fn carry_slowly(near: TcpStream, server: String, wire: Wire) {
    let Ok(far) = TcpStream::connect(server).await else {
        return;
    };
    let (mut near_out, mut near_in) = near.into_split();
    let (mut far_out, mut far_in) = far.into_split();
    let answers = async {
        let mut bytes = vec![0; 64 * 1024];
        loop {
            let size = far_out.read(&mut bytes).await.unwrap_or(0);
            if size == 0 {
                return;
            }
            tokio::time::sleep(wire.one_way).await;
            if near_in.write_all(&bytes[..size]).await.is_err() {
                return;
            }
        }
    };
    let asks = async {
        let mut bytes = vec![0; 64 * 1024];
        loop {
            let size = near_out.read(&mut bytes).await.unwrap_or(0);
            if size == 0 {
                return;
            }
            let sent = &bytes[..size];
            if wire.is_cut(sent) {
                tokio::time::sleep(CUT_AFTER).await;
                return;
            }
            if wire.is_held(sent) {
                tokio::time::sleep(wire.hold).await;
            }
            tokio::time::sleep(wire.one_way).await;
            if far_in.write_all(sent).await.is_err() {
                return;
            }
        }
    };
    tokio::select! {
        _ = answers => {}
        _ = asks => {}
    }
}

/// What the cancel of the query of a connection of PostgreSQL sends: a cancel request with its process id
fn cancel_bytes(pid: u32) -> Vec<u8> {
    [PG_CANCEL_START.as_slice(), &pid.to_be_bytes()].concat()
}

/// The process id of the connection whose DELETE of waiting_sql() waits for its lock on the server
async fn waiting_id(place: &Place) -> u32 {
    let sql = format!(
        "SELECT pid FROM pg_stat_activity WHERE query LIKE 'DELETE FROM {}.waits%' AND wait_event_type = 'Lock'",
        place.name
    );
    for _ in 0..100 {
        if let Some(id) = place.rows(&sql).await.first() {
            return id.parse().unwrap();
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("the DELETE does not wait");
}

/// Tab 1 changes row 1 for long; tab 2 deletes row 1 and changes row 2, each statement saved by itself, and its DELETE
/// waits for the lock of tab 1. The connection closes, and the cancel of tab 2 is held on its way: the cancel of tab 1
/// lands first. Neither the DELETE nor the UPDATE after it may run
#[tokio::test]
async fn a_statement_that_waits_for_another_tab_is_stopped_first() {
    let mut wrong = Vec::new();
    for kind in SERVERS {
        let place = make_place(kind, "stops_waiting").await;
        wrong.extend(close_while_one_waits(&place, Duration::ZERO, HOLD, 3).await);
        place.close().await;
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// a_statement_that_waits_for_another_tab_is_stopped_first on a server far away; the close must end in the time the
/// end of the app gives. WHY: its question who waits for whom takes round trips
#[tokio::test]
async fn a_statement_that_waits_for_another_tab_is_stopped_first_on_a_far_server() {
    let mut wrong = Vec::new();
    for kind in SERVERS {
        let place = make_place(kind, "stops_far").await;
        // (the holder must still hold the row when the cancels come through the slow wire)
        wrong.extend(close_while_one_waits(&place, FAR, FAR_HOLD, 10).await);
        place.close().await;
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The two tabs of a_statement_that_waits_for_another_tab_is_stopped_first on a slow wire (one_way, hold), the holder
/// holding for holding_s: what went wrong
async fn close_while_one_waits(
    place: &Place,
    one_way: Duration,
    hold: Duration,
    holding_s: u32,
) -> Option<String> {
    let kind = place.settings.kind.as_str();
    // WHY not MySQL: a close of MySQL and MariaDB sends its KILLs at once, in no order (a limit of the app, plan.md)
    if kind == "mysql" {
        return None;
    }
    place
        .run("CREATE TABLE waits (id INT PRIMARY KEY, data INT); INSERT INTO waits VALUES (1, 0), (2, 0)")
        .await;
    let server = format!("{}:{}", place.settings.host, place.settings.port);
    let wire = SlowWire::to(server, one_way, hold).await;
    let by_wire = ConnectionSettings {
        host: "127.0.0.1".to_string(),
        port: wire.port,
        ..place.settings.clone()
    };
    let driver: Arc<dyn Driver> = Arc::from(open(&by_wire).await);
    let holder = run_in_tab(&driver, "tab-1", place, holding_sql(place, holding_s));
    tokio::time::sleep(STARTING).await;
    let waiter = run_in_tab(&driver, "tab-2", place, waiting_sql(place));
    wire.hold(cancel_bytes(waiting_id(place).await));
    let started = std::time::Instant::now();
    driver.close().await;
    let closed_in = started.elapsed();
    let runs = [holder.await.unwrap(), waiter.await.unwrap()];
    let rows = place
        .rows("SELECT CONCAT(id, ' ', data) FROM waits ORDER BY id")
        .await;
    if rows == ["1 0", "2 0"] && closed_in < END_LIMIT {
        return None;
    }
    let ends: Vec<_> = runs
        .iter()
        .map(|run| (&run.error, run.results.len()))
        .collect();
    Some(format!(
        "{kind}: the rows {rows:?}, the runs (error, results) {ends:?}, closed in {closed_in:?}"
    ))
}

/// Each new connection to server comes this much late: the KILL of a Stop has a connection of its own
const LATE_CONNECTION: Duration = Duration::from_millis(5);
/// A script of quick statements, so a Stop ends it between two of them
const QUICK_STATEMENTS: usize = 3000;
const STOP_TRIES: usize = 3;

/// A wire to server on which every new connection is LATE_CONNECTION late: its port
async fn late_wire(server: String) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((mut near, _)) = listener.accept().await {
            let server = server.clone();
            tokio::spawn(async move {
                tokio::time::sleep(LATE_CONNECTION).await;
                let mut far = TcpStream::connect(server).await.unwrap();
                let _ = tokio::io::copy_bidirectional(&mut near, &mut far).await;
            });
        }
    });
    port
}

/// A Stop and a closed tab at once (view.close of the page does both): the mark of the Stop ends the script at its next
/// statement, the close finds nothing running and ends the session, and the KILL of the Stop comes after it, to a
/// connection that is gone with its query. The Stop is done, not an error the page shows
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_that_comes_with_a_closed_tab_is_no_error() {
    let place = make_place("mysql", "stop_closed").await;
    let server = format!("{}:{}", place.settings.host, place.settings.port);
    let by_wire = ConnectionSettings {
        host: "127.0.0.1".to_string(),
        port: late_wire(server).await,
        ..place.settings.clone()
    };
    let quick = vec!["DO 0"; QUICK_STATEMENTS].join("; ");
    for _ in 0..STOP_TRIES {
        let driver: Arc<dyn Driver> = Arc::from(open(&by_wire).await);
        let first = driver.run_in_session("tab", "", "SELECT 1", true).await;
        assert_eq!(first.unwrap().error, None);
        let script = quick.clone();
        let running = driver.clone();
        let run = tokio::spawn(async move {
            running
                .run_in_session("tab", "", &script, true)
                .await
                .unwrap()
        });
        tokio::time::sleep(Duration::from_millis(30)).await;
        let closing = async {
            tokio::time::sleep(Duration::from_millis(1)).await;
            driver.close_session("tab").await;
        };
        let (stopped, ()) = tokio::join!(driver.cancel_query("tab"), closing);
        let run = run.await.unwrap();
        assert!(
            stopped.is_ok(),
            "the Stop: {stopped:?}; the run: {:?}",
            run.error
        );
        driver.close().await;
    }
    place.close().await;
}

/// The app ends while one tab runs a long UPDATE, on a server whose logins take 2 s: its KILL must reach the server in the
/// time the end of the app gives, and the UPDATE must not be saved after it
#[tokio::test]
async fn one_query_is_stopped_at_the_end_of_the_app_through_a_slow_login() {
    let place = make_place("mysql", "stops_slow_login").await;
    place
        .run("CREATE TABLE tasks (id INT PRIMARY KEY, v INT); INSERT INTO tasks VALUES (1, 0)")
        .await;
    let server = format!("{}:{}", place.settings.host, place.settings.port);
    let wire = SlowWire::to(server, Duration::ZERO, Duration::ZERO).await;
    let by_wire = ConnectionSettings {
        host: "127.0.0.1".to_string(),
        port: wire.port,
        ..place.settings.clone()
    };
    let driver: Arc<dyn Driver> = Arc::from(open(&by_wire).await);
    let long_update = "UPDATE tasks SET v = 99 + SLEEP(5) WHERE id = 1".to_string();
    let update = run_in_tab(&driver, "tab", &place, long_update);
    tokio::time::sleep(STARTING).await;
    assert!(!update.is_finished());
    wire.make_logins_late(&[SLOW_LOGIN]);
    // (what is not done at the limit is dropped: the app ends)
    let _ = tokio::time::timeout(END_LIMIT, driver.close()).await;
    let update = update.await.unwrap();
    let values = place.rows("SELECT v FROM tasks").await;
    assert_eq!(values, ["0"], "the UPDATE ran on: {:?}", update.error);
    place.close().await;
}

/// A connection of the app to place through a slow wire, and the wire
async fn open_by_wire(place: &Place) -> (SlowWire, Arc<dyn Driver>) {
    let server = format!("{}:{}", place.settings.host, place.settings.port);
    let wire = SlowWire::to(server, Duration::ZERO, Duration::ZERO).await;
    let by_wire = ConnectionSettings {
        host: "127.0.0.1".to_string(),
        port: wire.port,
        ..place.settings.clone()
    };
    let driver: Arc<dyn Driver> = Arc::from(open(&by_wire).await);
    (wire, driver)
}

/// Two tabs delete rows 1 and 2, and both wait for another session that holds them; the connection closes, the login of
/// one KILL is quick and the other one slow, and the other session lets its rows go between them: neither DELETE may run.
/// WHY: a connection that opened sends every KILL not sent yet, not only its own
#[tokio::test]
async fn the_kills_of_a_close_do_not_wait_for_a_slow_login() {
    let place = make_place("mysql", "stops_uneven").await;
    place
        .run("CREATE TABLE tasks (id INT PRIMARY KEY, v INT); INSERT INTO tasks VALUES (1, 0), (2, 0), (3, 0)")
        .await;
    let holding = "START TRANSACTION; SELECT * FROM tasks WHERE id IN (1, 2) FOR UPDATE";
    let held = place
        .driver
        .run_in_session("other", &place.name, holding, true);
    assert!(held.await.unwrap().in_transaction);
    let (wire, driver) = open_by_wire(&place).await;
    let first = run_in_tab(
        &driver,
        "tab-1",
        &place,
        "DELETE FROM tasks WHERE id = 1".to_string(),
    );
    let second = run_in_tab(
        &driver,
        "tab-2",
        &place,
        "DELETE FROM tasks WHERE id = 2".to_string(),
    );
    tokio::time::sleep(STARTING).await;
    assert!(!first.is_finished() && !second.is_finished(), "both wait");
    wire.make_logins_late(UNEVEN_LOGINS);
    let let_go = async {
        tokio::time::sleep(LET_GO_AFTER).await;
        let ended = place
            .driver
            .run_in_session("other", &place.name, "ROLLBACK", true);
        assert_eq!(ended.await.unwrap().error, None);
    };
    tokio::join!(driver.close(), let_go);
    let runs = [first.await.unwrap(), second.await.unwrap()];
    let rows = place.rows("SELECT id FROM tasks ORDER BY id").await;
    let errors: Vec<_> = runs.iter().map(|run| &run.error).collect();
    assert_eq!(rows, ["1", "2", "3"], "{errors:?}");
    place.close().await;
}

/// The app ends while two tabs run a long UPDATE each; the login of one KILL is quick, the other one comes after the 3 s
/// of the end of the app: neither UPDATE may be saved after it
#[tokio::test]
async fn the_end_of_the_app_does_not_wait_for_a_slow_login_of_one_kill() {
    let place = make_place("mysql", "stops_uneven_end").await;
    place
        .run("CREATE TABLE tasks (id INT PRIMARY KEY, v INT); INSERT INTO tasks VALUES (1, 0), (2, 0)")
        .await;
    let (wire, driver) = open_by_wire(&place).await;
    let update = |id: u32| format!("UPDATE tasks SET v = 99 + SLEEP(5) WHERE id = {id}");
    let first = run_in_tab(&driver, "tab-1", &place, update(1));
    let second = run_in_tab(&driver, "tab-2", &place, update(2));
    tokio::time::sleep(STARTING).await;
    assert!(!first.is_finished() && !second.is_finished());
    wire.make_logins_late(UNEVEN_LOGINS_AT_THE_END);
    // (what is not done at the limit is dropped: the app ends)
    let _ = tokio::time::timeout(END_LIMIT, driver.close()).await;
    let runs = [first.await.unwrap(), second.await.unwrap()];
    let values = place.rows("SELECT v FROM tasks ORDER BY id").await;
    let errors: Vec<_> = runs.iter().map(|run| &run.error).collect();
    assert_eq!(values, ["0", "0"], "{errors:?}");
    place.close().await;
}

/// What a KILL QUERY of the connection id sends: a COM_QUERY packet of its own (its length, sequence 0, the command 3)
fn mysql_kill_bytes(id: u32) -> Vec<u8> {
    let text = format!("KILL QUERY {id}");
    let length = (text.len() + 1) as u32;
    let mut packet = length.to_le_bytes()[..3].to_vec();
    packet.extend([0, 3]);
    packet.extend(text.as_bytes());
    packet
}

/// Two tabs run a long UPDATE each, and the connection closes; the connection that sends the KILL of one is cut before it
/// reaches the server, after the other KILL was answered. WHY: that KILL goes back to the queue, and a connection of the
/// close must send it, also one that has sent its own already
#[tokio::test]
async fn a_kill_whose_connection_is_cut_is_sent_by_another() {
    assert_eq!(
        close_while_one_kill_is_cut("stops_cut", &[]).await,
        ["0", "0"]
    );
}

/// a_kill_whose_connection_is_cut_is_sent_by_another while the login of the other KILL is slower than the end of the app:
/// the connection that was cut logs in again for the KILL it gave back
#[tokio::test]
async fn a_kill_whose_connection_is_cut_is_sent_again_while_the_other_login_is_slow() {
    let late = close_while_one_kill_is_cut("stops_cut_slow", CUT_AND_SLOW_LOGINS).await;
    assert_eq!(late, ["0", "0"]);
}

/// Two long UPDATEs, the logins of the close late (logins_late), the connection that sends the KILL of the first one cut:
/// the values of the two rows after them
async fn close_while_one_kill_is_cut(test: &str, logins_late: &[Duration]) -> Vec<String> {
    let place = make_place("mysql", test).await;
    place
        .run("CREATE TABLE tasks (id INT PRIMARY KEY, v INT); INSERT INTO tasks VALUES (1, 0), (2, 0)")
        .await;
    let (wire, driver) = open_by_wire(&place).await;
    let update = |id: u32| format!("UPDATE tasks SET v = 99 + SLEEP(5) WHERE id = {id}");
    let first = run_in_tab(&driver, "tab-1", &place, update(1));
    let second = run_in_tab(&driver, "tab-2", &place, update(2));
    tokio::time::sleep(STARTING).await;
    let first_id = format!(
        "SELECT ID FROM information_schema.PROCESSLIST WHERE DB = '{}' AND INFO = '{}'",
        place.name,
        update(1)
    );
    let first_id: u32 = place.rows(&first_id).await[0].parse().unwrap();
    wire.cut_at(mysql_kill_bytes(first_id));
    wire.make_logins_late(logins_late);
    // (what is not done at the limit is dropped: the app ends)
    let _ = tokio::time::timeout(END_LIMIT, driver.close()).await;
    let _ = (first.await.unwrap(), second.await.unwrap());
    let values = place.rows("SELECT v FROM tasks ORDER BY id").await;
    place.close().await;
    values
}
