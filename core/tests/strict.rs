// Bismillah
//
// strict.rs - Ozden DB v0.3
// A SAVE ON A SERVER WITHOUT A STRICT MODE (sql_mode = '', common on shared hosting), on the test server of the project.
// Such a server writes 0 for "abc" in a number, or cuts a long text, with only a warning: a Save must refuse the value.
// A test file of its own: it changes the GLOBAL sql_mode of the test server for its time, and cargo runs the test
// files one after the other, so no other test meets it. It puts the default back when it ends, also when it fails.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

mod common;

use common::{n_of, open, run_safely, safety_table, SAFETY_DATABASE};
use ozden_db_core::{CellEdit, CellValue, Driver, RowChange, TableEdits};

#[tokio::test]
async fn a_save_refuses_a_value_the_server_would_change() {
    let admin = open().await;
    set_global_mode(admin.as_ref(), "''").await;
    let checked = tokio::spawn(check_the_save()).await;
    // WHY DEFAULT and not the mode read before: a run cut in the middle would leave '' to be read the next time
    set_global_mode(admin.as_ref(), "DEFAULT").await;
    admin.close().await;
    if let Err(failed) = checked {
        std::panic::resume_unwind(failed.into_panic());
    }
}

async fn check_the_save() {
    let driver = open().await;
    assert_eq!(
        text_of(driver.as_ref(), "SELECT @@SESSION.sql_mode").await,
        ""
    );
    safety_table(driver.as_ref(), "not_strict", "InnoDB").await;

    // What the server does without a strict mode: the SQL tab shows its warning
    let changed = run_safely(
        driver.as_ref(),
        "UPDATE not_strict SET n = 'abc' WHERE id = 2",
    )
    .await;
    assert_eq!(changed.results[0].warnings, 1);
    assert!(
        changed.warnings[0].starts_with("Warning 1366: "),
        "{:?}",
        changed.warnings
    );
    assert_eq!(n_of(driver.as_ref(), "not_strict", 2).await, "0");

    let error = save_n(driver.as_ref(), "abc").await.unwrap_err();
    assert!(error.starts_with("Error 1366 "), "{error}");
    assert_eq!(n_of(driver.as_ref(), "not_strict", 1).await, "10");
    let error = save_n(driver.as_ref(), "99999999999").await.unwrap_err();
    assert!(error.starts_with("Error 1264 "), "{error}");
    assert_eq!(n_of(driver.as_ref(), "not_strict", 1).await, "10");
    save_n(driver.as_ref(), "12").await.unwrap();
    assert_eq!(n_of(driver.as_ref(), "not_strict", 1).await, "12");

    run_safely(driver.as_ref(), "DROP TABLE not_strict").await;
    driver.close().await;
}

/// Saves a new n for the row 1 of the table not_strict, as the grid does
async fn save_n(driver: &dyn Driver, value: &str) -> Result<u64, String> {
    let edits = TableEdits {
        updates: vec![RowChange {
            key: vec![Some("1".to_string())],
            values: vec![CellEdit {
                column: "n".to_string(),
                value: Some(value.to_string()),
            }],
        }],
        ..TableEdits::default()
    };
    driver
        .save_changes(SAFETY_DATABASE, "not_strict", &edits)
        .await
}

async fn set_global_mode(driver: &dyn Driver, mode: &str) {
    let sql = format!("SET GLOBAL sql_mode = {mode}");
    let run = driver.run_query("", &sql, false).await.unwrap();
    assert_eq!(run.error, None, "the test server lets root set sql_mode");
}

async fn text_of(driver: &dyn Driver, sql: &str) -> String {
    match &driver.run_query("", sql, false).await.unwrap().results[0].rows[0][0] {
        CellValue::Text(text) => text.clone(),
        other => panic!("{sql}: {other:?}"),
    }
}
