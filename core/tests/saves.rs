// Bismillah
//
// saves.rs - Ozden DB v0.4
// WHAT A SAVE MUST NOT DO, on the three kinds: a deleted row takes the change of another session with it; the values of
// a key find another row after the key changed; a COMMIT whose answer was lost (common/cable.rs cuts the network at it)
// is called failed though it is written, or written twice when the person saves again; a Save that stopped at its first
// row on a table without transactions says a part of it is written; a script writes on after its Stop.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

#[path = "common/cable.rs"]
mod cable;

use cable::{Cable, CutAt};
use ozden_db_core::{
    connect, create_sqlite_file, CellEdit, CellValue, ConnectionSettings, Driver, RowChange,
    Secrets, SshTrust, TableEdits,
};
use std::sync::Arc;
use std::time::Duration;

const IN_DOUBT: &str = "SAVE_IN_DOUBT ";
const PART_WRITTEN: &str = "SAVE_PART_WRITTEN ";
const KINDS: &[&str] = &["mysql", "postgres", "sqlite"];
/// The kinds that are reached over a network
const SERVERS: &[&str] = &["mysql", "postgres"];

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

/// A place of its own for a test, empty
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
    let name = format!("ozden_safety_{test}");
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

    /// The rows of a SELECT: the values of a row with a space between them
    async fn rows(&self, sql: &str) -> Vec<String> {
        let run = self.driver.run_query(&self.name, sql, true).await.unwrap();
        assert_eq!(run.error, None, "{sql}");
        let text_of = |cell: &CellValue| match cell {
            CellValue::Null => "NULL".to_string(),
            CellValue::Text(text) => text.clone(),
            CellValue::Binary { hex, .. } => hex.clone(),
        };
        let row_of = |row: &Vec<CellValue>| row.iter().map(text_of).collect::<Vec<_>>().join(" ");
        run.results[0].rows.iter().map(row_of).collect()
    }

    /// A driver of its own whose network the test can cut
    async fn open_by_cable(&self) -> (Cable, Box<dyn Driver>) {
        let cable = Cable::to(format!("{}:{}", self.settings.host, self.settings.port)).await;
        let by_cable = ConnectionSettings {
            host: "127.0.0.1".to_string(),
            port: cable.port,
            ..self.settings.clone()
        };
        let driver = open(&by_cable).await;
        (cable, driver)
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

fn cell(column: &str, value: &str) -> CellEdit {
    CellEdit {
        column: column.to_string(),
        value: Some(value.to_string()),
        ..Default::default()
    }
}

fn texts(values: &[&str]) -> Vec<Option<String>> {
    values.iter().map(|value| Some(value.to_string())).collect()
}

fn names(columns: &[&str]) -> Vec<String> {
    columns.iter().map(|name| name.to_string()).collect()
}

#[tokio::test]
async fn a_deleted_row_another_session_changed_stays() {
    for kind in KINDS {
        let place = make_place(kind, "deleted").await;
        place
            .run("CREATE TABLE notes (id INT PRIMARY KEY, title VARCHAR(40), price DECIMAL(10,2))")
            .await;
        place
            .run("INSERT INTO notes VALUES (1, 'one', 1.50), (2, 'two', 2.50), (3, 'three', NULL)")
            .await;
        let delete = |title: &str| TableEdits {
            key_columns: names(&["id"]),
            deletes: vec![texts(&["1"]), texts(&["2"])],
            deleted_old: vec![
                vec![cell("id", "1"), cell("title", "one"), cell("price", "1.50")],
                vec![cell("id", "2"), cell("title", title), cell("price", "2.50")],
            ],
            ..Default::default()
        };
        // Another session writes into the second one after the page read it
        place
            .run("UPDATE notes SET title = 'important' WHERE id = 2")
            .await;
        let refused = place
            .driver
            .save_changes(&place.name, "notes", &delete("two"))
            .await
            .unwrap_err();
        assert!(
            refused.starts_with("Another session changed the row id = 2 after it was read"),
            "{kind}: {refused}"
        );
        let kept = place.rows("SELECT id, title FROM notes ORDER BY id").await;
        assert_eq!(
            kept,
            ["1 one", "2 important", "3 three"],
            "{kind}: nothing is saved"
        );

        let saved = place
            .driver
            .save_changes(&place.name, "notes", &delete("important"))
            .await;
        assert_eq!(saved, Ok(2), "{kind}");
        assert_eq!(place.rows("SELECT id FROM notes").await, ["3"], "{kind}");
        place.close().await;
    }
}

#[tokio::test]
async fn a_key_that_changed_after_the_rows_were_read_finds_no_other_row() {
    for kind in KINDS {
        let place = make_place(kind, "key_order").await;
        let make = |key: &str| {
            format!(
                "CREATE TABLE seats (hall INT NOT NULL, seat INT NOT NULL, holder VARCHAR(20), PRIMARY KEY ({key})); \
                 INSERT INTO seats VALUES (1, 2, 'Ada'), (2, 1, 'Ada')"
            )
        };
        place.run(&make("hall, seat")).await;
        // The page read the row (1, 2); then the table gets the same key in another order
        place.run("DROP TABLE seats").await;
        place.run(&make("seat, hall")).await;
        let change = TableEdits {
            key_columns: names(&["hall", "seat"]),
            updates: vec![RowChange {
                key: texts(&["1", "2"]),
                values: vec![cell("holder", "Grace")],
                old: vec![cell("hall", "1"), cell("seat", "2"), cell("holder", "Ada")],
            }],
            ..Default::default()
        };
        let delete = TableEdits {
            key_columns: names(&["hall", "seat"]),
            deletes: vec![texts(&["1", "2"])],
            ..Default::default()
        };
        for edits in [&change, &delete] {
            let refused = place
                .driver
                .save_changes(&place.name, "seats", edits)
                .await
                .unwrap_err();
            assert!(
                refused.starts_with("The key of seats changed after its rows were read"),
                "{kind}: {refused}"
            );
        }
        let kept = place
            .rows("SELECT hall, seat, holder FROM seats ORDER BY hall")
            .await;
        assert_eq!(kept, ["1 2 Ada", "2 1 Ada"], "{kind}");
        place.close().await;
    }
}

/// A new row whose key the server gives, a changed and a deleted one
fn three_changes() -> TableEdits {
    TableEdits {
        key_columns: names(&["id"]),
        updates: vec![RowChange {
            key: texts(&["1"]),
            values: vec![cell("title", "changed")],
            old: vec![cell("id", "1"), cell("title", "one")],
        }],
        inserts: vec![vec![cell("title", "new")]],
        deletes: vec![texts(&["2"])],
        deleted_old: vec![vec![cell("id", "2"), cell("title", "two")]],
        ..Default::default()
    }
}

/// The edits of a test, by what its Save holds: the answer of a COMMIT is found by another witness for each
fn cases() -> Vec<(&'static str, TableEdits, &'static [&'static str])> {
    let all = three_changes();
    let only_new = TableEdits {
        updates: Vec::new(),
        deletes: Vec::new(),
        deleted_old: Vec::new(),
        ..all.clone()
    };
    let only_changed = TableEdits {
        inserts: Vec::new(),
        deletes: Vec::new(),
        deleted_old: Vec::new(),
        ..all.clone()
    };
    let only_deleted = TableEdits {
        updates: Vec::new(),
        inserts: Vec::new(),
        ..all.clone()
    };
    vec![
        ("all", all, &["changed", "new"]),
        ("a new row", only_new, &["new", "one", "two"]),
        ("a changed row", only_changed, &["changed", "two"]),
        ("a deleted row", only_deleted, &["one"]),
    ]
}

const BEFORE: &[&str] = &["one", "two"];
const TITLES: &str = "SELECT title FROM notes ORDER BY title";

async fn make_notes(place: &Place) {
    let id = match place.settings.kind.as_str() {
        "mysql" => "id INT AUTO_INCREMENT PRIMARY KEY",
        _ => "id INT GENERATED BY DEFAULT AS IDENTITY (START WITH 10) PRIMARY KEY",
    };
    let sql = format!(
        "DROP TABLE IF EXISTS notes; CREATE TABLE notes ({id}, title VARCHAR(40)); \
         INSERT INTO notes (id, title) VALUES (1, 'one'), (2, 'two')"
    );
    place.run(&sql).await;
}

#[tokio::test]
async fn a_commit_without_an_answer_is_settled_when_the_server_answers_again() {
    for kind in SERVERS {
        let place = make_place(kind, "lost_answer").await;
        for (name, edits, after) in cases() {
            for at in [CutAt::BeforeCommit, CutAt::AfterCommit] {
                make_notes(&place).await;
                let (cable, driver) = place.open_by_cable().await;
                cable.cut_at_commit(at, false);
                let saved = driver.save_changes(&place.name, "notes", &edits).await;
                let held = place.rows(TITLES).await;
                if at == CutAt::AfterCommit {
                    assert_eq!(
                        saved,
                        Ok(edits.count() as u64),
                        "{kind}, {name}: it is written"
                    );
                    assert_eq!(held, after, "{kind}, {name}");
                } else {
                    let error = saved.unwrap_err();
                    assert!(
                        error.ends_with("nothing is saved. Save again."),
                        "{kind}, {name}: {error}"
                    );
                    assert_eq!(held, BEFORE, "{kind}, {name}: nothing is written");
                    // The person saves again: once
                    let again = driver.save_changes(&place.name, "notes", &edits).await;
                    assert_eq!(again, Ok(edits.count() as u64), "{kind}, {name}");
                    assert_eq!(place.rows(TITLES).await, after, "{kind}, {name}");
                }
                driver.close().await;
            }
        }
        place.close().await;
    }
}

async fn check_doubt(kind: &str, number: usize, at: CutAt) {
    let (name, edits, after) = cases().swap_remove(number);
    let when = if at == CutAt::AfterCommit {
        "after"
    } else {
        "before"
    };
    let place = make_place(kind, &format!("doubt_{number}_{when}")).await;
    make_notes(&place).await;
    let (cable, driver) = place.open_by_cable().await;
    cable.cut_at_commit(at, true);
    let error = driver
        .save_changes(&place.name, "notes", &edits)
        .await
        .unwrap_err();
    assert!(error.starts_with(IN_DOUBT), "{kind}, {name}: {error}");
    // The server is back, and the page sends the same changes again
    cable.mend();
    let again = TableEdits {
        is_again: true,
        ..edits.clone()
    };
    let saved = driver.save_changes(&place.name, "notes", &again).await;
    assert_eq!(saved, Ok(edits.count() as u64), "{kind}, {name}");
    assert_eq!(
        place.rows(TITLES).await,
        after,
        "{kind}, {name}: written once"
    );
    driver.close().await;
    place.close().await;
}

// WHY side by side: each one waits some seconds for a server that is away
#[tokio::test]
async fn a_save_in_doubt_is_asked_about_before_it_is_written_again() {
    let mut checks = Vec::new();
    for kind in SERVERS {
        for number in 0..cases().len() {
            checks.push(check_doubt(kind, number, CutAt::BeforeCommit));
            checks.push(check_doubt(kind, number, CutAt::AfterCommit));
        }
    }
    futures::future::join_all(checks).await;
}

/// A table open in two tabs (a link of a foreign key opens the second): what one saves must not end the doubt of the
/// other
#[tokio::test]
async fn a_save_of_another_tab_does_not_end_a_doubt() {
    for kind in SERVERS {
        for at in [CutAt::BeforeCommit, CutAt::AfterCommit] {
            let place = make_place(kind, "two_tabs").await;
            make_notes(&place).await;
            let (cable, driver) = place.open_by_cable().await;
            let new_row = |title: &str, is_again: bool| TableEdits {
                key_columns: names(&["id"]),
                inserts: vec![vec![cell("title", title)]],
                is_again,
                ..Default::default()
            };
            let save = |edits: TableEdits| {
                let (driver, name) = (&driver, &place.name);
                async move { driver.save_changes(name, "notes", &edits).await }
            };
            cable.cut_at_commit(at, true);
            let error = save(new_row("first", false)).await.unwrap_err();
            assert!(error.starts_with(IN_DOUBT), "{kind}: {error}");
            cable.mend();
            assert_eq!(save(new_row("second", false)).await, Ok(1), "{kind}");
            assert_eq!(save(new_row("first", true)).await, Ok(1), "{kind}");
            let held = place.rows(TITLES).await;
            assert_eq!(held, ["first", "one", "second", "two"], "{kind}: once");
            // The same changes a second time: nothing is known of them any more, so they are not written
            let error = save(new_row("first", true)).await.unwrap_err();
            assert!(error.contains("may be written or not"), "{kind}: {error}");
            assert_eq!(place.rows(TITLES).await.len(), 4, "{kind}");
            driver.close().await;
            place.close().await;
        }
    }
}

/// What a lost answer is settled by: a row of the Save. It must not be taken for written, or for not written, when the
/// row can not tell
#[tokio::test]
async fn a_row_that_can_not_tell_does_not_settle_a_lost_answer() {
    const NOT_KNOWN: &str = "may be written or not";
    let with_key = |id: &str, title: &str| vec![cell("id", id), cell("title", title)];
    let new_row = |id: &str| TableEdits {
        key_columns: names(&["id"]),
        inserts: vec![with_key(id, "new")],
        ..Default::default()
    };
    for kind in SERVERS {
        // A trigger gives the new row another key
        let place = make_place(kind, "other_key").await;
        make_notes(&place).await;
        let body = match *kind {
            "mysql" => {
                "CREATE TRIGGER far BEFORE INSERT ON notes FOR EACH ROW SET NEW.id = NEW.id + 100"
            }
            _ => {
                "CREATE FUNCTION far() RETURNS trigger LANGUAGE plpgsql AS \
                 $$ BEGIN NEW.id := NEW.id + 100; RETURN NEW; END $$; \
                 CREATE TRIGGER far BEFORE INSERT ON notes FOR EACH ROW EXECUTE FUNCTION far()"
            }
        };
        place.run(body).await;
        // (1: another row has the key the person wrote)
        for (id, at) in [
            ("5", CutAt::AfterCommit),
            ("1", CutAt::AfterCommit),
            ("1", CutAt::BeforeCommit),
        ] {
            place.run("DELETE FROM notes WHERE id > 100").await;
            let (cable, driver) = place.open_by_cable().await;
            cable.cut_at_commit(at, false);
            let saved = driver
                .save_changes(&place.name, "notes", &new_row(id))
                .await;
            let is_written = at == CutAt::AfterCommit;
            assert_eq!(place.rows(TITLES).await.len() == 3, is_written, "{kind}");
            let is_true = match &saved {
                Ok(_) => is_written,
                Err(error) if error.contains(NOT_KNOWN) => true,
                Err(_) => !is_written,
            };
            assert!(is_true, "{kind}, {id}, written {is_written}: {saved:?}");
            driver.close().await;
        }

        // A row deleted and one with the same key added, in one Save
        make_notes(&place).await;
        let replaced = TableEdits {
            deletes: vec![texts(&["2"])],
            deleted_old: vec![with_key("2", "two")],
            ..new_row("2")
        };
        let (cable, driver) = place.open_by_cable().await;
        cable.cut_at_commit(CutAt::BeforeCommit, false);
        let saved = driver.save_changes(&place.name, "notes", &replaced).await;
        assert!(saved.is_err(), "{kind}: it is not written");
        assert_eq!(place.rows(TITLES).await, BEFORE, "{kind}");
        driver.close().await;

        // Another session changes the same row while the answer is missing
        let changed = cases().swap_remove(2).1;
        for (edits, other) in [
            (changed, "UPDATE notes SET title = 'theirs' WHERE id = 1"),
            (new_row("5"), "INSERT INTO notes VALUES (5, 'theirs')"),
        ] {
            make_notes(&place).await;
            let (cable, driver) = place.open_by_cable().await;
            cable.cut_at_commit(CutAt::BeforeCommit, true);
            let error = driver
                .save_changes(&place.name, "notes", &edits)
                .await
                .unwrap_err();
            assert!(error.starts_with(IN_DOUBT), "{kind}: {error}");
            place.run(other).await;
            cable.mend();
            let again = TableEdits {
                is_again: true,
                ..edits
            };
            let saved = driver.save_changes(&place.name, "notes", &again).await;
            assert!(saved.is_err(), "{kind}, {other}: it is not written");
            let held = place.rows(TITLES).await;
            assert!(
                held.contains(&"theirs".to_string()),
                "{kind}, {other}: {held:?}"
            );
            driver.close().await;
        }
        place.close().await;
    }
}

/// Two new rows are written, the answer is lost, and another session deletes one of them before the person saves again:
/// the other one is not added a second time, and the deleted one does not come back
#[tokio::test]
async fn a_new_row_deleted_since_does_not_bring_the_others_again() {
    for kind in SERVERS {
        for gone in ["first", "last"] {
            let place = make_place(kind, &format!("deleted_{gone}")).await;
            make_notes(&place).await;
            let edits = TableEdits {
                key_columns: names(&["id"]),
                inserts: vec![vec![cell("title", "first")], vec![cell("title", "last")]],
                ..Default::default()
            };
            let (cable, driver) = place.open_by_cable().await;
            cable.cut_at_commit(CutAt::AfterCommit, true);
            let error = driver
                .save_changes(&place.name, "notes", &edits)
                .await
                .unwrap_err();
            assert!(error.starts_with(IN_DOUBT), "{kind}: {error}");
            place
                .run(&format!("DELETE FROM notes WHERE title = '{gone}'"))
                .await;
            cable.mend();
            let again = TableEdits {
                is_again: true,
                ..edits
            };
            let saved = driver.save_changes(&place.name, "notes", &again).await;
            let stays = if gone == "first" { "last" } else { "first" };
            let mut expected = vec!["one", "two", stays];
            expected.sort_unstable();
            let held = place.rows(TITLES).await;
            assert_eq!(held, expected, "{kind}, the {gone} one is gone: {saved:?}");
            driver.close().await;
            place.close().await;
        }
    }
}

/// The new rows of a queue: the answer is lost, and another session works through all but one of them before the person
/// saves again. The rows looked at first may all be gone; the one that stays is not added a second time
#[tokio::test]
async fn new_rows_that_are_nearly_all_gone_do_not_come_back() {
    for kind in SERVERS {
        for stays in ["job 1", "job 3", "job 4", "job 7"] {
            let place = make_place(kind, "queue").await;
            make_notes(&place).await;
            let jobs = (1..=7).map(|number| vec![cell("title", &format!("job {number}"))]);
            let edits = TableEdits {
                key_columns: names(&["id"]),
                inserts: jobs.collect(),
                ..Default::default()
            };
            let (cable, driver) = place.open_by_cable().await;
            cable.cut_at_commit(CutAt::AfterCommit, true);
            let saved = driver.save_changes(&place.name, "notes", &edits).await;
            assert!(saved.unwrap_err().starts_with(IN_DOUBT), "{kind}");
            place
                .run(&format!(
                    "DELETE FROM notes WHERE title LIKE 'job%' AND title <> '{stays}'"
                ))
                .await;
            cable.mend();
            let again = TableEdits {
                is_again: true,
                ..edits
            };
            let saved = driver.save_changes(&place.name, "notes", &again).await;
            let held = place.rows(TITLES).await;
            assert_eq!(held, [stays, "one", "two"], "{kind}: {saved:?}");
            driver.close().await;
            place.close().await;
        }
    }
}

/// The same queue, with a job whose key the Save does not know: a column of it has its default, or a trigger gives it
/// another value. When every other job is gone, nothing tells whether the Save was written, so nothing is written again
#[tokio::test]
async fn a_new_row_with_a_key_no_one_knows_is_not_written_twice() {
    let triggers = [
        "",
        "CREATE TRIGGER set_lane BEFORE INSERT ON jobs FOR EACH ROW \
         SET NEW.lane = IF(NEW.lane = 0, 1, NEW.lane)",
    ];
    for (trigger, unknown) in [(0, 0), (0, 2), (1, 0), (1, 2)] {
        let place = make_place("mysql", "lanes").await;
        place
            .run(
                "CREATE TABLE jobs (id INT NOT NULL AUTO_INCREMENT, lane INT NOT NULL DEFAULT 1, \
                 title VARCHAR(40), PRIMARY KEY (id, lane))",
            )
            .await;
        if trigger == 1 {
            place.run(triggers[trigger]).await;
        }
        let job = |number: usize| {
            let title = cell("title", &format!("job {number}"));
            match (number == unknown, trigger) {
                (false, _) => vec![cell("lane", "2"), title],
                (true, 0) => vec![title],
                (true, _) => vec![cell("lane", "0"), title],
            }
        };
        let edits = TableEdits {
            key_columns: names(&["id", "lane"]),
            inserts: (0..5).map(job).collect(),
            ..Default::default()
        };
        let (cable, driver) = place.open_by_cable().await;
        cable.cut_at_commit(CutAt::AfterCommit, true);
        let saved = driver.save_changes(&place.name, "jobs", &edits).await;
        assert!(saved.unwrap_err().starts_with(IN_DOUBT), "{unknown}");
        place.run("DELETE FROM jobs WHERE lane = 2").await;
        cable.mend();
        let again = TableEdits {
            is_again: true,
            ..edits
        };
        let saved = driver.save_changes(&place.name, "jobs", &again).await;
        let held = place.rows("SELECT title FROM jobs").await;
        assert_eq!(held, [format!("job {unknown}")], "{trigger}: {saved:?}");
        assert!(saved.is_err(), "{trigger}, {unknown}: {saved:?}");
        driver.close().await;
        place.close().await;
    }
}

/// A queue whose key holds the state of the job: when another session takes every job before the answer, none is there
/// under the key it was saved with, and all of them by their numbers (in the key or beside it), also by one the person
/// wrote: the server tells nothing of a 0 or a negative one
#[tokio::test]
async fn a_new_row_that_gets_another_key_is_not_written_twice() {
    let in_key = (["id", "state"], "PRIMARY KEY (id, state)");
    let beside = (
        ["title", "state"],
        "PRIMARY KEY (title, state), UNIQUE (id)",
    );
    for (count, (key, rule), first_id) in [
        (1, in_key, ""),
        (6, in_key, ""),
        (1, beside, ""),
        (6, beside, ""),
        (1, in_key, "0"),
        (1, in_key, "-5"),
        (1, in_key, "52"),
        (1, beside, "0"),
    ] {
        let place = make_place("mysql", "taken").await;
        let made = format!(
            "CREATE TABLE jobs (id INT NOT NULL AUTO_INCREMENT, state VARCHAR(10) NOT NULL, \
             title VARCHAR(40) NOT NULL, {rule})"
        );
        place.run(&made).await;
        let job = |number: usize| {
            let title = cell("title", &format!("job {number}"));
            let mut cells = vec![cell("state", "ready"), title];
            if number == 0 && !first_id.is_empty() {
                cells.push(cell("id", first_id));
            }
            cells
        };
        let edits = TableEdits {
            key_columns: names(&key),
            inserts: (0..count).map(job).collect(),
            ..Default::default()
        };
        let (cable, driver) = place.open_by_cable().await;
        cable.cut_at_commit(CutAt::AfterCommit, true);
        let saved = driver.save_changes(&place.name, "jobs", &edits).await;
        assert!(saved.unwrap_err().starts_with(IN_DOUBT), "{count}");
        place.run("UPDATE jobs SET state = 'running'").await;
        cable.mend();
        let again = TableEdits {
            is_again: true,
            ..edits
        };
        let saved = driver.save_changes(&place.name, "jobs", &again).await;
        let held = place.rows("SELECT title FROM jobs ORDER BY id").await;
        let expected: Vec<String> = (0..count).map(|number| format!("job {number}")).collect();
        assert_eq!(held, expected, "{first_id}: {saved:?}");
        assert!(saved.is_err(), "{count}, {first_id}: {saved:?}");
        driver.close().await;
        place.close().await;
    }
}

/// Nothing of it was written, and a key of it was there before: the second Save writes it
#[tokio::test]
async fn a_lost_save_that_takes_keys_of_its_deleted_rows_is_written_once() {
    for kind in SERVERS {
        let place = make_place(kind, "keys_again").await;
        place
            .run("CREATE TABLE notes (id INT PRIMARY KEY, title VARCHAR(40))")
            .await;
        let ids = ["1", "2", "3", "4", "5", "6"];
        for id in ids {
            place
                .run(&format!("INSERT INTO notes VALUES ({id}, 'old')"))
                .await;
        }
        let edits = TableEdits {
            key_columns: names(&["id"]),
            inserts: ids
                .iter()
                .map(|id| vec![cell("id", id), cell("title", "new")])
                .collect(),
            deletes: ids.iter().map(|id| texts(&[id])).collect(),
            ..Default::default()
        };
        let (cable, driver) = place.open_by_cable().await;
        cable.cut_at_commit(CutAt::BeforeCommit, true);
        let saved = driver.save_changes(&place.name, "notes", &edits).await;
        assert!(saved.unwrap_err().starts_with(IN_DOUBT), "{kind}");
        cable.mend();
        let again = TableEdits {
            is_again: true,
            ..edits
        };
        let saved = driver.save_changes(&place.name, "notes", &again).await;
        assert_eq!(saved, Ok(12), "{kind}");
        assert_eq!(place.rows(TITLES).await, ["new"; 6], "{kind}");
        driver.close().await;
        place.close().await;
    }
}

/// A server may close the session right after its COMMIT (completion_type): the changes are saved, and no run says they
/// may not be
#[tokio::test]
async fn a_session_that_ends_after_its_commit_is_not_called_lost() {
    let place = make_place("mysql", "ended").await;
    place.run("CREATE TABLE place (id int PRIMARY KEY)").await;
    let run = async |sql: &str| {
        let run = place.driver.run_in_session("tab", &place.name, sql, false);
        run.await.unwrap()
    };
    let begun = run("SET SESSION completion_type = 2; BEGIN; INSERT INTO place VALUES (1)").await;
    assert!(begun.error.is_none() && begun.in_transaction, "{begun:?}");
    let ended = run("COMMIT").await;
    assert_eq!((&ended.error, &ended.notice), (&None, &None));
    assert!(!ended.answer_lost && !ended.in_transaction);
    assert_eq!(place.rows("SELECT id FROM place").await, ["1"]);
    let next = run("SELECT 1").await;
    assert!(
        next.error.is_none() && next.session_note.is_some(),
        "{next:?}"
    );
    place.close().await;
}

/// A table without transactions keeps the changes before the failed one: the page reads its rows again only then, else
/// the changes of the person would be lost for an error in the first one
#[tokio::test]
async fn a_save_without_transactions_says_whether_a_part_is_written() {
    let place = make_place("mysql", "in_parts").await;
    place.run("CREATE TABLE parts (id INT PRIMARY KEY, n INT NOT NULL) ENGINE = MyISAM; INSERT INTO parts VALUES (1, 1), (2, 2)").await;
    let change = |id: &str, old: &str| RowChange {
        key: texts(&[id]),
        values: vec![cell("n", "9")],
        old: vec![cell("n", old)],
    };
    for (first, second, is_part) in [("5", "2", false), ("1", "5", true)] {
        let edits = TableEdits {
            updates: vec![change("1", first), change("2", second)],
            ..Default::default()
        };
        let error = place
            .driver
            .save_changes(&place.name, "parts", &edits)
            .await
            .unwrap_err();
        assert_eq!(error.starts_with(PART_WRITTEN), is_part, "{error}");
    }
    assert_eq!(
        place.rows("SELECT id, n FROM parts ORDER BY id").await,
        ["1 9", "2 2"]
    );
    place.close().await;
}

/// WHY: "its changes are not saved" after a COMMIT that was done sends the person to run the INSERT again
#[tokio::test]
async fn a_commit_of_an_sql_tab_without_an_answer_is_not_called_lost() {
    for kind in SERVERS {
        let place = make_place(kind, "tab_commit").await;
        place.run("CREATE TABLE place (id int PRIMARY KEY)").await;
        let (cable, driver) = place.open_by_cable().await;
        let begin = "BEGIN; INSERT INTO place VALUES (1)";
        let begun = driver
            .run_in_session("tab-1", &place.name, begin, false)
            .await
            .unwrap();
        assert!(
            begun.error.is_none() && begun.in_transaction,
            "{kind}: {begun:?}"
        );
        cable.cut_at_commit(CutAt::AfterCommit, false);
        let cut = driver
            .run_in_session("tab-1", &place.name, "COMMIT", false)
            .await
            .unwrap();
        assert_eq!(
            place.rows("SELECT id FROM place").await,
            ["1"],
            "{kind}: the server did the COMMIT"
        );
        let said = format!(
            "{} {}",
            cut.error.unwrap_or_default(),
            cut.notice.unwrap_or_default()
        );
        assert!(
            said.contains("may be done or not") && !said.contains("its changes are not saved"),
            "{kind}: {said}"
        );
        assert!(!cut.in_transaction, "{kind}: no transaction is open");
        assert!(cut.answer_lost && !begun.answer_lost, "{kind}");
        driver.close().await;
        place.close().await;
    }
}

/// The rows of a script of small statements: more than one can write before its Stop
const SCRIPT_ROWS: usize = 20_000;

/// A script of INSERTs, each saved by itself, ends where it is stopped: by its Stop, by its closed tab, and by its closed
/// connection
#[tokio::test]
async fn a_stopped_script_writes_no_more() {
    let mut wrong = Vec::new();
    for kind in KINDS {
        let place = make_place(kind, "stopped").await;
        place.run("CREATE TABLE notes (id INT)").await;
        for way in ["a Stop", "a closed tab", "a closed connection"] {
            place.run("DELETE FROM notes").await;
            let driver: Arc<dyn Driver> = Arc::from(open(&place.settings).await);
            let (runner, name) = (driver.clone(), place.name.clone());
            let table = match *kind {
                "postgres" => format!("{name}.notes"),
                _ => "notes".to_string(),
            };
            let script = format!("INSERT INTO {table} VALUES (1);").repeat(SCRIPT_ROWS);
            let script =
                tokio::spawn(
                    async move { runner.run_in_session("tab", &name, &script, true).await },
                );
            while !has_notes(&place).await {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            match way {
                "a Stop" => assert_eq!(driver.cancel_query("tab").await, Ok(true), "{kind}"),
                "a closed tab" => driver.close_session("tab").await,
                _ => driver.close().await,
            }
            let at_once = count_notes(&place).await;
            let run = script.await.unwrap().unwrap();
            let written = count_notes(&place).await;
            // (the statement that ran when the Stop came may still be written)
            if written > at_once + 1 || written >= SCRIPT_ROWS || run.error.is_none() {
                wrong.push(format!(
                    "{kind}, {way}: {at_once} rows, then {written}, {:?}",
                    run.error
                ));
            }
            driver.close().await;
        }
        place.close().await;
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Has the script written a row? WHY an error is a yes: SQLite finds no moment to read while it writes without a stop
async fn has_notes(place: &Place) -> bool {
    let sql = "SELECT count(*) FROM notes";
    let run = place.driver.run_query(&place.name, sql, true).await;
    let Some(result) = run.ok().and_then(|run| run.results.into_iter().next()) else {
        return true;
    };
    result.rows[0][0] != CellValue::Text("0".to_string())
}

async fn count_notes(place: &Place) -> usize {
    let rows = place.rows("SELECT count(*) FROM notes").await;
    rows[0].parse().unwrap()
}

/// What the window check leaves running on each server when the app ends (leave_runs_behind of src-tauri/src/check.rs):
/// tests.yml asks it after the check, so it is no test by itself
#[tokio::test]
#[ignore = "it needs the window check before it"]
async fn what_ran_when_the_app_ended_was_stopped() {
    for (kind, asked) in [
        (
            "mysql",
            "SELECT count(*) FROM information_schema.processlist WHERE info LIKE 'UPDATE ozden_safety_end%'",
        ),
        (
            "postgres",
            "SELECT count(*) FROM pg_stat_activity WHERE query LIKE 'UPDATE ozden_safety_end%' AND state = 'active'",
        ),
    ] {
        let place = make_place(kind, "after_end").await;
        let mut waited = 0;
        while place.rows(asked).await != ["0"] && waited < 60 {
            tokio::time::sleep(Duration::from_millis(250)).await;
            waited += 1;
        }
        let rows = place
            .rows("SELECT count(*), sum(n) FROM ozden_safety_end.log")
            .await;
        assert_eq!(rows, ["100 0"], "{kind}: the rows, and the changed ones");
        place.close().await;
    }
}
