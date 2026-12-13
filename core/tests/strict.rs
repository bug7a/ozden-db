// Bismillah
//
// strict.rs - Ozden DB v0.3
// THE WRITES ON A SERVER SET OTHERWISE, on the test server of the project. Without a strict mode (sql_mode = '', common
// on shared hosting) a server writes 0 for "abc" in a number, or cuts a long text, with only a warning: a Save and a
// change of a type must refuse the value. With NO_BACKSLASH_ESCAPES a backslash in a text is a backslash: a column
// written again must keep it as it is. A test file of its own: it changes the GLOBAL sql_mode of the test server for
// its time, and cargo runs the test files one after the other, so no other test meets it. It puts the default back
// when it ends, also when it fails.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

mod common;

use common::{n_of, open, run_safely, safety_table, SAFETY_DATABASE};
use ozden_db_core::{
    CellEdit, CellValue, ColumnDefault, ColumnDefinition, CsvImport, CsvOptions, Driver, RowChange,
    SchemaChange, TableEdits,
};

#[tokio::test]
async fn the_data_is_kept_on_a_server_set_otherwise() {
    let admin = open().await;
    set_global_mode(admin.as_ref(), "''").await;
    let mut checked = tokio::spawn(async {
        check_the_save().await;
        check_a_change_of_type().await;
        check_an_import().await;
    })
    .await;
    if checked.is_ok() {
        set_global_mode(admin.as_ref(), "'NO_BACKSLASH_ESCAPES'").await;
        checked = tokio::spawn(check_backslashes()).await;
    }
    // WHY DEFAULT and not the mode read before: a run cut in the middle would leave '' to be read the next time
    set_global_mode(admin.as_ref(), "DEFAULT").await;
    admin.close().await;
    if let Err(failed) = checked {
        std::panic::resume_unwind(failed.into_panic());
    }
}

/// Without a strict mode the server would turn 300 into 127 in a TINYINT: the change must fail and keep 300
async fn check_a_change_of_type() {
    let driver = open().await;
    safety_table(driver.as_ref(), "not_strict_type", "InnoDB").await;
    run_safely(
        driver.as_ref(),
        "UPDATE not_strict_type SET n = 300 WHERE id = 2",
    )
    .await;
    let change = SchemaChange::ChangeColumn {
        name: "n".to_string(),
        column: ColumnDefinition {
            name: "n".to_string(),
            type_name: "tinyint".to_string(),
            is_nullable: false,
            default: ColumnDefault::None,
            is_auto: false,
            on_update: String::new(),
            comment: String::new(),
            charset: String::new(),
            collation: String::new(),
        },
    };
    let error = driver
        .change_schema(SAFETY_DATABASE, "not_strict_type", &change)
        .await
        .unwrap_err();
    assert!(error.starts_with("Error 1264 "), "{error}");
    assert_eq!(n_of(driver.as_ref(), "not_strict_type", 2).await, "300");
    run_safely(driver.as_ref(), "DROP TABLE not_strict_type").await;
    driver.close().await;
}

/// Without a strict mode the server would import "abc" as 0 and a long number as its largest value: the import
/// must fail and write nothing
async fn check_an_import() {
    let driver = open().await;
    safety_table(driver.as_ref(), "not_strict_import", "InnoDB").await;
    let import = CsvImport {
        database: SAFETY_DATABASE.to_string(),
        table: "not_strict_import".to_string(),
        options: CsvOptions {
            delimiter: ",".to_string(),
            has_header: false,
        },
        columns: vec![Some("id".to_string()), Some("n".to_string())],
        first_row: None,
    };
    for file in ["3,30\n4,abc\n", "3,99999999999\n"] {
        let mut input: &[u8] = file.as_bytes();
        let error = driver.import_csv(&import, &mut input).await.unwrap_err();
        assert!(error.contains("Nothing is imported."), "{error}");
        let count = run_safely(driver.as_ref(), "SELECT COUNT(*) FROM not_strict_import").await;
        assert_eq!(
            count.results[0].rows[0][0],
            CellValue::Text("2".to_string()),
            "{file}"
        );
    }
    run_safely(driver.as_ref(), "DROP TABLE not_strict_import").await;
    driver.close().await;
}

/// With NO_BACKSLASH_ESCAPES, a default and a comment with a backslash are written again as they are
async fn check_backslashes() {
    let driver = open().await;
    safety_table(driver.as_ref(), "backslashes", "InnoDB").await;
    let made = run_safely(
        driver.as_ref(),
        "ALTER TABLE backslashes ADD code VARCHAR(20) NOT NULL DEFAULT 'a\\b' COMMENT 'it''s c\\d'",
    )
    .await;
    assert_eq!(made.error, None);
    let structure = driver
        .table_structure(SAFETY_DATABASE, "backslashes")
        .await
        .unwrap();
    let code = structure.columns.last().unwrap();
    // WHY MariaDB locks it: it writes the default quoted with its backslash doubled ('a\\b'), and how it does so in
    // this mode is not certain: the column is changed in the SQL tab, never guessed
    if driver.server_version().to_lowercase().contains("mariadb") {
        assert!(code.definition.is_none(), "{:?}", code.default_value);
        assert!(
            code.locked_reason.contains("default"),
            "{}",
            code.locked_reason
        );
    } else {
        assert_eq!(code.default_value.as_deref(), Some("a\\b"));
        let change = SchemaChange::ChangeColumn {
            name: "code".to_string(),
            column: code.definition.clone().unwrap(),
        };
        driver
            .change_schema(SAFETY_DATABASE, "backslashes", &change)
            .await
            .unwrap();
        let again = driver
            .table_structure(SAFETY_DATABASE, "backslashes")
            .await
            .unwrap();
        assert_eq!(again.create_sql, structure.create_sql);
    }
    // The link to a value with a backslash finds its rows in this mode too
    let filter = driver
        .row_filter(
            &["code".to_string()],
            &[CellValue::Text("a\\b".to_string())],
        )
        .unwrap();
    let sql = format!("SELECT COUNT(*) FROM backslashes WHERE {filter}");
    assert_eq!(
        run_safely(driver.as_ref(), &sql).await.results[0].rows[0][0],
        CellValue::Text("2".to_string())
    );
    run_safely(driver.as_ref(), "DROP TABLE backslashes").await;
    driver.close().await;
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
                ..Default::default()
            }],
            old: Vec::new(),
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
