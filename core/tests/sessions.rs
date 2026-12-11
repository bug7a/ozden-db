// Bismillah
//
// sessions.rs - Ozden DB v0.3
// THE SESSION OF AN SQL TAB, on the test server of the project: a transaction stays open from one run to the next and
// is seen only in its session until COMMIT; ROLLBACK, a closed tab and a closed connection take it back; a session the
// server closed is said when a transaction was open in it, and opened again without a word when none was; a Stop ends
// the statement, not the transaction; two tabs are two sessions.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

mod common;

use common::{n_of, open, run_safely, safety_table, SAFETY_DATABASE};
use ozden_db_core::{CellValue, Driver, ExportFormat, QueryRun};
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

    // No transaction open: the server closes the session, the next run opens a new one without a word
    let id = first_text(&run_in(driver, "tab-1", "SELECT CONNECTION_ID()").await);
    run_safely(driver, &format!("KILL {id}")).await;
    let quiet = run_in(driver, "tab-1", "SELECT 1").await;
    assert_eq!(
        quiet.error, None,
        "a session lost with nothing open comes back by itself"
    );
    assert_eq!(quiet.notice, None);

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
