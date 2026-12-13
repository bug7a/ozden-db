// Bismillah
//
// sessions.rs - Ozden DB v0.3
// THE SESSION OF AN SQL TAB, on the test server of the project: a transaction stays open from one run to the next and
// is seen only in its session until COMMIT; ROLLBACK, a closed tab and a closed connection take it back; a session the
// server closed is always said: an error before anything runs when a transaction was open in it, else a note of the run
// that goes on in the new one; a Stop ends the statement, not the transaction; two tabs are two sessions.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

#[path = "common/cable.rs"]
mod cable;
mod common;

use cable::Cable;
use common::{n_of, open, run_safely, safety_table, settings, SAFETY_DATABASE};
use ozden_db_core::{
    connect, CellValue, ConnectionSettings, Driver, ExportFormat, QueryRun, Secrets, SshTrust,
};
use std::time::Duration;

async fn run_in(driver: &dyn Driver, session: &str, sql: &str) -> QueryRun {
    driver
        .run_in_session(session, SAFETY_DATABASE, sql, false)
        .await
        .unwrap()
}

fn first_text(run: &QueryRun) -> String {
    match &run.results.last().unwrap().rows[0][0] {
        CellValue::Text(text) => text.clone(),
        CellValue::Null => "NULL".to_string(),
        other => panic!("a value {other:?}"),
    }
}

#[tokio::test]
async fn a_transaction_stays_open_from_one_run_to_the_next() {
    let driver = open().await;
    let driver = driver.as_ref();
    safety_table(driver, "session_rows", "InnoDB").await;

    let started = run_in(
        driver,
        "tab-1",
        "START TRANSACTION; UPDATE session_rows SET n = 11 WHERE id = 1",
    )
    .await;
    assert_eq!(started.error, None);
    assert!(
        started.in_transaction,
        "the transaction is open after the run"
    );
    assert_eq!(started.notice, None, "nothing is taken back");
    let seen_here = run_in(driver, "tab-1", "SELECT n FROM session_rows WHERE id = 1").await;
    assert_eq!(first_text(&seen_here), "11", "the next run sees its change");
    assert!(seen_here.in_transaction);
    assert_eq!(
        n_of(driver, "session_rows", 1).await,
        "10",
        "another session does not see it before COMMIT"
    );

    let committed = run_in(driver, "tab-1", "COMMIT").await;
    assert!(!committed.in_transaction, "COMMIT closes it");
    assert_eq!(
        n_of(driver, "session_rows", 1).await,
        "11",
        "COMMIT writes it"
    );

    run_in(
        driver,
        "tab-1",
        "START TRANSACTION; UPDATE session_rows SET n = 12 WHERE id = 1",
    )
    .await;
    let taken_back = run_in(driver, "tab-1", "ROLLBACK").await;
    assert!(!taken_back.in_transaction);
    assert_eq!(
        n_of(driver, "session_rows", 1).await,
        "11",
        "ROLLBACK takes it back"
    );

    let off = run_in(
        driver,
        "tab-1",
        "SET autocommit = 0; UPDATE session_rows SET n = 13 WHERE id = 1",
    )
    .await;
    assert!(off.in_transaction, "autocommit = 0 opens a transaction too");
    run_in(driver, "tab-1", "ROLLBACK; SET autocommit = 1").await;

    let every_row = run_in(driver, "tab-1", "UPDATE session_rows SET n = 0").await;
    assert!(every_row.every_row, "a session keeps the safe updates");
    assert_eq!(n_of(driver, "session_rows", 2).await, "20");

    driver.close_session("tab-1").await;
    run_safely(driver, "DROP TABLE session_rows").await;
    driver.close().await;
}

#[tokio::test]
async fn two_tabs_are_two_sessions() {
    let driver = open().await;
    let driver = driver.as_ref();
    run_in(driver, "tab-a", "SET @mark = 'a'").await;
    assert_eq!(
        first_text(&run_in(driver, "tab-a", "SELECT @mark").await),
        "a",
        "a SET stays for the next run"
    );
    assert_eq!(
        first_text(&run_in(driver, "tab-b", "SELECT @mark").await),
        "NULL",
        "the other tab has its own"
    );
    let id_a = first_text(&run_in(driver, "tab-a", "SELECT CONNECTION_ID()").await);
    let id_b = first_text(&run_in(driver, "tab-b", "SELECT CONNECTION_ID()").await);
    assert_ne!(id_a, id_b);
    driver.close_session("tab-a").await;
    assert_eq!(
        first_text(&run_in(driver, "tab-a", "SELECT @mark").await),
        "NULL",
        "a closed tab starts again"
    );
    driver.close().await;
}

#[tokio::test]
async fn a_closed_tab_or_connection_takes_its_transaction_back() {
    let driver = open().await;
    let driver = driver.as_ref();
    safety_table(driver, "session_close", "InnoDB").await;

    run_in(
        driver,
        "tab-1",
        "START TRANSACTION; UPDATE session_close SET n = 11 WHERE id = 1",
    )
    .await;
    driver.close_session("tab-1").await;
    // WHY a short lock wait: a row the closed session still held would make this UPDATE wait
    let free = run_safely(
        driver,
        "SET SESSION innodb_lock_wait_timeout = 2; UPDATE session_close SET n = n + 1 WHERE id = 2",
    )
    .await;
    assert_eq!(free.error, None, "the rows of a closed tab are free");
    assert_eq!(
        n_of(driver, "session_close", 1).await,
        "10",
        "a closed tab takes its change back"
    );

    run_in(
        driver,
        "tab-2",
        "START TRANSACTION; UPDATE session_close SET n = 12 WHERE id = 1",
    )
    .await;
    driver.close().await;
    let again = open().await;
    assert_eq!(
        n_of(again.as_ref(), "session_close", 1).await,
        "10",
        "a closed connection takes it back"
    );
    run_safely(again.as_ref(), "DROP TABLE session_close").await;
    again.close().await;
}

#[tokio::test]
async fn a_lost_session_is_said_when_a_transaction_was_open() {
    let driver = open().await;
    let driver = driver.as_ref();
    safety_table(driver, "session_lost", "InnoDB").await;

    // No transaction open: the server closes the session, the next run goes on in a new one
    let id = first_text(&run_in(driver, "tab-1", "SELECT CONNECTION_ID()").await);
    run_safely(driver, &format!("KILL {id}")).await;
    let quiet = run_in(driver, "tab-1", "SELECT 1").await;
    assert_eq!(
        quiet.error, None,
        "a session lost with nothing open comes back by itself"
    );
    assert_eq!(quiet.notice, None, "nothing was taken back");

    // A transaction open: the next run says it is lost, and runs nothing
    let opened = run_in(
        driver,
        "tab-1",
        "START TRANSACTION; UPDATE session_lost SET n = 11 WHERE id = 1; SELECT CONNECTION_ID()",
    )
    .await;
    assert!(opened.in_transaction);
    run_safely(driver, &format!("KILL {}", first_text(&opened))).await;
    let lost = run_in(
        driver,
        "tab-1",
        "UPDATE session_lost SET n = 99 WHERE id = 2",
    )
    .await;
    assert!(
        lost.error.as_deref().unwrap_or("").contains("was lost") && !lost.in_transaction,
        "the run says the session was lost: {:?}",
        lost.error
    );
    assert_eq!(
        n_of(driver, "session_lost", 1).await,
        "10",
        "the server took the transaction back"
    );
    assert_eq!(
        n_of(driver, "session_lost", 2).await,
        "20",
        "the run after the loss did not run"
    );
    assert_eq!(
        run_in(driver, "tab-1", "SELECT 1").await.error,
        None,
        "the next run opens a new session"
    );

    driver.close_session("tab-1").await;
    run_safely(driver, "DROP TABLE session_lost").await;
    driver.close().await;
}

#[tokio::test]
async fn a_run_in_a_new_session_says_what_is_gone() {
    let driver = open().await;
    let driver = driver.as_ref();
    safety_table(driver, "session_new", "InnoDB").await;
    let kill_the_session = async || {
        let id = first_text(&run_in(driver, "tab-1", "SELECT CONNECTION_ID()").await);
        run_safely(driver, &format!("KILL {id}")).await;
    };
    let first = run_in(driver, "tab-1", "SET @kept = 'a'").await;
    assert_eq!((first.error, first.session_note), (None, None));

    kill_the_session().await;
    let again = run_in(driver, "tab-1", "SELECT @kept").await;
    assert_eq!(again.error, None, "the run goes on");
    assert_eq!(first_text(&again), "NULL", "the variable is gone");
    let note = again.session_note.expect("the new session is said");
    assert!(note.starts_with("New session"), "{note}");
    let next = run_in(driver, "tab-1", "SELECT 1").await;
    assert_eq!(next.session_note, None, "it is said once");

    // an error of the run does not hide it
    kill_the_session().await;
    let wrong = run_in(driver, "tab-1", "SELECT no_column").await;
    assert!(wrong.error.is_some() && wrong.session_note.is_some());

    // the question about every row: the run after the yes takes its place on the page, so it says it too
    kill_the_session().await;
    let every_row = "UPDATE session_new SET n = 5";
    let asked = run_in(driver, "tab-1", every_row).await;
    assert!(asked.every_row && asked.session_note.is_some());
    let allowed = driver
        .run_in_session("tab-1", SAFETY_DATABASE, every_row, true)
        .await
        .unwrap();
    assert!(allowed.error.is_none() && allowed.session_note.is_some());
    let next = run_in(driver, "tab-1", "SELECT 1").await;
    assert_eq!(next.session_note, None);

    driver.close_session("tab-1").await;
    run_safely(driver, "DROP TABLE session_new").await;
    driver.close().await;
}

#[tokio::test]
async fn a_lost_session_without_autocommit_saves_nothing_by_itself() {
    let driver = open().await;
    let driver = driver.as_ref();
    safety_table(driver, "session_manual", "InnoDB").await;
    let manual = run_in(
        driver,
        "tab-1",
        "SET autocommit = 0; SELECT CONNECTION_ID()",
    )
    .await;
    assert!(!manual.in_transaction, "nothing is changed yet");
    run_safely(driver, &format!("KILL {}", first_text(&manual))).await;
    let insert = "INSERT INTO session_manual VALUES (3, 30)";
    let lost = run_in(driver, "tab-1", insert).await;
    run_in(driver, "tab-1", "ROLLBACK").await;
    let count = run_safely(driver, "SELECT COUNT(*) FROM session_manual").await;
    assert_eq!(
        first_text(&count),
        "2",
        "the INSERT was saved, and ROLLBACK did not take it back"
    );
    let error = lost.error.unwrap_or_default();
    assert!(error.contains("SET autocommit = 0"), "{error}");
    // said once: the new session is the one of a new tab
    let again = run_in(driver, "tab-1", "SELECT @@autocommit").await;
    assert_eq!(again.error, None);
    assert_eq!(first_text(&again), "1");

    // with a change waiting for its COMMIT: both are said
    let open = run_in(
        driver,
        "tab-1",
        "SET autocommit = 0; UPDATE session_manual SET n = 11 WHERE id = 1; SELECT CONNECTION_ID()",
    )
    .await;
    assert!(open.in_transaction);
    run_safely(driver, &format!("KILL {}", first_text(&open))).await;
    let error = run_in(driver, "tab-1", insert)
        .await
        .error
        .unwrap_or_default();
    assert!(error.contains("its changes are not saved"), "{error}");
    assert!(error.contains("SET autocommit = 0"), "{error}");
    assert_eq!(n_of(driver, "session_manual", 1).await, "10");

    driver.close_session("tab-1").await;
    run_safely(driver, "DROP TABLE session_manual").await;
    driver.close().await;
}

/// A driver that reaches the test server through a cable the test can cut
async fn open_by_cable() -> (Cable, Box<dyn Driver>) {
    let direct = settings();
    let cable = Cable::to(format!("{}:{}", direct.host, direct.port)).await;
    let by_cable = ConnectionSettings {
        host: "127.0.0.1".to_string(),
        port: cable.port,
        ..direct
    };
    let driver = connect(&by_cable, &Secrets::default(), &SshTrust::default()).await;
    (cable, driver.unwrap())
}

#[tokio::test]
async fn a_loss_is_said_also_when_the_network_comes_back_late() {
    let direct = open().await;
    safety_table(direct.as_ref(), "session_late", "InnoDB").await;
    let (cable, driver) = open_by_cable().await;
    let driver = driver.as_ref();
    let insert = "INSERT INTO session_late VALUES (3, 30)";
    let manual = run_in(driver, "tab-1", "SET autocommit = 0").await;
    assert_eq!(manual.error, None);
    cable.cut();
    let away = run_in(driver, "tab-1", insert).await;
    assert!(away.error.is_some(), "no network, no run");
    cable.mend();
    let error = run_in(driver, "tab-1", insert)
        .await
        .error
        .unwrap_or_default();
    run_in(driver, "tab-1", "ROLLBACK").await;
    let count = run_safely(direct.as_ref(), "SELECT COUNT(*) FROM session_late").await;
    assert_eq!(
        first_text(&count),
        "2",
        "the INSERT was saved, and ROLLBACK did not take it back"
    );
    assert!(error.contains("SET autocommit = 0"), "{error}");

    run_in(driver, "tab-2", "SET @kept = 'a'").await;
    cable.cut();
    for _ in 0..2 {
        assert!(run_in(driver, "tab-2", "SELECT 1").await.error.is_some());
    }
    cable.mend();
    let back = run_in(driver, "tab-2", "SELECT @kept").await;
    assert_eq!(first_text(&back), "NULL");
    assert!(back.session_note.is_some(), "the new session is said");

    driver.close_session("tab-1").await;
    driver.close_session("tab-2").await;
    run_safely(direct.as_ref(), "DROP TABLE session_late").await;
    direct.close().await;
}

async fn export_in(driver: &dyn Driver, session: &str, sql: &str) -> Result<String, String> {
    let mut out: Vec<u8> = Vec::new();
    driver
        .export_query(session, SAFETY_DATABASE, sql, ExportFormat::Csv, &mut out)
        .await?;
    Ok(String::from_utf8(out).unwrap())
}

#[tokio::test]
async fn an_export_has_the_rows_its_tab_shows() {
    let driver = open().await;
    let driver = driver.as_ref();
    safety_table(driver, "session_export", "InnoDB").await;
    run_in(
        driver,
        "tab-1",
        "SET @least = 15; CREATE TEMPORARY TABLE picked AS SELECT id FROM session_export WHERE id = 1",
    )
    .await;
    let by_variable = "SELECT id FROM session_export WHERE n >= @least";
    assert_eq!(first_text(&run_in(driver, "tab-1", by_variable).await), "2");
    assert_eq!(
        export_in(driver, "tab-1", by_variable).await,
        Ok("\u{feff}id\r\n2\r\n".to_string())
    );
    assert_eq!(
        export_in(driver, "tab-1", "SELECT id FROM picked").await,
        Ok("\u{feff}id\r\n1\r\n".to_string())
    );
    let changing = "WITH x AS (SELECT 1) DELETE FROM session_export WHERE id = 1";
    assert!(export_in(driver, "tab-1", changing).await.is_err());
    assert_eq!(n_of(driver, "session_export", 1).await, "10");

    // a transaction that is open is neither committed nor taken back
    let opened = run_in(
        driver,
        "tab-1",
        "START TRANSACTION; UPDATE session_export SET n = 11 WHERE id = 1; SELECT CONNECTION_ID()",
    )
    .await;
    let error = export_in(driver, "tab-1", by_variable).await.unwrap_err();
    assert!(error.contains("transaction open"), "{error}");
    assert_eq!(n_of(driver, "session_export", 1).await, "10");
    let seen = run_in(driver, "tab-1", "SELECT n FROM session_export WHERE id = 1").await;
    assert_eq!(first_text(&seen), "11");
    run_in(driver, "tab-1", "ROLLBACK").await;

    // a lost session has no variables: said, not an empty file
    run_safely(driver, &format!("KILL {}", first_text(&opened))).await;
    let error = export_in(driver, "tab-1", by_variable).await.unwrap_err();
    assert!(error.contains("was lost"), "{error}");

    driver.close_session("tab-1").await;
    run_safely(driver, "DROP TABLE session_export").await;
    driver.close().await;
}

/// WHY these types: a FLOAT is read with a statement the library prepares, a TIMESTAMP of an SQL file with another one
#[tokio::test]
async fn the_same_text_after_a_use_reads_the_other_database() {
    let driver = open().await;
    let driver = driver.as_ref();
    for (name, row) in [("a", "1, 12.5"), ("b", "9, 7.89")] {
        let made = format!(
            "DROP DATABASE IF EXISTS ozden_safety_use_{name}; CREATE DATABASE ozden_safety_use_{name}; \
             CREATE TABLE ozden_safety_use_{name}.events (id INT, cost FLOAT, seen TIMESTAMP NULL); \
             INSERT INTO ozden_safety_use_{name}.events VALUES ({row}, '2026-01-02 03:04:05')"
        );
        run_safely(driver, &made).await;
    }
    let sql = "SELECT * FROM events";
    for (name, id, cost) in [("a", "1", "12.5"), ("b", "9", "7.89"), ("a", "1", "12.5")] {
        let run = driver
            .run_in_session("tab-use", "", &format!("USE ozden_safety_use_{name}"), true)
            .await
            .unwrap();
        assert_eq!(run.error, None);
        let seen = driver
            .run_in_session("tab-use", "", sql, true)
            .await
            .unwrap();
        assert_eq!(first_text(&seen), id, "the run in {name}");
        for format in [ExportFormat::Csv, ExportFormat::Sql] {
            let mut out: Vec<u8> = Vec::new();
            driver
                .export_query("tab-use", "", sql, format, &mut out)
                .await
                .unwrap();
            let file = String::from_utf8(out).unwrap();
            assert!(file.contains(cost), "the file of {name}: {file}");
        }
    }
    driver.close_session("tab-use").await;
    run_safely(
        driver,
        "DROP DATABASE ozden_safety_use_a; DROP DATABASE ozden_safety_use_b",
    )
    .await;
}

#[tokio::test]
async fn a_stop_ends_the_statement_not_the_transaction() {
    let opened = open().await;
    let driver: std::sync::Arc<dyn Driver> = std::sync::Arc::from(opened);
    safety_table(driver.as_ref(), "session_stop", "InnoDB").await;
    run_in(
        driver.as_ref(),
        "tab-1",
        "START TRANSACTION; UPDATE session_stop SET n = 11 WHERE id = 1",
    )
    .await;

    let running = driver.clone();
    let sleep =
        tokio::spawn(async move { run_in(running.as_ref(), "tab-1", "SELECT SLEEP(5)").await });
    let mut stopped = false;
    for _ in 0..50 {
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(
            !driver.cancel_query("tab-2").await.unwrap(),
            "another tab has no query to stop"
        );
        if driver.cancel_query("tab-1").await.unwrap() {
            stopped = true;
            break;
        }
    }
    assert!(stopped, "the query of the tab was stopped");
    let run = sleep.await.unwrap();
    assert!(
        run.millis < 4000,
        "it ended before its 5 s: {} ms",
        run.millis
    );
    assert!(run.in_transaction, "the transaction is still open");
    let seen = run_in(
        driver.as_ref(),
        "tab-1",
        "SELECT n FROM session_stop WHERE id = 1",
    )
    .await;
    assert_eq!(first_text(&seen), "11", "its change is still there");
    run_in(driver.as_ref(), "tab-1", "ROLLBACK").await;

    driver.close_session("tab-1").await;
    run_safely(driver.as_ref(), "DROP TABLE session_stop").await;
    driver.close().await;
}
