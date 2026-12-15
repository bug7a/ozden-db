// Bismillah
//
// stops.rs - Ozden DB v0.4
// WHAT IS STOPPED WRITES NO MORE, also when it is not alone: the scripts of all the tabs of a connection that closes
// (the end of the app closes them all), on the servers of the project.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use ozden_db_core::{
    connect, CellValue, ConnectionSettings, Driver, PageRequest, QueryRun, Secrets, SshTrust,
    TablePage,
};
use std::sync::Arc;
use std::time::Duration;
use tokio::task::JoinHandle;

/// The kinds that are reached over a network
const SERVERS: &[&str] = &["mysql", "postgres"];
/// The time the scripts of a test get to start on the server
const STARTING: Duration = Duration::from_millis(300);
/// The connections of the pool of the MySQL driver (MAX_CONNECTIONS of mysql.rs)
const MYSQL_POOL: usize = 4;
/// The condition of a page of a table of one row that is read for 4 s
const SLOW_PAGE_FILTER: &str = "SLEEP(4) = 0";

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
    /// The database (MySQL) or the schema (PostgreSQL)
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

/// A place of its own for a test, empty: a database of the test server of MySQL, a schema of the one of PostgreSQL
async fn make_place(kind: &str, test: &str) -> Place {
    let (variable, server, user, database) = match kind {
        "mysql" => ("OZDEN_DB_TEST_MYSQL", "127.0.0.1:3307", "root", ""),
        _ => (
            "OZDEN_DB_TEST_POSTGRES",
            "127.0.0.1:5433",
            "postgres",
            "ozden_test",
        ),
    };
    let server = std::env::var(variable).unwrap_or_else(|_| server.to_string());
    let (host, port) = server.split_once(':').expect("host:port");
    let settings = ConnectionSettings {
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
            _ => {
                self.run(&format!("DROP SCHEMA {} CASCADE", self.name))
                    .await
            }
        }
        self.driver.close().await;
    }
}

/// The script of an SQL tab, run on driver while the test goes on
fn run_in_tab(
    driver: &Arc<dyn Driver>,
    tab: &str,
    place: &Place,
    sql: String,
) -> JoinHandle<QueryRun> {
    let (driver, tab, name) = (driver.clone(), tab.to_string(), place.name.clone());
    tokio::spawn(async move {
        driver
            .run_in_session(&tab, &name, &sql, true)
            .await
            .unwrap()
    })
}

/// Pages of a table of one row that fill the pool of the MySQL driver for 4 s (as tabs of big tables read at once)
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
