// Bismillah
//
// stops.rs - Ozden DB v0.4
// WHAT IS STOPPED SENDS NO NEXT STATEMENT, also when it is not alone: the scripts of all the tabs of a connection that
// closes (the end of the app closes them all, best effort: a statement the server has started may still end), a KILL of
// MySQL while pages of tables fill the pool or behind a slow login, or whose answer does not come, a Stop that comes with
// a closed tab, a stop that comes while the driver waits for an answer of its own before a statement (the state of a
// transaction, the mode of a session, a prepare), and a script whose SQLite file is held by another program when the tab
// opens it or reads the plan of a statement.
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
use tokio::sync::Notify;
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
/// A login on a slow server (an SSH tunnel, a slow TLS)
const SLOW_LOGIN: Duration = Duration::from_secs(2);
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

/// Each new connection to server comes this much late: the KILL of a Stop has a connection of its own
const LATE_CONNECTION: Duration = Duration::from_millis(5);
/// A script of quick statements, so a Stop ends it between two of them
const QUICK_STATEMENTS: usize = 3000;
const STOP_TRIES: usize = 3;

/// A port of 127.0.0.1 whose connections go on to the test server, each new one late (make_logins_late): a KILL has a
/// login of its own
struct LateWire {
    port: u16,
    late: Arc<Mutex<Duration>>,
}

impl LateWire {
    /// server: "host:port"
    async fn to(server: String, late: Duration) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let late = Arc::new(Mutex::new(late));
        let late_now = late.clone();
        tokio::spawn(async move {
            while let Ok((mut near, _)) = listener.accept().await {
                let (server, late) = (server.clone(), *late_now.lock().unwrap());
                tokio::spawn(async move {
                    tokio::time::sleep(late).await;
                    let mut far = TcpStream::connect(server).await.unwrap();
                    let _ = tokio::io::copy_bidirectional(&mut near, &mut far).await;
                });
            }
        });
        Self { port, late }
    }

    /// From now on each new connection comes late (a slow login: an SSH tunnel, a slow TLS)
    fn make_logins_late(&self, late: Duration) {
        *self.late.lock().unwrap() = late;
    }

    /// The settings of place through this wire
    fn settings(&self, place: &Place) -> ConnectionSettings {
        ConnectionSettings {
            host: "127.0.0.1".to_string(),
            port: self.port,
            ..place.settings.clone()
        }
    }
}

/// A Stop and a closed tab at once (view.close of the page does both): the mark of the Stop ends the script at its next
/// statement, the close finds nothing running and ends the session, and the KILL of the Stop comes after it, to a
/// connection that is gone with its query. The Stop is done, not an error the page shows
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_that_comes_with_a_closed_tab_is_no_error() {
    let place = make_place("mysql", "stop_closed").await;
    let server = format!("{}:{}", place.settings.host, place.settings.port);
    let by_wire = LateWire::to(server, LATE_CONNECTION).await.settings(&place);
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
    let wire = LateWire::to(server, Duration::ZERO).await;
    let driver: Arc<dyn Driver> = Arc::from(open(&wire.settings(&place)).await);
    let long_update = "UPDATE tasks SET v = 99 + SLEEP(5) WHERE id = 1".to_string();
    let update = run_in_tab(&driver, "tab", &place, long_update);
    tokio::time::sleep(STARTING).await;
    assert!(!update.is_finished());
    wire.make_logins_late(SLOW_LOGIN);
    // (what is not done at the limit is dropped: the app ends)
    let _ = tokio::time::timeout(END_LIMIT, driver.close()).await;
    let update = update.await.unwrap();
    let values = place.rows("SELECT v FROM tasks").await;
    assert_eq!(values, ["0"], "the UPDATE ran on: {:?}", update.error);
    place.close().await;
}

/// How long the answer wire holds the answer it is told to hold (the stop comes then). WHY 250 ms: a close sends its
/// cancel again every 100 ms while the run goes on, and one that lands while the statement runs would stop it all the same
const HELD_ANSWER: Duration = Duration::from_millis(250);
/// An answer that does not come (held longer than any test)
const NO_ANSWER: Duration = Duration::from_secs(3600);
/// The answer of a KILL that comes later than the limit of the answer of a KILL at a close (1 s)
const LATE_KILL_ANSWER: Duration = Duration::from_millis(1100);
/// The bytes of a statement the server gets before a KILL: its header (4), its command (1) and its first letters
const FIRST_BYTES: usize = 16;
/// How long a Stop may wait for the answers of its KILLs: 3 s (STOP_LIMIT of mysql.rs) and a margin
const STOP_ANSWERS_AT_MOST: Duration = Duration::from_millis(3500);
/// The table of the tests of a held answer, and what it has after them when nothing more was written
const NOTES_TABLE: &str = "CREATE TABLE notes (id INT PRIMARY KEY, v INT, note TEXT); INSERT INTO notes VALUES (1, 10, 'old')";
const NOTES_KEPT: &[&str] = &["1 10 old"];

/// What an answer wire does, shared by its connections
#[derive(Default)]
struct WireRules {
    /// The bytes whose answer comes late, and how late (once)
    hold: Mutex<Option<(Vec<u8>, Duration)>>,
    /// The bytes of a statement that goes on only up to its first bytes, the rest when a held answer has come from the
    /// server (once)
    split: Mutex<Option<(Vec<u8>, usize)>>,
    /// Told when an answer is held
    holding: Notify,
    /// Told when a statement is split
    split_made: Notify,
    /// Told when an answer that is held has come from the server
    answered: Notify,
}

/// A port of 127.0.0.1 whose connections go on to the test server, with rules (hold_answer_to, split_at): the test is told
/// when one acts
struct AnswerWire {
    port: u16,
    rules: Arc<WireRules>,
}

impl AnswerWire {
    /// server: "host:port"
    async fn to(server: String) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let rules = Arc::new(WireRules::default());
        let shared = rules.clone();
        tokio::spawn(async move {
            while let Ok((near, _)) = listener.accept().await {
                tokio::spawn(carry_answers(near, server.clone(), shared.clone()));
            }
        });
        Self { port, rules }
    }

    /// The answer to the next thing sent with bytes comes late (once)
    fn hold_answer_to(&self, bytes: &[u8], late: Duration) {
        *self.rules.hold.lock().unwrap() = Some((bytes.to_vec(), late));
    }

    /// The next thing sent with bytes goes on only up to its first first_bytes; the rest when an answer that is held has
    /// come from the server (once)
    fn split_at(&self, bytes: &[u8], first_bytes: usize) {
        *self.rules.split.lock().unwrap() = Some((bytes.to_vec(), first_bytes));
    }

    /// The settings of place through this wire
    fn settings(&self, place: &Place) -> ConnectionSettings {
        ConnectionSettings {
            host: "127.0.0.1".to_string(),
            port: self.port,
            ..place.settings.clone()
        }
    }
}

/// The value of a rule when sent has its bytes (the rule is then used up)
fn take_rule<T>(rule: &Mutex<Option<(Vec<u8>, T)>>, sent: &[u8]) -> Option<T> {
    let mut armed = rule.lock().unwrap();
    let (looked_for, _) = armed.as_ref()?;
    let has_them = sent
        .windows(looked_for.len())
        .any(|part| part == looked_for);
    match has_them {
        true => armed.take().map(|(_, value)| value),
        false => None,
    }
}

async fn carry_answers(near: TcpStream, server: String, rules: Arc<WireRules>) {
    let Ok(far) = TcpStream::connect(server).await else {
        return;
    };
    let (mut near_out, mut near_in) = near.into_split();
    let (mut far_out, mut far_in) = far.into_split();
    let late_answer: Mutex<Option<Duration>> = Mutex::new(None);
    let asks = async {
        let mut bytes = vec![0; 64 * 1024];
        loop {
            let size = near_out.read(&mut bytes).await.unwrap_or(0);
            if size == 0 {
                return;
            }
            let sent = &bytes[..size];
            if let Some(late) = take_rule(&rules.hold, sent) {
                *late_answer.lock().unwrap() = Some(late);
            }
            let first =
                take_rule(&rules.split, sent).map_or(sent.len(), |first| first.min(sent.len()));
            if far_in.write_all(&sent[..first]).await.is_err() {
                return;
            }
            if first < sent.len() {
                rules.split_made.notify_one();
                rules.answered.notified().await;
                if far_in.write_all(&sent[first..]).await.is_err() {
                    return;
                }
            }
        }
    };
    let answers = async {
        let mut bytes = vec![0; 64 * 1024];
        loop {
            let size = far_out.read(&mut bytes).await.unwrap_or(0);
            if size == 0 {
                return;
            }
            let late = late_answer.lock().unwrap().take();
            if let Some(late) = late {
                rules.holding.notify_one();
                rules.answered.notify_one();
                tokio::time::sleep(late).await;
            }
            if near_in.write_all(&bytes[..size]).await.is_err() {
                return;
            }
        }
    };
    tokio::select! {
        () = asks => {}
        () = answers => {}
    }
}

/// Runs sql in a tab of place through an answer wire that holds the answer to the first thing sent with bytes, and
/// closes the connection while it is held: the rows of notes after it (no statement of sql may run after the stop)
async fn close_while_an_answer_is_held(place: &Place, sql: &str, bytes: &[u8]) -> Vec<String> {
    place.run(NOTES_TABLE).await;
    let server = format!("{}:{}", place.settings.host, place.settings.port);
    let wire = AnswerWire::to(server).await;
    let driver: Arc<dyn Driver> = Arc::from(open(&wire.settings(place)).await);
    wire.hold_answer_to(bytes, HELD_ANSWER);
    let run = run_in_tab(&driver, "tab", place, sql.to_string());
    wire.rules.holding.notified().await;
    driver.close().await;
    let _ = run.await.unwrap();
    place
        .rows("SELECT CONCAT(id, ' ', v, ' ', note) FROM notes ORDER BY id")
        .await
}

/// A COMMIT of a script waits for the state of its transaction (PostgreSQL asks it with a savepoint), and the connection
/// closes then: the COMMIT must not be sent
#[tokio::test]
async fn a_commit_is_not_sent_after_a_stop_while_its_transaction_is_asked() {
    let place = make_place("postgres", "stops_commit_asked").await;
    let sql = "BEGIN; UPDATE notes SET v = 99 WHERE id = 1; COMMIT; INSERT INTO notes VALUES (2, 88, 'new')";
    let rows = close_while_an_answer_is_held(&place, sql, b"SAVEPOINT ozden_db_probe").await;
    assert_eq!(rows, NOTES_KEPT);
    place.close().await;
}

/// A script with a backslash waits for the mode of its session (MySQL reads a backslash by it) before its first
/// statement, and the connection closes then: its first statement must not be sent
#[tokio::test]
async fn the_first_statement_is_not_sent_after_a_stop_while_the_mode_is_asked() {
    let place = make_place("mysql", "stops_mode_asked").await;
    let sql = "UPDATE notes SET note = 'one\\ntwo' WHERE id = 1; DELETE FROM notes WHERE id = 1";
    let rows = close_while_an_answer_is_held(&place, sql, b"SELECT @@SESSION.sql_mode").await;
    assert_eq!(rows, NOTES_KEPT);
    place.close().await;
}

/// A statement that may give rows is prepared first (the types of its result), and the connection closes while the
/// answer of the prepare is on its way: the statement must not run
#[tokio::test]
async fn a_statement_is_not_run_after_a_stop_while_it_is_prepared() {
    let mut wrong = Vec::new();
    for kind in SERVERS {
        let place = make_place(kind, "stops_prepared").await;
        let sql = "SELECT 1; WITH chosen AS (SELECT 1 AS id) UPDATE notes SET v = 99 WHERE id = (SELECT id FROM chosen); \
                   DELETE FROM notes WHERE id = 1";
        let rows = close_while_an_answer_is_held(&place, sql, b"WITH chosen").await;
        if rows != NOTES_KEPT {
            wrong.push(format!("{kind}: {rows:?}"));
        }
        place.close().await;
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The KILL of a query of a connection that closes gets no answer (it reached the server, its answer stays on the way):
/// the close must end all the same, and the transaction another tab left open is taken back (its row is free)
#[tokio::test]
async fn a_kill_without_an_answer_does_not_hold_the_close() {
    let place = make_place("mysql", "stops_no_answer").await;
    place.run(NOTES_TABLE).await;
    let server = format!("{}:{}", place.settings.host, place.settings.port);
    let wire = AnswerWire::to(server).await;
    let driver: Arc<dyn Driver> = Arc::from(open(&wire.settings(&place)).await);
    let holding = "START TRANSACTION; UPDATE notes SET v = 1 WHERE id = 1";
    let held = driver
        .run_in_session("tab-1", &place.name, holding, true)
        .await;
    assert!(held.unwrap().in_transaction);
    let sleeping = run_in_tab(&driver, "tab-2", &place, "SELECT SLEEP(5)".to_string());
    tokio::time::sleep(STARTING).await;
    wire.hold_answer_to(b"KILL QUERY", NO_ANSWER);
    let is_closed = tokio::time::timeout(END_LIMIT, driver.close())
        .await
        .is_ok();
    let _ = sleeping.await;
    assert!(is_closed, "the close waits for the answer of a KILL");
    place
        .run("SET SESSION innodb_lock_wait_timeout = 1; UPDATE notes SET v = 5 WHERE id = 1")
        .await;
    place.close().await;
}

/// A Stop while a statement is still on its way to the server (its first bytes only): the first KILL comes before the
/// statement begins and stops nothing, and its answer comes 1.1 s late. The Stop must wait for that answer and send the
/// KILL again while the query runs on
#[tokio::test]
async fn a_stop_sends_its_kill_again_after_a_late_answer() {
    let place = make_place("mysql", "stops_late_answer").await;
    place.run(NOTES_TABLE).await;
    let server = format!("{}:{}", place.settings.host, place.settings.port);
    let wire = AnswerWire::to(server).await;
    let driver: Arc<dyn Driver> = Arc::from(open(&wire.settings(&place)).await);
    let update = "UPDATE notes SET v = 12 + SLEEP(2.2) WHERE id = 1";
    wire.split_at(b"UPDATE notes SET v = 12", FIRST_BYTES);
    wire.hold_answer_to(b"KILL QUERY", LATE_KILL_ANSWER);
    let run = run_in_tab(&driver, "tab", &place, update.to_string());
    wire.rules.split_made.notified().await;
    let stopped = driver.cancel_query("tab").await;
    let run = run.await.unwrap();
    let values = place.rows("SELECT v FROM notes").await;
    assert_eq!(
        values,
        ["10"],
        "the Stop: {stopped:?}, the run: {:?}",
        run.error
    );
    driver.close().await;
    place.close().await;
}

/// A Stop whose KILL gets no answer ends all the same, in the 3 s a Stop waits for the answers of its KILLs (STOP_LIMIT
/// of mysql.rs), with a margin
#[tokio::test]
async fn a_stop_without_an_answer_ends_in_its_time() {
    let place = make_place("mysql", "stops_stop_no_answer").await;
    let server = format!("{}:{}", place.settings.host, place.settings.port);
    let wire = AnswerWire::to(server).await;
    let driver: Arc<dyn Driver> = Arc::from(open(&wire.settings(&place)).await);
    let sleeping = run_in_tab(&driver, "tab", &place, "SELECT SLEEP(5)".to_string());
    tokio::time::sleep(STARTING).await;
    wire.hold_answer_to(b"KILL QUERY", NO_ANSWER);
    let stopped = tokio::time::timeout(STOP_ANSWERS_AT_MOST, driver.cancel_query("tab")).await;
    assert!(stopped.is_ok(), "the Stop waits for the answer of its KILL");
    let _ = sleeping.await;
    driver.close().await;
    place.close().await;
}
