// Bismillah
//
// conflicts.rs - Ozden DB v0.3
// TWO SESSIONS, ONE CELL, on the test server of the project: a Save compares each changed cell with the value the grid
// read, so a cell another session changed since then is not written over (the case of a letter too, in a collation
// that ignores it), and the error says which. The first test keeps the data of the person working: a cell saved with
// the value it was read with never meets a conflict that is not there (a float, a JSON, a fraction of a second, a
// collation of its own, the largest BIGINT...).
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

mod common;

use common::{open, run_safely, safety_table, SAFETY_DATABASE};
use ozden_db_core::{CellEdit, CellValue, Driver, PageRequest, RowChange, TableEdits};

/// The sample tables, copied into the database of the tests
const SAMPLE_TABLES: &[&str] = &[
    "customers",
    "products",
    "orders",
    "order_items",
    "odd `name",
];
/// The first rows of each table that are saved again
const ROWS_SAVED: u64 = 40;
const ZERO_DATE: &str = "0000-00-00";

/// The hard table in the collation the server knows: MariaDB has no utf8mb4_0900_ai_ci (10.11), its uca1400_ai_ci is
/// the same kind (Unicode, no case, no accents)
fn hard_table(server_version: &str) -> String {
    if server_version.to_lowercase().contains("mariadb") {
        return HARD_TABLE.replace("utf8mb4_0900_ai_ci", "utf8mb4_uca1400_ai_ci");
    }
    HARD_TABLE.to_string()
}

/// A table of the values that are hard to compare: a float, a JSON, a time with a fraction, a collation of its own,
/// the zero dates of an old table (written out of a strict mode)...
const HARD_TABLE: &str = "CREATE TABLE same_values (
    id INT PRIMARY KEY,
    code VARCHAR(20) CHARACTER SET utf8mb4 COLLATE utf8mb4_0900_ai_ci NULL,
    latin VARCHAR(20) CHARACTER SET latin1 NULL,
    ascii_code CHAR(3) CHARACTER SET ascii COLLATE ascii_bin NULL,
    size ENUM('small', 'it''s big') NULL,
    tags SET('a', 'b') NULL,
    ratio DOUBLE NULL,
    small_ratio FLOAT NULL,
    price DECIMAL(30, 10) NULL,
    big BIGINT UNSIGNED NULL,
    at DATETIME(3) NULL,
    day DATE NULL,
    stamp TIMESTAMP(6) NULL,
    clock TIME(2) NULL,
    born YEAR NULL,
    note JSON NULL,
    long_text TEXT NULL
);
INSERT INTO same_values VALUES
    (1, 'İzmir ✓ 😀', 'café', 'AbC', 'it''s big', 'a,b', 0.1, 0.1, 12345678901234567890.0123456789, 18446744073709551615,
     '2026-12-05 10:11:12.345', '2026-12-05', '2026-12-05 10:11:12.123456', '-838:59:59.00', 2155, '{\"a\": [1, 2.50, \"x\"]}',
     'a \\\\ b ''c'' \\n'),
    (2, 'it''s', NULL, NULL, 'small', '', -1.5e300, 3.4e38, 0.0000000001, 0, '1000-01-01 00:00:00', NULL, NULL, '00:00:00',
     1901, 'null', REPEAT('long ', 2000)),
    (3, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL);
SET SESSION sql_mode = '';
INSERT INTO same_values (id, at, day, clock) VALUES (4, '0000-00-00 00:00:00', '0000-00-00', '00:00:00');
SET SESSION sql_mode = DEFAULT";

async fn first_page(driver: &dyn Driver, table: &str) -> ozden_db_core::TablePage {
    let request = PageRequest {
        database: SAFETY_DATABASE.to_string(),
        table: table.to_string(),
        filter: String::new(),
        order_by: String::new(),
        descending: false,
        offset: 0,
        limit: ROWS_SAVED,
        known_total: None,
        cancel_key: String::new(),
        skip_count: false,
        listed_for: None,
    };
    driver.table_page(&request).await.unwrap()
}

fn text_of(cell: &CellValue) -> Option<Option<String>> {
    match cell {
        CellValue::Null => Some(None),
        CellValue::Text(text) => Some(Some(text.clone())),
        CellValue::Binary { .. } => None,
    }
}

/// Saves every cell of the first rows again with the value read (a zero date: a real one), compared with the value read
/// as the grid does: no cell may meet a conflict that is not there. Returns the count of the cells saved.
async fn save_every_cell(driver: &dyn Driver, table: &str) -> usize {
    let page = first_page(driver, table).await;
    let info = &page.info;
    let mut saved = 0;
    for row in &page.rows {
        let key: Vec<Option<String>> = info
            .key
            .iter()
            .map(|name| {
                let place = info
                    .columns
                    .iter()
                    .position(|column| &column.name == name)
                    .unwrap();
                text_of(&row[place]).flatten()
            })
            .collect();
        for (place, column) in info.columns.iter().enumerate() {
            // WHY: bytes are not changed in the grid
            if column.kind == "binary" {
                continue;
            }
            let Some(value) = text_of(&row[place]) else {
                continue;
            };
            let old = CellEdit {
                column: column.name.clone(),
                value: value.clone(),
                ..Default::default()
            };
            // WHY another date: a strict Save refuses to write a zero date, it may only replace one
            let cell = CellEdit {
                column: column.name.clone(),
                value: value.map(|text| text.replace(ZERO_DATE, "2026-12-05")),
                ..Default::default()
            };
            let edits = TableEdits {
                updates: vec![RowChange {
                    key: key.clone(),
                    values: vec![cell],
                    old: vec![old],
                }],
                ..TableEdits::default()
            };
            let result = driver.save_changes(SAFETY_DATABASE, table, &edits).await;
            assert_eq!(result, Ok(1), "{table}.{} of the row {key:?}", column.name);
            saved += 1;
        }
    }
    saved
}

#[tokio::test]
async fn a_cell_saved_with_the_value_read_meets_no_conflict() {
    let driver = open().await;
    safety_table(driver.as_ref(), "same_holder", "InnoDB").await;
    for table in SAMPLE_TABLES {
        let copy = format!("same {table}");
        let sql = format!(
            "DROP TABLE IF EXISTS `{copy}`; CREATE TABLE `{copy}` LIKE shop.`{table}`; \
             INSERT INTO `{copy}` SELECT * FROM shop.`{table}` ORDER BY 1 LIMIT {ROWS_SAVED}",
            copy = copy.replace('`', "``"),
            table = table.replace('`', "``")
        );
        let made = run_safely(driver.as_ref(), &sql).await;
        assert_eq!(made.error, None, "{table}");
        assert!(save_every_cell(driver.as_ref(), &copy).await > 0, "{table}");
        run_safely(
            driver.as_ref(),
            &format!("DROP TABLE `{}`", copy.replace('`', "``")),
        )
        .await;
    }
    let made = run_safely(
        driver.as_ref(),
        &format!(
            "DROP TABLE IF EXISTS same_values; {}",
            hard_table(&driver.server_version())
        ),
    )
    .await;
    assert_eq!(made.error, None, "the hard table");
    assert_eq!(
        save_every_cell(driver.as_ref(), "same_values").await,
        4 * 17
    );
    run_safely(driver.as_ref(), "DROP TABLE same_values, same_holder").await;
    driver.close().await;
}

fn change(id: &str, column: &str, value: &str, old: Option<&str>) -> TableEdits {
    TableEdits {
        updates: vec![RowChange {
            key: vec![Some(id.to_string())],
            values: vec![CellEdit {
                column: column.to_string(),
                value: Some(value.to_string()),
                ..Default::default()
            }],
            old: vec![CellEdit {
                column: column.to_string(),
                value: old.map(str::to_string),
                ..Default::default()
            }],
        }],
        ..TableEdits::default()
    }
}

async fn value_of(driver: &dyn Driver, column: &str, id: u32) -> CellValue {
    let sql = format!("SELECT `{column}` FROM two_sessions WHERE id = {id}");
    run_safely(driver, &sql).await.results[0].rows[0][0].clone()
}

fn text(value: &str) -> CellValue {
    CellValue::Text(value.to_string())
}

#[tokio::test]
async fn a_cell_another_session_changed_is_not_written_over() {
    let opened = open().await;
    let driver = opened.as_ref();
    safety_table(driver, "two_sessions_holder", "InnoDB").await;
    let made = run_safely(
        driver,
        "DROP TABLE IF EXISTS two_sessions; \
         CREATE TABLE two_sessions (id INT PRIMARY KEY, name VARCHAR(20) NOT NULL, n INT NOT NULL, note TEXT NULL); \
         INSERT INTO two_sessions VALUES (1, 'Ann', 10, NULL), (2, 'Bob', 20, 'x'), (3, 'Can', 30, NULL)",
    )
    .await;
    assert_eq!(made.error, None);
    // What another session does after the grid read the rows
    run_safely(
        driver,
        "UPDATE two_sessions SET name = 'ANN' WHERE id = 1; UPDATE two_sessions SET note = 'new' WHERE id = 3; \
         UPDATE two_sessions SET n = 21 WHERE id = 2; DELETE FROM two_sessions WHERE id = 2 AND n = 0",
    )
    .await;

    let error = driver
        .save_changes(
            SAFETY_DATABASE,
            "two_sessions",
            &change("1", "name", "Anna", Some("Ann")),
        )
        .await
        .unwrap_err();
    assert!(
        error.starts_with("Another session changed name of the row id = 1 after it was read."),
        "only the case changed, in a collation that ignores it: {error}"
    );
    assert_eq!(value_of(driver, "name", 1).await, text("ANN"));

    let error = driver
        .save_changes(
            SAFETY_DATABASE,
            "two_sessions",
            &change("3", "note", "mine", None),
        )
        .await
        .unwrap_err();
    assert!(
        error.starts_with("Another session changed note of the row id = 3"),
        "{error}"
    );
    assert_eq!(value_of(driver, "note", 3).await, text("new"));

    // Another cell of the row changed: the cell of the grid is still written, the other one kept
    let saved = driver
        .save_changes(
            SAFETY_DATABASE,
            "two_sessions",
            &change("2", "name", "Bora", Some("Bob")),
        )
        .await;
    assert_eq!(saved, Ok(1));
    assert_eq!(value_of(driver, "n", 2).await, text("21"));

    run_safely(driver, "DELETE FROM two_sessions WHERE id = 2").await;
    let error = driver
        .save_changes(
            SAFETY_DATABASE,
            "two_sessions",
            &change("2", "name", "Bob", Some("Bora")),
        )
        .await
        .unwrap_err();
    assert!(
        error.starts_with("The row id = 2 is not in the table any more"),
        "{error}"
    );

    // One conflict in a Save of many: nothing of it is written
    let mut both = change("1", "n", "11", Some("10"));
    both.updates
        .extend(change("1", "name", "Anna", Some("Ann")).updates);
    assert!(driver
        .save_changes(SAFETY_DATABASE, "two_sessions", &both)
        .await
        .is_err());
    assert_eq!(value_of(driver, "n", 1).await, text("10"));

    run_safely(driver, "DROP TABLE two_sessions, two_sessions_holder").await;
    opened.close().await;
}

#[tokio::test]
async fn a_float_or_a_json_another_session_changed_is_not_written_over() {
    let driver = open().await;
    safety_table(driver.as_ref(), "measured", "InnoDB").await;
    let made = run_safely(
        driver.as_ref(),
        "ALTER TABLE measured ADD ratio DOUBLE NULL, ADD small_ratio FLOAT NULL, ADD note JSON NULL; \
         UPDATE measured SET ratio = 0.1, small_ratio = 0.1, note = '{\"a\": 1}' WHERE id > 0",
    )
    .await;
    assert_eq!(made.error, None);
    let read = first_page(driver.as_ref(), "measured").await;
    let row = |id: &str| {
        let mut rows = read.rows.iter();
        rows.find(|row| text_of(&row[0]) == Some(Some(id.to_string())))
            .unwrap()
    };
    // The last digit of a number, a word of a JSON
    run_safely(
        driver.as_ref(),
        "UPDATE measured SET ratio = 0.10000000000000002, small_ratio = 0.10000001, note = '{\"a\": 2}' WHERE id = 1",
    )
    .await;
    for (name, value) in [("ratio", "5"), ("small_ratio", "5"), ("note", "{}")] {
        let mut columns = read.info.columns.iter();
        let place = columns.position(|column| column.name == name).unwrap();
        let edits = |id: &str| {
            let old = text_of(&row(id)[place]).flatten();
            change(id, name, value, old.as_deref())
        };
        let refused = driver
            .save_changes(SAFETY_DATABASE, "measured", &edits("1"))
            .await
            .unwrap_err();
        assert!(
            refused.starts_with(&format!("Another session changed {name} of the row id = 1")),
            "{name}: {refused}"
        );
        let saved = driver
            .save_changes(SAFETY_DATABASE, "measured", &edits("2"))
            .await;
        assert_eq!(saved, Ok(1), "{name}: the row nobody else changed");
    }
    run_safely(driver.as_ref(), "DROP TABLE measured").await;
    driver.close().await;
}

#[tokio::test]
async fn a_space_another_session_wrote_at_the_end_is_a_change() {
    let driver = open().await;
    safety_table(driver.as_ref(), "space_values", "InnoDB").await;
    let made = run_safely(
        driver.as_ref(),
        "ALTER TABLE space_values ADD code VARCHAR(20) NULL, ADD old_code VARCHAR(20) CHARACTER SET latin1 NULL; \
         UPDATE space_values SET code = 'A ', old_code = 'é ' WHERE id = 1",
    )
    .await;
    assert_eq!(made.error, None);
    for (name, read) in [("code", "A"), ("old_code", "é")] {
        let edits = |old: &str| TableEdits {
            updates: vec![RowChange {
                key: vec![Some("1".to_string())],
                values: vec![CellEdit {
                    column: name.to_string(),
                    value: Some("B".to_string()),
                    ..Default::default()
                }],
                old: vec![CellEdit {
                    column: name.to_string(),
                    value: Some(old.to_string()),
                    ..Default::default()
                }],
            }],
            ..Default::default()
        };
        let save = |edits: TableEdits| {
            let driver = &driver;
            async move {
                driver
                    .save_changes(SAFETY_DATABASE, "space_values", &edits)
                    .await
            }
        };
        let error = save(edits(read)).await;
        assert!(error.is_err(), "{name} was written over: {error:?}");
        assert_eq!(save(edits(&format!("{read} "))).await, Ok(1), "{name}");
    }
    run_safely(driver.as_ref(), "DROP TABLE space_values").await;
    driver.close().await;
}
