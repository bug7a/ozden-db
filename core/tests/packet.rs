// Bismillah
//
// packet.rs - Ozden DB v0.3
// AN IMPORT ON A SERVER WITH A SMALL max_allowed_packet, on the test server of the project. A statement of an import
// takes many rows; rows of long texts made it longer than such a server takes (shared hosting sets it low), and the
// import stopped. A test file of its own: it changes the GLOBAL max_allowed_packet of the test server for its time,
// and cargo runs the test files one after the other, so no other test meets it. It puts the default back when it
// ends, also when it fails.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

mod common;

use common::{open, run_safely, SAFETY_DATABASE};
use ozden_db_core::{
    CellValue, CsvImport, CsvOptions, DatabaseExport, DatabaseImport, Driver, DumpContent, Progress,
};

/// Bytes: the smallest packet a server of shared hosting may have is far bigger; this one is small enough to be met
/// by 500 rows of TEXT_LENGTH letters
const SMALL_PACKET: usize = 65_536;
const ROW_COUNT: usize = 500;
const TEXT_LENGTH: usize = 400;

#[tokio::test]
async fn long_rows_are_imported_on_a_server_with_a_small_packet() {
    let admin = open().await;
    set_global_packet(admin.as_ref(), &SMALL_PACKET.to_string()).await;
    let checked = tokio::spawn(check_long_rows()).await;
    // WHY DEFAULT and not the size read before: a run cut in the middle would leave the small one to be read next time
    set_global_packet(admin.as_ref(), "DEFAULT").await;
    admin.close().await;
    if let Err(failed) = checked {
        std::panic::resume_unwind(failed.into_panic());
    }
}

/// 500 rows of 400 letters (about 200 KB) into a server that takes statements of 64 KB: every row is written
async fn check_long_rows() {
    let driver = open().await;
    let sql = format!(
        "CREATE DATABASE IF NOT EXISTS {SAFETY_DATABASE}; USE {SAFETY_DATABASE}; DROP TABLE IF EXISTS long_rows; \
         CREATE TABLE long_rows (id INT PRIMARY KEY, note TEXT NOT NULL)"
    );
    let made = driver.run_query("", &sql, false).await.unwrap();
    assert_eq!(made.error, None, "the table long_rows");
    let import = CsvImport {
        database: SAFETY_DATABASE.to_string(),
        table: "long_rows".to_string(),
        options: CsvOptions {
            delimiter: ",".to_string(),
            has_header: false,
        },
        columns: vec![Some("id".to_string()), Some("note".to_string())],
        first_row: None,
    };
    let file: String = (1..=ROW_COUNT)
        .map(|id| format!("{id},{}\n", "x".repeat(TEXT_LENGTH)))
        .collect();
    let mut input: &[u8] = file.as_bytes();
    let imported = driver.import_csv(&import, &mut input).await;
    assert_eq!(imported, Ok(ROW_COUNT as u64));
    let count = run_safely(
        driver.as_ref(),
        "SELECT COUNT(*), SUM(LENGTH(note)) FROM long_rows",
    )
    .await;
    assert_eq!(
        count.results[0].rows[0],
        vec![
            CellValue::Text(ROW_COUNT.to_string()),
            CellValue::Text((ROW_COUNT * TEXT_LENGTH).to_string())
        ]
    );
    check_database_file(driver.as_ref()).await;
    run_safely(driver.as_ref(), "DROP TABLE long_rows").await;
    driver.close().await;
}

/// The file of a whole database has longer statements: this server would cut the connection in the middle, so the import
/// says it before it makes anything
async fn check_database_file(driver: &dyn Driver) {
    const NEW: &str = "ozden_safety_packet";
    let widen =
        format!("UPDATE long_rows SET note = REPEAT('x', {SMALL_PACKET} / 50) WHERE id > 0");
    let widened = driver.run_query(SAFETY_DATABASE, &widen, true).await;
    assert_eq!(widened.unwrap().error, None);
    let export = DatabaseExport {
        database: SAFETY_DATABASE.to_string(),
        content: DumpContent::All,
        tables: Some(vec!["long_rows".to_string()]),
        cancel_key: String::new(),
    };
    let mut text = Vec::new();
    let progress = Progress::default();
    driver
        .export_database(&export, &progress, &mut text)
        .await
        .unwrap();
    let file =
        std::env::temp_dir().join(format!("ozden-db-test-packet-{}.sql", std::process::id()));
    std::fs::write(&file, text).unwrap();
    let request = DatabaseImport {
        database: NEW.to_string(),
        cancel_key: String::new(),
    };
    let imported = driver
        .import_database(&request, &file, &Progress::default())
        .await;
    std::fs::remove_file(file).unwrap();
    let error = imported.unwrap_err();
    assert!(error.contains("max_allowed_packet"), "{error}");
    let databases = driver.children(&[]).await.unwrap();
    assert!(databases.iter().all(|node| node.name != NEW));
}

async fn set_global_packet(driver: &dyn Driver, size: &str) {
    let sql = format!("SET GLOBAL max_allowed_packet = {size}");
    let run = driver.run_query("", &sql, false).await.unwrap();
    assert_eq!(
        run.error, None,
        "the test server lets root set max_allowed_packet"
    );
}
