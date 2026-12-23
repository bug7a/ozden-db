// Bismillah
//
// sqlite.rs - Ozden DB v0.4
// THE DRIVER OF SQLITE on a file of its own in the folder of the temporary files (no server is needed): the values as
// the page gets them, the rowid of a table without a primary key, a Save that finds a change of another connection,
// the question before an UPDATE or a DELETE of every row, the sessions of the SQL tabs and their Stop, the structure
// and its changes, an export and an import.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

#[path = "common/conditions.rs"]
mod conditions;
#[path = "common/locked.rs"]
mod locked;
#[path = "common/offered.rs"]
mod offered;

use ozden_db_core::{
    connect, create_sqlite_file, BytesStart, CellEdit, CellRequest, CellValue, ColumnDefault,
    ColumnDefinition, ConnectionSettings, CsvImport, CsvOptions, DatabaseChange, Driver,
    ExportFormat, ForeignKey, LinkAsk, PageRequest, QueryRun, RowChange, SchemaChange, Secrets,
    SshTrust, TableEdits, TablePage,
};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Duration;

static LAST_FILE: AtomicU32 = AtomicU32::new(0);

const SHOP: &str = "
    CREATE TABLE customers (id INTEGER PRIMARY KEY, name TEXT NOT NULL, code TEXT COLLATE NOCASE, score REAL,
        photo BLOB, joined DATETIME DEFAULT CURRENT_TIMESTAMP, city TEXT DEFAULT 'İzmir');
    CREATE TABLE orders (id INTEGER PRIMARY KEY, customer_id INTEGER REFERENCES customers ON DELETE CASCADE,
        total NUMERIC);
    CREATE INDEX orders_by_customer ON orders (customer_id);
    CREATE TABLE notes (body TEXT);
    CREATE TABLE loose (k PRIMARY KEY, v);
    CREATE TABLE odd (rowid TEXT, v TEXT);
    CREATE VIEW big_orders AS SELECT * FROM orders WHERE total > 100;
    INSERT INTO customers (id, name, code, score, photo) VALUES
        (1, 'Ayşe', 'a', 0.1, X'89504E47'), (2, 'Can', 'b', 3.0, NULL), (3, 'it''s', NULL, 1e20, NULL);
    INSERT INTO orders (id, customer_id, total) VALUES (10, 1, 250), (11, 1, 40), (12, 2, 99.5);
    CREATE TRIGGER orders_count AFTER INSERT ON orders BEGIN
        UPDATE customers SET score = coalesce(score, 0) + 1 WHERE id = new.customer_id;
    END;
    INSERT INTO notes (body) VALUES ('first'), ('second');
    INSERT INTO loose VALUES ('5', 'text five'), (6, 'number six');
";

const FILE_START: &str = "ozden-db-test-";

/// A new database file of the test, in the folder of the temporary files (the first one deletes the files of the
/// runs before: a file of this run stays until the next one, to be looked at)
fn new_file() -> PathBuf {
    let number = LAST_FILE.fetch_add(1, Ordering::SeqCst);
    let folder = std::env::temp_dir();
    let start = format!("{FILE_START}{}-", std::process::id());
    if number == 0 {
        delete_old_files(&folder, &start);
    }
    let path = folder.join(format!("{start}{number}.sqlite"));
    let _ = std::fs::remove_file(&path);
    path
}

fn delete_old_files(folder: &std::path::Path, start_of_this_run: &str) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with(FILE_START) && !name.starts_with(start_of_this_run) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

fn settings_of(file: &Path) -> ConnectionSettings {
    ConnectionSettings {
        kind: "sqlite".to_string(),
        host: String::new(),
        port: 0,
        user: String::new(),
        file: file.to_string_lossy().to_string(),
        database: String::new(),
        use_tls: false,
        ssh: None,
        read_only: false,
    }
}

async fn open(file: &Path) -> Box<dyn Driver> {
    connect(
        &settings_of(file),
        &Secrets::default(),
        &SshTrust::default(),
    )
    .await
    .expect("the file opens")
}

/// A new file with the tables of SHOP
async fn shop() -> Box<dyn Driver> {
    let file = new_file();
    create_sqlite_file(&file.to_string_lossy()).expect("a new file");
    let driver = open(&file).await;
    let run = driver.run_query("", SHOP, false).await.unwrap();
    assert_eq!(run.error, None);
    driver
}

fn request(table: &str, filter: &str) -> PageRequest {
    PageRequest {
        database: "main".to_string(),
        table: table.to_string(),
        filter: filter.to_string(),
        order_by: String::new(),
        descending: false,
        offset: 0,
        limit: 100,
        known_total: None,
        cancel_key: String::new(),
        skip_count: false,
        listed_for: None,
    }
}

fn text(value: &str) -> CellValue {
    CellValue::Text(value.to_string())
}

fn edit(column: &str, value: Option<&str>) -> CellEdit {
    CellEdit {
        column: column.to_string(),
        value: value.map(str::to_string),
        ..Default::default()
    }
}

fn change(key: &[&str], values: Vec<CellEdit>, old: Vec<CellEdit>) -> TableEdits {
    TableEdits {
        updates: vec![RowChange {
            key: key.iter().map(|value| Some(value.to_string())).collect(),
            values,
            old,
        }],
        ..TableEdits::default()
    }
}

/// A file chosen for a cell, with its bytes put in (as the app does before a Save)
fn file_edit(column: &str, bytes: &[u8]) -> CellEdit {
    CellEdit {
        column: column.to_string(),
        file: Some("file-1".to_string()),
        bytes: Some(Arc::new(bytes.to_vec())),
        ..Default::default()
    }
}

/// The size and the first 16 bytes of a value, as the page has them
fn start_of(bytes: &[u8]) -> BytesStart {
    BytesStart {
        binary: bytes.len() as u64,
        hex: bytes
            .iter()
            .take(16)
            .map(|byte| format!("{byte:02X}"))
            .collect(),
    }
}

/// A cell of bytes as the page read it (None: NULL)
fn read_bytes(column: &str, bytes: Option<&[u8]>) -> CellEdit {
    CellEdit {
        column: column.to_string(),
        bytes_start: bytes.map(start_of),
        ..Default::default()
    }
}

fn cell_of(id: &str, column: &str, bytes: &[u8]) -> CellRequest {
    CellRequest {
        key: vec![Some(id.to_string())],
        column: column.to_string(),
        bytes_start: start_of(bytes),
    }
}

/// The bytes of a value cut by Show SQL: the hex of its first 32 bytes and its size
fn shown_start(bytes: &[u8]) -> String {
    let hex: String = bytes
        .iter()
        .take(32)
        .map(|byte| format!("{byte:02X}"))
        .collect();
    format!("{hex}' /* the first 32 of {} bytes */", bytes.len())
}

/// A CSV file with a header whose values go into columns of table, in their order
fn import_of(table: &str, columns: &[&str]) -> CsvImport {
    CsvImport {
        database: "main".to_string(),
        table: table.to_string(),
        options: CsvOptions {
            delimiter: ",".to_string(),
            has_header: true,
        },
        columns: columns.iter().map(|name| Some(name.to_string())).collect(),
    }
}

async fn rows(driver: &dyn Driver, table: &str, filter: &str) -> Vec<Vec<CellValue>> {
    driver
        .table_page(&request(table, filter))
        .await
        .unwrap()
        .rows
}

async fn first_value(driver: &dyn Driver, sql: &str) -> CellValue {
    let run: QueryRun = driver.run_query("", sql, false).await.unwrap();
    assert_eq!(run.error, None, "{sql}");
    run.results[0].rows[0][0].clone()
}

#[tokio::test]
async fn the_keys_of_the_file_and_the_select_of_a_page() {
    let driver = shop().await;
    let keys = driver.database_foreign_keys("main").await.unwrap();
    assert_eq!(keys.len(), 1);
    assert_eq!(
        (keys[0].table.as_str(), keys[0].referenced_table.as_str()),
        ("orders", "customers")
    );
    assert_eq!(keys[0].columns, vec!["customer_id"]);
    assert_eq!(keys[0].referenced_columns, vec!["id"]);

    let mut page = request("orders", "total > 50");
    page.order_by = "total".to_string();
    page.offset = 100;
    assert_eq!(
        driver.page_sql(&page).await.unwrap(),
        "SELECT *\nFROM \"main\".\"orders\"\nWHERE total > 50\nORDER BY \"total\" ASC, \"id\" ASC\nLIMIT 100 OFFSET 100;"
    );
    let notes = driver.page_sql(&request("notes", "")).await.unwrap();
    // WHY rowid: a table without a primary key is read in the order of its rowid, as the grid shows it
    assert_eq!(
        notes,
        "SELECT *\nFROM \"main\".\"notes\"\nORDER BY \"rowid\" ASC\nLIMIT 100;"
    );
}

#[tokio::test]
async fn the_list_of_a_foreign_key_finds_a_part_of_a_key_or_a_name() {
    let driver = shop().await;
    let columns = vec!["id".to_string(), "name".to_string()];
    let names = |page: &TablePage| -> Vec<String> {
        page.rows
            .iter()
            .map(|row| match &row[1] {
                CellValue::Text(name) => name.clone(),
                other => format!("{other:?}"),
            })
            .collect()
    };
    let mut search = request("customers", "");
    search.skip_count = true;
    search.limit = 2;
    // A quote and a wildcard of LIKE are letters of the text; the case is not counted (ASCII in SQLite)
    for (text, expected) in [
        ("IT'", vec!["it's"]),
        ("%", vec![]),
        ("_", vec![]),
        ("3", vec!["it's"]),
    ] {
        search.filter = driver.search_filter(&columns, text).unwrap();
        let page = driver.table_page(&search).await.unwrap();
        assert_eq!(names(&page), expected, "{text}: {}", search.filter);
    }
    // No text: every row; skip_count: the total is the rows read (no COUNT)
    search.filter = driver.search_filter(&columns, "  ").unwrap();
    assert_eq!(search.filter, "");
    let page = driver.table_page(&search).await.unwrap();
    assert_eq!((page.rows.len(), page.total), (2, 2));
}

#[tokio::test]
async fn a_file_is_opened_only_when_it_is_a_database() {
    let missing = new_file();
    let opened = connect(
        &settings_of(&missing),
        &Secrets::default(),
        &SshTrust::default(),
    )
    .await;
    assert!(opened.err().unwrap().starts_with("There is no file "));
    assert!(!missing.exists(), "a missing file is never made");
    std::fs::write(&missing, "name,city\n").unwrap();
    let opened = connect(
        &settings_of(&missing),
        &Secrets::default(),
        &SshTrust::default(),
    )
    .await;
    assert!(opened.err().unwrap().contains("not a database"));
    let made = create_sqlite_file(&missing.to_string_lossy());
    assert!(made.unwrap_err().starts_with("There is a file "));
    let new = new_file();
    create_sqlite_file(&new.to_string_lossy()).unwrap();
    assert!(std::fs::read(&new)
        .unwrap()
        .starts_with(b"SQLite format 3\0"));
    let driver = open(&new).await;
    assert!(driver.server_version().starts_with("3."));
    let tree = driver.children(&[]).await.unwrap();
    assert_eq!(tree.len(), 1);
    assert_eq!(tree[0].name, "main");
    assert!(driver
        .children(&["main".to_string()])
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn the_tree_lists_the_tables_and_the_views() {
    let driver = shop().await;
    let tables = driver.children(&["main".to_string()]).await.unwrap();
    let names: Vec<(&str, &str)> = tables
        .iter()
        .map(|node| (node.name.as_str(), node.kind.as_str()))
        .collect();
    assert_eq!(
        names,
        vec![
            ("big_orders", "view"),
            ("customers", "table"),
            ("loose", "table"),
            ("notes", "table"),
            ("odd", "table"),
            ("orders", "table"),
        ]
    );
    let columns = driver.database_columns("main").await.unwrap();
    assert!(columns.iter().any(|column| column.table == "orders"
        && column.name == "total"
        && column.type_name == "NUMERIC"));
}

#[tokio::test]
async fn the_names_the_editor_offers_run_as_they_are_offered() {
    let driver = shop().await;
    let words = "order group key index select table from where default primary check references values left natural \
        current_date current_timestamp case when not null and or in like glob between exists limit offset join on using \
        union all distinct as by desc asc end begin row rows first last filter window over materialized returning \
        nothing generated always rowid oid abort action if set to is isnull notnull collate cast raise";
    let words: Vec<String> = words.split_whitespace().map(str::to_string).collect();
    let quote = |name: &str| format!("\"{}\"", name.replace('"', "\"\""));
    offered::check(&*driver, "main", quote, &words).await;
}

#[tokio::test]
async fn a_value_reaches_the_page_as_sqlite_keeps_it() {
    let driver = shop().await;
    let page = driver.table_page(&request("customers", "")).await.unwrap();
    assert_eq!(page.total, 3);
    assert_eq!(page.info.key, vec!["id"]);
    assert!(page.info.can_edit);
    let kinds: Vec<&str> = page
        .info
        .columns
        .iter()
        .map(|column| column.kind.as_str())
        .collect();
    assert_eq!(
        kinds,
        vec!["number", "text", "text", "number", "binary", "date", "text"]
    );
    assert!(
        page.info.columns[0].is_auto,
        "an INTEGER PRIMARY KEY is the rowid"
    );
    assert_eq!(page.info.columns[6].default_value.as_deref(), Some("İzmir"));
    let first = &page.rows[0];
    assert_eq!(first[0], text("1"));
    assert_eq!(first[3], text("0.1"));
    assert_eq!(
        first[4],
        CellValue::Binary {
            binary: 4,
            hex: "89504E47".to_string()
        }
    );
    assert_eq!(page.rows[1][3], text("3.0"));
    assert_eq!(page.rows[2][3], text("1e20"));
    assert_eq!(page.rows[2][2], CellValue::Null);
    let found = rows(driver.as_ref(), "customers", "name = 'it''s' -- the third").await;
    assert_eq!(found.len(), 1);
    let mut descending = request("customers", "");
    descending.order_by = "score".to_string();
    descending.descending = true;
    let page = driver.table_page(&descending).await.unwrap();
    assert_eq!(page.rows[0][1], text("it's"));
}

#[tokio::test]
async fn the_condition_of_the_rows_runs_no_second_statement() {
    let driver = shop().await;
    for filter in ["1 = 1; DROP TABLE notes", "1 = 1 # ; DROP TABLE notes"] {
        assert!(
            driver
                .table_page(&request("customers", filter))
                .await
                .is_err(),
            "{filter}"
        );
    }
    assert_eq!(rows(driver.as_ref(), "notes", "").await.len(), 2);
}

#[tokio::test]
async fn a_page_turn_counts_the_rows_only_when_they_changed() {
    let driver = shop().await;
    let turn = |known: u64, offset: u64, limit: u64| PageRequest {
        offset,
        limit,
        known_total: Some(known),
        ..request("notes", "")
    };
    // notes has 2 rows. A full page inside the known count: it is not counted again (7 is kept, wrong as it is)
    let full = driver.table_page(&turn(7, 0, 1)).await.unwrap();
    assert_eq!(full.total, 7);
    // a page with fewer rows than the count says: another session deleted some, they are counted
    let fewer = driver.table_page(&turn(7, 0, 100)).await.unwrap();
    assert_eq!(fewer.total, 2);
    let last = driver.table_page(&turn(2, 1, 100)).await.unwrap();
    assert_eq!((last.total, last.rows.len()), (2, 1));
}

#[tokio::test]
async fn filter_by_a_value_adds_it_to_the_condition() {
    let driver = shop().await;
    let made = driver
        .run_query("", "INSERT INTO notes VALUES (NULL), ('it''s')", false)
        .await
        .unwrap();
    assert_eq!(made.error, None);
    let null = driver
        .value_filter("", "body", "TEXT", &CellValue::Null)
        .unwrap();
    assert_eq!(null, "\"body\" IS NULL");
    assert_eq!(rows(driver.as_ref(), "notes", &null).await.len(), 1);
    let quoted = driver
        .value_filter("rowid > 1", "body", "TEXT", &text("it's"))
        .unwrap();
    assert_eq!(quoted, "rowid > 1 AND \"body\" = 'it''s'");
    assert_eq!(
        rows(driver.as_ref(), "notes", &quoted).await,
        vec![vec![text("4"), text("it's")]]
    );
    // a comment at the end of the condition (the field is one line) would swallow the value: it goes
    let after_comment = driver
        .value_filter("rowid > 1 -- the later ones", "body", "TEXT", &text("it's"))
        .unwrap();
    assert_eq!(after_comment, "rowid > 1 AND \"body\" = 'it''s'");
    assert_eq!(
        rows(driver.as_ref(), "notes", &after_comment).await.len(),
        1
    );
    // the same value again adds nothing; a condition with an OR keeps its parentheses
    let again = driver
        .value_filter(&quoted, "body", "TEXT", &text("it's"))
        .unwrap();
    assert_eq!(again, quoted);
    let after_or = driver
        .value_filter("rowid = 3 OR rowid = 4", "body", "TEXT", &text("it's"))
        .unwrap();
    assert_eq!(after_or, "(rowid = 3 OR rowid = 4) AND \"body\" = 'it''s'");
    assert_eq!(rows(driver.as_ref(), "notes", &after_or).await.len(), 1);
}

#[tokio::test]
async fn a_table_without_a_primary_key_is_edited_by_its_rowid() {
    let driver = shop().await;
    let page = driver.table_page(&request("notes", "")).await.unwrap();
    assert_eq!(page.info.key, vec!["rowid"]);
    assert_eq!(page.info.columns[0].name, "rowid");
    assert_eq!(page.info.columns[0].type_name, "rowid");
    assert!(page.info.can_edit);
    assert_eq!(page.rows[1], vec![text("2"), text("second")]);
    let written = driver
        .save_changes(
            "main",
            "notes",
            &change(
                &["2"],
                vec![edit("body", Some("2nd"))],
                vec![edit("body", Some("second"))],
            ),
        )
        .await;
    assert_eq!(written, Ok(1));
    let deleted = TableEdits {
        deletes: vec![vec![Some("1".to_string())]],
        inserts: vec![vec![edit("body", Some("third"))], vec![]],
        ..TableEdits::default()
    };
    assert_eq!(driver.save_changes("main", "notes", &deleted).await, Ok(3));
    let left: Vec<CellValue> = rows(driver.as_ref(), "notes", "")
        .await
        .into_iter()
        .map(|row| row[1].clone())
        .collect();
    assert_eq!(left, vec![text("2nd"), text("third"), CellValue::Null]);
    let odd = driver.table_info("main", "odd").await.unwrap();
    assert_eq!(
        odd.key,
        vec!["_rowid_"],
        "a column named rowid: the next name of the rowid"
    );
}

#[tokio::test]
async fn a_rowid_that_vacuum_gave_to_another_row_is_not_written() {
    let driver = shop().await;
    let made = driver
        .run_query(
            "",
            "CREATE TABLE tasks (name TEXT, done INTEGER); \
             INSERT INTO tasks VALUES ('a', 0), ('b', 0)",
            false,
        )
        .await
        .unwrap();
    assert_eq!(made.error, None);
    let read = |name: &str| {
        vec![
            edit("rowid", Some("1")),
            edit("name", Some(name)),
            edit("done", Some("0")),
        ]
    };
    // Another session deletes the first rows; VACUUM gives the rows left the numbers 1, 2...
    let vacuum = driver
        .run_query(
            "",
            "DELETE FROM tasks WHERE name = 'a'; DELETE FROM notes WHERE rowid = 1; VACUUM",
            true,
        )
        .await
        .unwrap();
    assert_eq!(vacuum.error, None);
    let moved = "The row rowid = 1 is not the row that was read";
    let update = TableEdits {
        updates: vec![RowChange {
            key: vec![Some("1".to_string())],
            values: vec![edit("done", Some("1"))],
            old: read("a"),
        }],
        ..TableEdits::default()
    };
    let error = driver
        .save_changes("main", "tasks", &update)
        .await
        .unwrap_err();
    assert!(error.starts_with(moved), "{error}");
    let delete = TableEdits {
        deletes: vec![vec![Some("1".to_string())]],
        deleted_old: vec![vec![edit("rowid", Some("1")), edit("body", Some("first"))]],
        ..TableEdits::default()
    };
    let error = driver
        .save_changes("main", "notes", &delete)
        .await
        .unwrap_err();
    assert!(error.starts_with(moved), "{error}");
    assert_eq!(
        rows(driver.as_ref(), "tasks", "").await,
        vec![vec![text("1"), text("b"), text("0")]],
        "the row b is not changed"
    );
    assert_eq!(
        rows(driver.as_ref(), "notes", "").await,
        vec![vec![text("1"), text("second")]],
        "the row second is not deleted"
    );
    // The values read again: the same Save is written
    let update = TableEdits {
        updates: vec![RowChange {
            key: vec![Some("1".to_string())],
            values: vec![edit("done", Some("1"))],
            old: read("b"),
        }],
        ..TableEdits::default()
    };
    assert_eq!(driver.save_changes("main", "tasks", &update).await, Ok(1));
    let delete = TableEdits {
        deletes: vec![vec![Some("1".to_string())]],
        deleted_old: vec![vec![edit("body", Some("second"))]],
        ..TableEdits::default()
    };
    assert_eq!(driver.save_changes("main", "notes", &delete).await, Ok(1));
}

#[tokio::test]
async fn a_save_finds_a_change_of_another_connection() {
    let driver = shop().await;
    let updated = driver
        .run_query(
            "",
            "UPDATE customers SET name = 'Ayşe K.', code = 'A' WHERE id = 1",
            false,
        )
        .await
        .unwrap();
    assert_eq!(updated.error, None);
    assert_eq!(updated.results[0].affected_rows, 1);
    let edits = change(
        &["1"],
        vec![edit("name", Some("Ayşe B."))],
        vec![edit("name", Some("Ayşe"))],
    );
    let error = driver
        .save_changes("main", "customers", &edits)
        .await
        .unwrap_err();
    assert!(
        error.starts_with("Another session changed name of the row id = 1"),
        "{error}"
    );
    // WHY "A" for "a": the column is COLLATE NOCASE, and the change is still found
    let edits = change(
        &["1"],
        vec![edit("code", Some("c"))],
        vec![edit("code", Some("a"))],
    );
    assert!(driver
        .save_changes("main", "customers", &edits)
        .await
        .is_err());
    // a REAL read as "0.1" is the same number
    let edits = change(
        &["1"],
        vec![edit("score", Some("0.5"))],
        vec![edit("score", Some("0.1"))],
    );
    assert_eq!(
        driver.save_changes("main", "customers", &edits).await,
        Ok(1)
    );
    let gone = change(&["99"], vec![edit("name", Some("x"))], vec![]);
    let error = driver
        .save_changes("main", "customers", &gone)
        .await
        .unwrap_err();
    assert!(
        error.starts_with("The row id = 99 is not in the table any more"),
        "{error}"
    );
    let not_null = change(&["2"], vec![edit("name", None)], vec![]);
    assert_eq!(
        driver.save_changes("main", "customers", &not_null).await,
        Err("\"name\" can not be NULL.".to_string())
    );
    let bytes = change(&["2"], vec![edit("photo", Some("x"))], vec![]);
    assert!(driver
        .save_changes("main", "customers", &bytes)
        .await
        .is_err());
}

#[tokio::test]
async fn a_file_is_written_into_a_cell_of_bytes_and_read_back_whole() {
    let driver = shop().await;
    let file: Vec<u8> = (0..=255u8).cycle().take(600).collect();
    let written = change(
        &["2"],
        vec![file_edit("photo", &file)],
        vec![read_bytes("photo", None)],
    );
    assert_eq!(
        driver.save_changes("main", "customers", &written).await,
        Ok(1)
    );
    assert_eq!(
        driver
            .cell_bytes("main", "customers", &cell_of("2", "photo", &file))
            .await,
        Ok(file.clone())
    );
    // a value read before: another size, or the same size with other first bytes, is not written over
    let mut same_size = file.clone();
    same_size[3] = 200;
    for stale in [vec![0x89, 0x50, 0x4E, 0x47], same_size] {
        let edits = change(
            &["2"],
            vec![file_edit("photo", &[9])],
            vec![read_bytes("photo", Some(&stale))],
        );
        let error = driver
            .save_changes("main", "customers", &edits)
            .await
            .unwrap_err();
        assert!(
            error.starts_with("Another session changed photo of the row id = 2"),
            "{error}"
        );
        let error = driver
            .cell_bytes("main", "customers", &cell_of("2", "photo", &stale))
            .await
            .unwrap_err();
        assert!(
            error.starts_with("Another session changed photo"),
            "{error}"
        );
    }
    let again = change(
        &["2"],
        vec![file_edit("photo", &file)],
        vec![read_bytes("photo", Some(&file))],
    );
    let sql = driver.save_sql("main", "customers", &again).await.unwrap();
    assert!(
        sql.contains(&format!("\"photo\" = X'{}", shown_start(&file))),
        "{sql}"
    );
    // a table found by its rowid compares its cells of bytes too: a row whose BLOB is another is not deleted
    let run = driver
        .run_query(
            "",
            "CREATE TABLE blobs (b BLOB); INSERT INTO blobs VALUES (X'0102'), (X'0304');",
            false,
        )
        .await
        .unwrap();
    assert_eq!(run.error, None);
    let deleted = |bytes: &[u8]| TableEdits {
        deletes: vec![vec![Some("1".to_string())]],
        deleted_old: vec![vec![edit("rowid", Some("1")), read_bytes("b", Some(bytes))]],
        ..TableEdits::default()
    };
    assert!(driver
        .save_changes("main", "blobs", &deleted(&[3, 4]))
        .await
        .is_err());
    assert_eq!(
        driver
            .save_changes("main", "blobs", &deleted(&[1, 2]))
            .await,
        Ok(1)
    );
    // a new row takes a file; a text is not written into bytes, nor bytes into a text
    let added = TableEdits {
        inserts: vec![vec![
            edit("name", Some("Deniz")),
            file_edit("photo", &[0, 255]),
        ]],
        ..TableEdits::default()
    };
    assert_eq!(
        driver.save_changes("main", "customers", &added).await,
        Ok(1)
    );
    assert_eq!(
        first_value(
            driver.as_ref(),
            "SELECT hex(photo) FROM customers WHERE name = 'Deniz'"
        )
        .await,
        text("00FF")
    );
    let bytes_into_text = change(&["1"], vec![file_edit("name", &file)], vec![]);
    let error = driver
        .save_changes("main", "customers", &bytes_into_text)
        .await
        .unwrap_err();
    assert!(error.contains("does not hold bytes"), "{error}");
    let mut gone = file_edit("photo", &file);
    gone.bytes = None;
    let error = driver
        .save_changes("main", "customers", &change(&["1"], vec![gone], vec![]))
        .await
        .unwrap_err();
    assert!(
        error.starts_with("A file chosen for a cell is no longer kept"),
        "{error}"
    );
}

/// The sample database of the app (Try a sample): the whole shop, its links whole, no test table, never written over a
/// file that is there, and no part file left
#[test]
fn the_sample_database_is_made_whole_and_never_over_a_file() {
    let file = new_file();
    ozden_db_core::create_sample_sqlite_file(&file).unwrap();
    let db = rusqlite::Connection::open(&file).unwrap();
    let count = |sql: &str| -> i64 { db.query_row(sql, [], |row| row.get(0)).unwrap() };
    let rows = (
        count("SELECT count(*) FROM customers"),
        count("SELECT count(*) FROM products"),
        count("SELECT count(*) FROM orders"),
    );
    assert_eq!(rows, (600, 40, 1200));
    assert_eq!(count("SELECT count(*) FROM pragma_foreign_key_check"), 0);
    let tables = count("SELECT count(*) FROM sqlite_master WHERE type IN ('table', 'view')");
    assert_eq!(
        tables, 5,
        "customers, products, orders, order_items, order_totals"
    );
    drop(db);
    let mut part = file.as_os_str().to_owned();
    part.push(".part");
    assert!(!PathBuf::from(part).exists(), "a part file is left");
    let again = ozden_db_core::create_sample_sqlite_file(&file).unwrap_err();
    assert!(again.contains("already"), "{again}");
}

// WHY: a file may come from anybody (a double-click on a file from a mail)
#[tokio::test]
async fn a_file_from_anybody_can_not_break_itself_or_run_unsafe_functions() {
    let driver = shop().await;
    assert_eq!(
        first_value(driver.as_ref(), "PRAGMA trusted_schema").await,
        text("0")
    );
    let run = driver
        .run_query(
            "",
            "PRAGMA writable_schema = ON; UPDATE sqlite_master SET sql = 'x' WHERE name = 'notes'",
            true,
        )
        .await
        .unwrap();
    let error = run.error.unwrap_or_default();
    assert!(error.contains("may not be modified"), "{error}");
    // the trigger and the view of the file still work
    let added = TableEdits {
        inserts: vec![vec![
            edit("customer_id", Some("2")),
            edit("total", Some("7")),
        ]],
        ..TableEdits::default()
    };
    assert_eq!(driver.save_changes("main", "orders", &added).await, Ok(1));
    assert_eq!(
        first_value(
            driver.as_ref(),
            "SELECT score = 4 FROM customers WHERE id = 2"
        )
        .await,
        text("1")
    );
    assert_eq!(rows(driver.as_ref(), "big_orders", "").await.len(), 1);
}

#[tokio::test]
async fn a_save_is_all_or_nothing() {
    let driver = shop().await;
    let edits = TableEdits {
        updates: vec![RowChange {
            key: vec![Some("2".to_string())],
            values: vec![edit("name", Some("Can K."))],
            old: vec![],
        }],
        inserts: vec![vec![edit("id", Some("1")), edit("name", Some("again"))]],
        deletes: vec![],
        ..TableEdits::default()
    };
    let error = driver
        .save_changes("main", "customers", &edits)
        .await
        .unwrap_err();
    assert!(error.contains("UNIQUE"), "{error}");
    assert_eq!(
        rows(driver.as_ref(), "customers", "id = 2").await[0][1],
        text("Can")
    );
}

#[tokio::test]
async fn a_key_without_a_type_finds_a_text_and_a_number() {
    // WHY WITHOUT ROWID: a table with a rowid is changed by it when its key has no type
    let driver = file_of(
        "CREATE TABLE loose (k PRIMARY KEY, v TEXT) WITHOUT ROWID;
         INSERT INTO loose VALUES ('5', 'a text'), (6, 'a number');",
    )
    .await;
    let page = driver.table_page(&request("loose", "")).await.unwrap();
    // WHY 6 first: SQLite puts the numbers before the texts
    assert_eq!(page.rows[0][0], text("6"));
    assert_eq!(page.rows[1][0], text("5"));
    for key in ["5", "6"] {
        let edits = change(&[key], vec![edit("v", Some("changed"))], vec![]);
        assert_eq!(
            driver.save_changes("main", "loose", &edits).await,
            Ok(1),
            "{key}"
        );
    }
    assert_eq!(
        first_value(
            driver.as_ref(),
            "SELECT group_concat(typeof(k), ' ') FROM loose WHERE v = 'changed'"
        )
        .await,
        text("integer text")
    );
}

/// The page has only "5" for a key 5 and for a key '5': the row of one is never taken for the row of the other
#[tokio::test]
async fn a_key_without_a_type_is_never_another_row() {
    let driver = file_of(
        "CREATE TABLE loose (k PRIMARY KEY, note TEXT);
         INSERT INTO loose VALUES (5, 'same'), ('5', 'same'), (x'35', 'bytes');",
    )
    .await;
    let page = driver.table_page(&request("loose", "")).await.unwrap();
    let key_place = page
        .info
        .columns
        .iter()
        .position(|column| column.name == page.info.key[0])
        .unwrap();
    let key_of = |row: usize| match &page.rows[row][key_place] {
        CellValue::Text(key) => key.clone(),
        other => panic!("the key of the row {row} is {other:?}"),
    };
    // another connection deletes the row of '5'
    let gone = driver
        .run_query("", "DELETE FROM loose WHERE k = '5'", true)
        .await
        .unwrap();
    assert_eq!(gone.error, None);
    let edits = change(
        &[&key_of(1)],
        vec![edit("note", Some("changed"))],
        vec![edit("k", Some("5")), edit("note", Some("same"))],
    );
    let saved = driver.save_changes("main", "loose", &edits).await;
    assert!(saved.is_err(), "the row of 5 was changed: {saved:?}");
    let left = "SELECT note FROM loose WHERE typeof(k) = 'integer'";
    assert_eq!(first_value(driver.as_ref(), left).await, text("same"));
    // a row whose key is bytes can be changed too
    let edits = change(
        &[&key_of(2)],
        vec![edit("note", Some("changed"))],
        vec![edit("note", Some("bytes"))],
    );
    assert_eq!(driver.save_changes("main", "loose", &edits).await, Ok(1));
}

/// A shop of codes whose texts read as one number: '1e20' and '1.0e+20' (how SQLite writes 1e20 as a text)
const CODES: &str = "
    CREATE TABLE codes (id TEXT PRIMARY KEY, note TEXT);
    INSERT INTO codes VALUES ('1e20', 'same'), ('1.0e+20', 'same');
";

async fn file_of(sql: &str) -> Box<dyn Driver> {
    let file = new_file();
    create_sqlite_file(&file.to_string_lossy()).unwrap();
    let driver = open(&file).await;
    assert_eq!(driver.run_query("", sql, true).await.unwrap().error, None);
    driver
}

#[tokio::test]
async fn a_key_of_text_finds_only_its_own_row() {
    let driver = file_of(CODES).await;
    let note_of = |id: &'static str| {
        let driver = &driver;
        async move {
            let sql = format!("SELECT group_concat(note) FROM codes WHERE id = '{id}'");
            first_value(driver.as_ref(), &sql).await
        }
    };
    let edits = change(
        &["1e20"],
        vec![edit("note", Some("changed"))],
        vec![edit("note", Some("same"))],
    );
    let shown = driver.save_sql("main", "codes", &edits).await.unwrap();
    assert!(shown.contains("\"id\" = '1e20'"), "{shown}");
    assert_eq!(driver.save_changes("main", "codes", &edits).await, Ok(1));
    assert_eq!(note_of("1e20").await, text("changed"));
    assert_eq!(note_of("1.0e+20").await, text("same"), "the other row");
    let edits = TableEdits {
        deletes: vec![vec![Some("1e20".to_string())]],
        ..TableEdits::default()
    };
    assert_eq!(driver.save_changes("main", "codes", &edits).await, Ok(1));
    assert_eq!(note_of("1e20").await, CellValue::Null);
    assert_eq!(note_of("1.0e+20").await, text("same"), "the other row");
    // the row is gone: the other one is not taken for it
    let error = driver
        .save_changes("main", "codes", &edits)
        .await
        .unwrap_err();
    assert!(error.contains("not in the table any more"), "{error}");
}

#[tokio::test]
async fn a_text_that_reads_as_a_number_is_written_letter_by_letter() {
    let driver = file_of(
        "CREATE TABLE codes (id INTEGER PRIMARY KEY, code TEXT, size VARCHAR(40));
         INSERT INTO codes VALUES (1, 'a', 'b'), (2, '1.0e+20', NULL);",
    )
    .await;
    // WHY these: SQLite writes the numbers of them as other texts (1.0e+20, 1.5e-07, 15 or 17 digits)
    let texts = [
        "1e20",
        "1.5e-7",
        "0.12345678901234567",
        "41.012345678901236",
    ];
    for written in texts {
        let edits = change(
            &["1"],
            vec![edit("code", Some(written)), edit("size", Some(written))],
            vec![],
        );
        assert_eq!(driver.save_changes("main", "codes", &edits).await, Ok(1));
        let found = rows(driver.as_ref(), "codes", "id = 1").await;
        assert_eq!(found[0][1..], [text(written), text(written)], "a Save");
    }
    let mut file = String::from("code,size\n");
    for written in texts {
        file.push_str(&format!("{written},{written}\n"));
    }
    let import = import_of("codes", &["code", "size"]);
    let imported = driver.import_csv(&import, &mut file.as_bytes()).await;
    assert_eq!(imported, Ok(texts.len() as u64));
    for (row, written) in rows(driver.as_ref(), "codes", "id > 2")
        .await
        .iter()
        .zip(texts)
    {
        assert_eq!(row[1..], [text(written), text(written)], "an import");
    }
    // another connection wrote the same number as another text: that is a change
    let edits = change(
        &["2"],
        vec![edit("code", Some("mine"))],
        vec![edit("code", Some("1e20"))],
    );
    let error = driver
        .save_changes("main", "codes", &edits)
        .await
        .unwrap_err();
    assert!(error.contains("Another session changed code"), "{error}");
    let filter = driver
        .value_filter("", "code", "", &text("1e20"))
        .expect("a condition");
    let found = rows(driver.as_ref(), "codes", &filter).await;
    let codes: Vec<&CellValue> = found.iter().map(|row| &row[1]).collect();
    assert_eq!(codes, vec![&text("1e20")], "{filter}");
}

#[tokio::test]
async fn a_change_of_every_row_is_asked_first() {
    let driver = shop().await;
    for sql in [
        "DELETE FROM orders",
        "UPDATE orders SET total = 0 WHERE total > 1",
        "DELETE FROM orders WHERE 1",
        "--all of them\nDELETE FROM orders",
        ";DELETE FROM orders",
        "; /* none */ ;\n-- all ;\n UPDATE orders SET total = 0;;",
        "WITH limit_of AS (SELECT 100 AS total) DELETE FROM orders WHERE total > (SELECT total FROM limit_of)",
    ] {
        let run = driver.run_query("", sql, false).await.unwrap();
        assert!(run.every_row, "{sql}: {:?}", run.error);
        assert!(run.error.unwrap().contains("may change every row"), "{sql}");
    }
    assert_eq!(rows(driver.as_ref(), "orders", "").await.len(), 3);
    let by_key = driver
        .run_query("", "UPDATE orders SET total = 1 WHERE id = 10", false)
        .await
        .unwrap();
    assert_eq!(by_key.error, None);
    let by_index = driver
        .run_query("", "DELETE FROM orders WHERE customer_id = 2", false)
        .await
        .unwrap();
    assert_eq!(by_index.error, None);
    assert_eq!(by_index.results[0].affected_rows, 1);
    for sql in [
        "SELECT 1; DELETE FROM orders",
        "SELECT 1;;DELETE FROM orders",
    ] {
        let two = driver.run_query("", sql, false).await.unwrap();
        assert!(!two.every_row, "{sql}");
        assert!(two.error.unwrap().contains("run it alone"), "{sql}");
        assert_eq!(two.results.len(), 1, "{sql}");
    }
    let allowed = driver
        .run_query("", "DELETE FROM orders", true)
        .await
        .unwrap();
    assert_eq!(allowed.error, None);
    assert_eq!(rows(driver.as_ref(), "orders", "").await.len(), 0);
}

#[tokio::test]
async fn an_update_from_is_asked_when_its_own_table_is_read_whole() {
    let file = new_file();
    create_sqlite_file(&file.to_string_lossy()).unwrap();
    let driver = open(&file).await;
    let made = driver
        .run_query(
            "",
            "CREATE TABLE products (id INTEGER PRIMARY KEY, rate_id INTEGER, price REAL); \
             CREATE TABLE \"the rates\" (id INTEGER PRIMARY KEY, factor REAL); \
             CREATE VIEW priced AS SELECT * FROM products; \
             CREATE TRIGGER priced_changes INSTEAD OF UPDATE ON priced BEGIN \
                 UPDATE products SET price = new.price WHERE id = old.id; END; \
             INSERT INTO products VALUES (1, 1, 10), (2, 2, 20); \
             INSERT INTO \"the rates\" VALUES (1, 2), (2, 3)",
            false,
        )
        .await
        .unwrap();
    assert_eq!(made.error, None);
    // the key finds a row of the other table: every row of products is changed
    for sql in [
        "UPDATE products SET price = price * factor FROM \"the rates\" WHERE \"the rates\".id = 1",
        "UPDATE products SET price = price * factor FROM \"the rates\" AS r WHERE r.id = products.rate_id AND r.id = +1",
        "UPDATE main.products AS p SET price = price * factor FROM \"the rates\" AS r WHERE r.id = 1",
        "UPDATE OR IGNORE products SET price = 0 FROM products AS other WHERE other.id = 1",
        "UPDATE priced SET price = 0 WHERE price > 1",
        "WITH one AS (SELECT 1 AS id) UPDATE products SET price = 0 FROM \"the rates\" AS r WHERE r.id = 1",
    ] {
        let run = driver.run_query("", sql, false).await.unwrap();
        assert!(run.every_row, "{sql}: {:?}", run.error);
    }
    assert_eq!(
        first_value(driver.as_ref(), "SELECT group_concat(price) FROM products").await,
        text("10.0,20.0")
    );
    // the key finds the row of products
    for sql in [
        "UPDATE products SET price = price * factor FROM \"the rates\" AS r WHERE products.id = 1 AND r.id = 1",
        "UPDATE main.products SET price = price + 1 WHERE id = 1",
        "UPDATE priced SET price = price + 1 WHERE id = 1",
        "UPDATE \"products\" AS \"the p\" SET price = price + 1 WHERE \"the p\".id = 1",
        "WITH one(n) AS (SELECT 1) UPDATE products SET price = price + n FROM one WHERE products.id = n",
        "/* one */ DELETE FROM main.[products] AS p WHERE p.id = 2",
        "WITH more AS (SELECT * FROM products) INSERT INTO products SELECT id + 10, rate_id, price FROM more",
    ] {
        let run = driver.run_query("", sql, false).await.unwrap();
        assert_eq!(run.error, None, "{sql}");
    }
    assert_eq!(
        first_value(driver.as_ref(), "SELECT group_concat(price) FROM products").await,
        text("24.0,24.0")
    );
}

#[tokio::test]
async fn a_run_reads_each_statement_and_takes_back_an_open_transaction() {
    let driver = shop().await;
    let run = driver
        .run_query(
            "",
            "CREATE TABLE t (a); CREATE TRIGGER t_twice AFTER INSERT ON t BEGIN SELECT 1; SELECT 2; END; \
             INSERT INTO t VALUES (1), (2); SELECT a, a * 1.5 AS half, count(*) OVER () AS n FROM t",
            false,
        )
        .await
        .unwrap();
    assert_eq!(run.error, None);
    assert_eq!(run.results.len(), 4);
    assert_eq!(
        run.results[0].affected_rows, 0,
        "a CREATE TABLE changes no row"
    );
    assert_eq!(run.results[2].affected_rows, 2);
    assert_eq!(run.results[2].last_insert_id, Some(2));
    let result = &run.results[3];
    assert_eq!(result.row_count, 2);
    let kinds: Vec<&str> = result
        .columns
        .iter()
        .map(|column| column.kind.as_str())
        .collect();
    assert_eq!(kinds, vec!["number", "number", "number"]);
    assert_eq!(result.rows[1], vec![text("2"), text("3.0"), text("2")]);
    let left_open = driver
        .run_query("", "BEGIN; INSERT INTO t VALUES (3)", false)
        .await
        .unwrap();
    assert!(left_open.notice.unwrap().contains("took it back"));
    assert_eq!(
        first_value(driver.as_ref(), "SELECT count(*) FROM t").await,
        text("2")
    );
    let failed = driver
        .run_query("", "INSERT INTO t VALUES (4); SELECT missing FROM t", false)
        .await
        .unwrap();
    assert_eq!(
        failed.results.len(),
        1,
        "the INSERT before the error was done"
    );
    let error = failed.error.unwrap();
    assert!(error.contains("no such column"), "{error}");
}

#[tokio::test]
async fn a_session_keeps_its_transaction_until_it_ends() {
    let driver = shop().await;
    let run = driver
        .run_in_session(
            "tab1",
            "main",
            "BEGIN; DELETE FROM notes WHERE rowid = 1",
            false,
        )
        .await
        .unwrap();
    assert_eq!(run.error, None);
    assert!(run.in_transaction);
    assert_eq!(
        rows(driver.as_ref(), "notes", "").await.len(),
        2,
        "the other connections do not see it yet"
    );
    let run = driver
        .run_in_session("tab1", "main", "SELECT count(*) FROM notes", false)
        .await
        .unwrap();
    assert_eq!(run.results[0].rows[0][0], text("1"));
    assert!(run.in_transaction);
    driver.close_session("tab1").await;
    assert_eq!(
        rows(driver.as_ref(), "notes", "").await.len(),
        2,
        "closed: taken back"
    );
    let run = driver
        .run_in_session(
            "tab2",
            "main",
            "BEGIN; DELETE FROM notes WHERE rowid = 1; COMMIT",
            false,
        )
        .await
        .unwrap();
    assert!(!run.in_transaction);
    assert_eq!(rows(driver.as_ref(), "notes", "").await.len(), 1);
}

#[tokio::test]
async fn stop_ends_a_long_query() {
    let driver: Arc<dyn Driver> = Arc::from(shop().await);
    assert_eq!(driver.cancel_query("tab").await, Ok(false));
    let running = driver.clone();
    let run = tokio::spawn(async move {
        running
            .run_in_session(
                "tab",
                "main",
                "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n) SELECT count(*) FROM n",
                false,
            )
            .await
    });
    let mut stopped = false;
    for _ in 0..50 {
        tokio::time::sleep(Duration::from_millis(20)).await;
        if driver.cancel_query("tab").await == Ok(true) {
            stopped = true;
            break;
        }
    }
    assert!(stopped);
    let run = run.await.unwrap().unwrap();
    assert_eq!(run.error.as_deref(), Some("The query was stopped."));
}

#[tokio::test]
async fn the_conditions_of_the_window_find_their_rows() {
    let driver = shop().await;
    let made = driver
        .run_query("", &conditions::make_sql("DATETIME"), false)
        .await
        .unwrap();
    assert_eq!(made.error, None);
    conditions::check(driver.as_ref(), "main").await;
}

/// The list of the values of a column over a table without end
#[tokio::test]
async fn stop_ends_a_long_list_of_values() {
    let driver: Arc<dyn Driver> = Arc::from(shop().await);
    let made = driver
        .run_query(
            "",
            "CREATE VIEW endless AS WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n) SELECT i FROM n",
            false,
        )
        .await
        .unwrap();
    assert_eq!(made.error, None);
    let reading = driver.clone();
    let values = tokio::spawn(async move {
        let request = ozden_db_core::ValuesRequest {
            database: "main".to_string(),
            table: "endless".to_string(),
            column: "i".to_string(),
            search: String::new(),
            limit: 200,
            cancel_key: "values-1".to_string(),
        };
        reading.column_values(&request).await
    });
    let mut stopped = false;
    for _ in 0..50 {
        tokio::time::sleep(Duration::from_millis(20)).await;
        if driver.cancel_query("values-1").await == Ok(true) {
            stopped = true;
            break;
        }
    }
    assert!(stopped);
    assert!(values.await.unwrap().is_err());
}

#[tokio::test]
async fn stop_ends_a_long_page() {
    let driver: Arc<dyn Driver> = Arc::from(shop().await);
    let made = driver
        .run_query(
            "",
            "CREATE VIEW endless AS WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n) SELECT i FROM n",
            false,
        )
        .await
        .unwrap();
    assert_eq!(made.error, None);
    // its first rows come at once, the count of its rows never ends
    let reading = driver.clone();
    let page = tokio::spawn(async move {
        let request = PageRequest {
            cancel_key: "page-1".to_string(),
            ..request("endless", "")
        };
        reading.table_page(&request).await
    });
    let mut stopped = false;
    for _ in 0..50 {
        tokio::time::sleep(Duration::from_millis(20)).await;
        if driver.cancel_query("page-1").await == Ok(true) {
            stopped = true;
            break;
        }
    }
    assert!(stopped);
    assert!(page.await.unwrap().is_err());
    assert_eq!(driver.cancel_query("page-1").await, Ok(false));
    assert_eq!(
        rows(driver.as_ref(), "notes", "").await.len(),
        2,
        "the next page is read"
    );
}

#[tokio::test]
async fn the_structure_shows_the_keys_the_indexes_and_the_links() {
    let driver = shop().await;
    let structure = driver.table_structure("main", "orders").await.unwrap();
    let indexes: Vec<(&str, Vec<String>)> = structure
        .indexes
        .iter()
        .map(|index| (index.name.as_str(), index.columns.clone()))
        .collect();
    assert_eq!(
        indexes,
        vec![
            ("PRIMARY", vec!["id".to_string()]),
            ("orders_by_customer", vec!["customer_id".to_string()])
        ]
    );
    assert_eq!(
        structure.columns[0].extra,
        "rowid: a new row gets the next number"
    );
    assert!(structure.create_sql.starts_with("CREATE TABLE orders"));
    assert!(structure
        .create_sql
        .contains("CREATE INDEX orders_by_customer"));
    let key = &structure.foreign_keys[0];
    assert_eq!(key.name, "orders_customer_id_fkey");
    assert_eq!(key.referenced_table, "customers");
    assert_eq!(
        key.referenced_columns,
        vec!["id"],
        "a key that names no column points at the primary key"
    );
    assert_eq!(key.on_delete, "CASCADE");
    let customers = driver.table_info("main", "customers").await.unwrap();
    assert_eq!(customers.referenced_by.len(), 1);
    let filter = driver.row_filter(&key.columns, &[text("1")]).unwrap();
    assert_eq!(filter, "\"customer_id\" = 1");
    assert_eq!(rows(driver.as_ref(), "orders", &filter).await.len(), 2);
    assert_eq!(
        driver
            .row_filter(&["name".to_string()], &[text("it's")])
            .unwrap(),
        "\"name\" = 'it''s'"
    );
    assert_eq!(
        driver
            .row_filter(&["name".to_string()], &[text("a\nb")])
            .unwrap(),
        "\"name\" = CAST(X'610A62' AS TEXT)"
    );
    // CASCADE does what it says: the foreign keys are on
    let deleted = TableEdits {
        deletes: vec![vec![Some("1".to_string())]],
        ..TableEdits::default()
    };
    assert_eq!(
        driver.save_changes("main", "customers", &deleted).await,
        Ok(1)
    );
    assert_eq!(rows(driver.as_ref(), "orders", "").await.len(), 1);
    let view = driver.table_info("main", "big_orders").await.unwrap();
    assert!(!view.can_edit);
}

#[tokio::test]
async fn the_structure_changes_as_sqlite_can() {
    let driver = shop().await;
    let structure = driver.table_structure("main", "customers").await.unwrap();
    let name = structure.columns[1].definition.clone().unwrap();
    let mut renamed = name.clone();
    renamed.name = "full_name".to_string();
    let rename = SchemaChange::ChangeColumn {
        name: "name".to_string(),
        column: renamed.clone(),
    };
    assert_eq!(
        driver
            .schema_sql("main", "customers", &rename)
            .await
            .unwrap(),
        "ALTER TABLE \"main\".\"customers\" RENAME COLUMN \"name\" TO \"full_name\""
    );
    driver
        .change_schema("main", "customers", &rename)
        .await
        .unwrap();
    let mut retyped = renamed.clone();
    retyped.type_name = "VARCHAR(80)".to_string();
    let retype = SchemaChange::ChangeColumn {
        name: "full_name".to_string(),
        column: retyped,
    };
    assert!(driver
        .change_schema("main", "customers", &retype)
        .await
        .unwrap_err()
        .starts_with("SQLite changes only the name"));
    let mut added = name.clone();
    added.name = "note".to_string();
    added.type_name = "TEXT".to_string();
    added.is_nullable = true;
    added.default = ozden_db_core::ColumnDefault::Text("none yet".to_string());
    let add = SchemaChange::AddColumn {
        column: added.clone(),
        after: None,
    };
    assert_eq!(
        driver.schema_sql("main", "customers", &add).await.unwrap(),
        "ALTER TABLE \"main\".\"customers\" ADD COLUMN \"note\" TEXT DEFAULT 'none yet'"
    );
    driver
        .change_schema("main", "customers", &add)
        .await
        .unwrap();
    let first = SchemaChange::AddColumn {
        column: added.clone(),
        after: Some(String::new()),
    };
    assert!(driver
        .schema_sql("main", "customers", &first)
        .await
        .is_err());
    let mut injected = added.clone();
    injected.type_name = "TEXT); DROP TABLE orders; --".to_string();
    let injected = SchemaChange::AddColumn {
        column: injected,
        after: None,
    };
    assert!(driver
        .change_schema("main", "customers", &injected)
        .await
        .is_err());
    let index = SchemaChange::AddIndex {
        name: String::new(),
        columns: vec!["note".to_string()],
        is_unique: false,
    };
    driver
        .change_schema("main", "customers", &index)
        .await
        .unwrap();
    let structure = driver.table_structure("main", "customers").await.unwrap();
    assert!(structure
        .indexes
        .iter()
        .any(|index| index.name == "customers_note_index"));
    let drop_index = SchemaChange::DropIndex {
        name: "customers_note_index".to_string(),
    };
    driver
        .change_schema("main", "customers", &drop_index)
        .await
        .unwrap();
    driver
        .change_schema(
            "main",
            "customers",
            &SchemaChange::DropColumn {
                name: "note".to_string(),
            },
        )
        .await
        .unwrap();
    let mut title = added.clone();
    title.name = "title".to_string();
    title.is_nullable = false;
    title.default = ozden_db_core::ColumnDefault::None;
    let create = SchemaChange::CreateTable {
        columns: vec![title, added.clone()],
    };
    assert_eq!(
        driver.schema_sql("main", "people", &create).await.unwrap(),
        "CREATE TABLE \"main\".\"people\" (\"id\" INTEGER PRIMARY KEY, \"title\" TEXT NOT NULL, \
         \"note\" TEXT DEFAULT 'none yet')"
    );
    let mut key_again = added.clone();
    key_again.name = "Id".to_string();
    let key_again = SchemaChange::CreateTable {
        columns: vec![key_again],
    };
    assert!(driver
        .schema_sql("main", "people", &key_again)
        .await
        .is_err());
    driver
        .change_schema("main", "people", &create)
        .await
        .unwrap();
    let rename = SchemaChange::RenameTable {
        new_name: "persons".to_string(),
    };
    driver
        .change_schema("main", "people", &rename)
        .await
        .unwrap();
    let persons = driver.table_info("main", "persons").await.unwrap();
    assert_eq!(persons.key, vec!["id"]);
    let names: Vec<&str> = persons.columns.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, vec!["id", "title", "note"]);
    assert!(persons.columns[0].is_auto);
    driver
        .change_schema("main", "persons", &SchemaChange::DropTable)
        .await
        .unwrap();
    driver
        .change_schema("main", "big_orders", &SchemaChange::DropTable)
        .await
        .unwrap();
    assert!(driver.table_info("main", "big_orders").await.is_err());
    assert_eq!(rows(driver.as_ref(), "orders", "").await.len(), 3);
}

#[tokio::test]
async fn an_export_writes_the_rows_as_sqlite_reads_them_back() {
    let driver = shop().await;
    let mut out: Vec<u8> = Vec::new();
    let count = driver
        .export_table(&request("customers", ""), ExportFormat::Sql, &mut out)
        .await
        .unwrap();
    assert_eq!(count.rows, 3);
    let sql = String::from_utf8(out).unwrap();
    assert!(sql.starts_with("-- Exported by Ozden DB from \"main\".\"customers\"\n"));
    assert!(!sql.contains("SET NAMES"));
    assert!(sql.contains("(3, 'it''s', NULL, 1e20, NULL,"), "{sql}");
    assert!(sql.contains("X'89504E47'"));
    let copy = new_file();
    create_sqlite_file(&copy.to_string_lossy()).unwrap();
    let other = open(&copy).await;
    let schema = driver
        .table_structure("main", "customers")
        .await
        .unwrap()
        .create_sql;
    let run = other
        .run_query("", &format!("{schema}\n{sql}"), false)
        .await
        .unwrap();
    assert_eq!(run.error, None);
    assert_eq!(
        rows(other.as_ref(), "customers", "").await,
        rows(driver.as_ref(), "customers", "").await
    );
    let mut out: Vec<u8> = Vec::new();
    let count = driver
        .export_query(
            "",
            "main",
            "SELECT name, total FROM customers JOIN orders ON customer_id = customers.id;",
            ExportFormat::Csv,
            &mut out,
        )
        .await
        .unwrap();
    assert_eq!(count.rows, 3);
    let mut out: Vec<u8> = Vec::new();
    assert!(driver
        .export_query("", "main", "DELETE FROM notes", ExportFormat::Csv, &mut out)
        .await
        .is_err());
}

#[tokio::test]
async fn an_export_has_the_rows_its_tab_shows() {
    let driver = shop().await;
    let made = driver
        .run_in_session(
            "tab-1",
            "main",
            "CREATE TEMP TABLE picked AS SELECT id FROM orders WHERE total > 90",
            false,
        )
        .await
        .unwrap();
    assert_eq!(made.error, None);
    let mut out: Vec<u8> = Vec::new();
    let count = driver
        .export_query(
            "tab-1",
            "main",
            "SELECT id FROM picked ORDER BY id",
            ExportFormat::Csv,
            &mut out,
        )
        .await;
    assert_eq!(count.map(|exported| exported.rows), Ok(2));
    assert_eq!(
        String::from_utf8(out).unwrap(),
        "\u{feff}id\r\n10\r\n12\r\n"
    );
}

#[tokio::test]
async fn an_export_with_its_structure_makes_the_table_in_a_new_file() {
    let driver = shop().await;
    let export = |table: &'static str| {
        let driver = &driver;
        async move {
            let mut out: Vec<u8> = Vec::new();
            driver
                .export_table(
                    &request(table, ""),
                    ExportFormat::SqlWithStructure,
                    &mut out,
                )
                .await
                .map(|_| String::from_utf8(out).unwrap())
        }
    };
    let customers = export("customers").await.unwrap();
    let orders = export("orders").await.unwrap();
    let create = orders
        .find("CREATE TABLE orders")
        .expect("the CREATE TABLE");
    assert!(create < orders.find("INSERT INTO").unwrap(), "{orders}");
    assert!(
        orders.contains("-- Its foreign keys point at customers: make those tables first."),
        "{orders}"
    );
    assert!(!orders.contains("DROP TABLE"));
    // its trigger after its rows: made first, it would add 1 to the score of a customer for each order read back in
    let trigger = orders
        .find("CREATE TRIGGER orders_count")
        .expect("the trigger");
    assert!(orders.rfind("INSERT INTO").unwrap() < trigger, "{orders}");
    assert!(orders.trim_end().ends_with("END;"), "{orders}");
    let copy = new_file();
    create_sqlite_file(&copy.to_string_lossy()).unwrap();
    let other = open(&copy).await;
    let run = other
        .run_query("", &format!("{customers}\n{orders}"), false)
        .await
        .unwrap();
    assert_eq!(run.error, None);
    for table in ["customers", "orders"] {
        assert_eq!(
            rows(other.as_ref(), table, "").await,
            rows(driver.as_ref(), table, "").await
        );
    }
    let error = export("big_orders").await.unwrap_err();
    assert!(
        error.starts_with("A view has no rows of its own"),
        "{error}"
    );
}

/// The SQL file of a table with its structure
async fn sql_file_of(driver: &dyn Driver, table: &str) -> String {
    let mut out: Vec<u8> = Vec::new();
    driver
        .export_table(
            &request(table, ""),
            ExportFormat::SqlWithStructure,
            &mut out,
        )
        .await
        .unwrap();
    String::from_utf8(out).unwrap()
}

#[tokio::test]
async fn an_sql_file_keeps_the_type_of_each_value() {
    let driver = file_of(
        "CREATE TABLE mixed (id INTEGER PRIMARY KEY, payload, raw BLOB, label TEXT);
         INSERT INTO mixed (id, payload, raw, label) VALUES
            (1, X'4142', X'4142', 'AB'), (2, 'AB', 'AB', X'4142'), (3, 42, 42, 42), (4, '42', '42', '42'),
            (5, 3.0, 3.0, 3.0), (6, 1e20, 1e20, '1e20'), (7, 9e999, -9e999, NULL), (8, NULL, NULL, 'it''s'),
            (9, CAST(X'FF41' AS TEXT), CAST(X'004100' AS TEXT), CAST(X'FF' AS TEXT)), (10, X'', '', ''),
            (11, -9223372036854775808, 9223372036854775807, 0.1);",
    )
    .await;
    let sql = sql_file_of(driver.as_ref(), "mixed").await;
    let other = file_of(&sql).await;
    let kept = "SELECT group_concat(id || ' ' || typeof(payload) || ' ' || typeof(raw) || ' ' \
                || quote(raw) || ' ' || typeof(label) || ' ' || hex(label) || ' ' || quote(CAST(payload AS BLOB)), \
                char(10)) FROM (SELECT * FROM mixed ORDER BY id)";
    assert_eq!(
        first_value(other.as_ref(), kept).await,
        first_value(driver.as_ref(), kept).await,
        "{sql}"
    );
}

#[tokio::test]
async fn a_csv_file_says_the_columns_whose_values_lose_their_type() {
    let columns = ["id", "payload", "raw", "label", "size", "note"];
    let driver = file_of(
        "CREATE TABLE mixed (id INTEGER PRIMARY KEY, payload, raw BLOB, label TEXT, size REAL, note TEXT);
         CREATE TABLE back (id INTEGER PRIMARY KEY, payload, raw BLOB, label TEXT, size REAL, note TEXT);
         INSERT INTO mixed VALUES (1, 5, X'414243', 'abc', 1.5, 'x'), (2, 'abc', X'00FF', X'4142', 2, NULL),
            (3, '5', 'text', '7', 3, '');",
    )
    .await;
    let mut file: Vec<u8> = Vec::new();
    let exported = driver
        .export_table(&request("mixed", ""), ExportFormat::Csv, &mut file)
        .await
        .unwrap();
    assert_eq!(exported.rows, 3);
    assert_eq!(exported.retyped, ["payload", "raw", "label"]);
    // an import of the file into a table of the same columns gives exactly these another type
    let imported = driver
        .import_csv(&import_of("back", &columns), &mut file.as_slice())
        .await;
    assert_eq!(imported, Ok(3));
    for column in columns {
        let sql = format!(
            "SELECT count(*) = 0 FROM mixed a JOIN back b ON a.id = b.id WHERE typeof(a.{column}) <> typeof(b.{column})"
        );
        let is_retyped = exported.retyped.iter().any(|name| name == column);
        let expected = if is_retyped { "0" } else { "1" };
        assert_eq!(
            first_value(driver.as_ref(), &sql).await,
            text(expected),
            "{column}"
        );
    }
    let mut sql: Vec<u8> = Vec::new();
    let as_sql = driver
        .export_table(&request("mixed", ""), ExportFormat::Sql, &mut sql)
        .await
        .unwrap();
    assert!(as_sql.retyped.is_empty(), "an SQL file keeps the types");
}

#[tokio::test]
async fn a_copied_text_that_reads_as_a_number_stays_a_text() {
    let driver = file_of(
        "CREATE TABLE codes (id INTEGER PRIMARY KEY, code, n INTEGER);
         INSERT INTO codes VALUES (1, '5', 1), (2, 5, 2), (3, 'a5', 3), (4, '1.50', 4), (5, '1.5', 5);",
    )
    .await;
    let page = driver.table_page(&request("codes", "")).await.unwrap();
    // WHY not '1.50': written back it stays a text ("1.50" is not how a REAL 1.5 is written)
    assert_eq!(page.number_texts, [(0, 1), (4, 1)]);
    let copied = |column: &str, value: &str| CellEdit {
        column: column.to_string(),
        value: Some(value.to_string()),
        is_text: true,
        ..Default::default()
    };
    let typed = change(
        &["1"],
        vec![edit("code", Some("5"))],
        vec![edit("code", Some("5"))],
    );
    let into_loose = change(
        &["2"],
        vec![copied("code", "5")],
        vec![edit("code", Some("5"))],
    );
    let into_number = change(&["3"], vec![copied("n", "7")], vec![edit("n", Some("3"))]);
    for edits in [typed, into_loose, into_number] {
        assert_eq!(driver.save_changes("main", "codes", &edits).await, Ok(1));
    }
    let types = "SELECT (SELECT typeof(code) FROM codes WHERE id = 1) || ' ' || \
                 (SELECT typeof(code) FROM codes WHERE id = 2) || ' ' || (SELECT typeof(n) FROM codes WHERE id = 3)";
    assert_eq!(
        first_value(driver.as_ref(), types).await,
        text("integer text integer"),
        "a typed 5 is a number, a copied '5' a text, a column of numbers keeps a number"
    );
}

#[tokio::test]
async fn an_sql_file_leaves_the_generated_columns_to_sqlite() {
    let driver = file_of(
        "CREATE TABLE areas (id INTEGER PRIMARY KEY, x INTEGER, y INTEGER GENERATED ALWAYS AS (x * 2) STORED,
            z INTEGER AS (x * 3));
         INSERT INTO areas (id, x) VALUES (1, 5), (2, 7);",
    )
    .await;
    let sql = sql_file_of(driver.as_ref(), "areas").await;
    assert!(
        sql.contains("INSERT INTO \"areas\" (\"id\", \"x\") VALUES\n(1, 5),\n(2, 7);"),
        "{sql}"
    );
    let other = file_of(&sql).await;
    let found = rows(other.as_ref(), "areas", "").await;
    assert_eq!(found, rows(driver.as_ref(), "areas", "").await);
    assert_eq!(found[1], [text("2"), text("7"), text("14"), text("21")]);
    // a CSV file is read by people and other programs: it keeps them; the order of the page may be one of them
    let mut csv: Vec<u8> = Vec::new();
    let mut by_generated = request("areas", "");
    by_generated.order_by = "y".to_string();
    by_generated.descending = true;
    driver
        .export_table(&by_generated, ExportFormat::Csv, &mut csv)
        .await
        .unwrap();
    assert!(String::from_utf8(csv)
        .unwrap()
        .ends_with("id,x,y,z\r\n2,7,14,21\r\n1,5,10,15\r\n"));
    let mut sorted: Vec<u8> = Vec::new();
    driver
        .export_table(&by_generated, ExportFormat::Sql, &mut sorted)
        .await
        .unwrap();
    assert!(String::from_utf8(sorted)
        .unwrap()
        .ends_with("(2, 7),\n(1, 5);\n"));
}

#[tokio::test]
async fn show_sql_is_what_save_runs() {
    let driver = shop().await;
    let edits = TableEdits {
        updates: vec![RowChange {
            key: vec![Some("3".to_string())],
            values: vec![
                edit("name", Some("it's \"new\" ? $1")),
                edit("score", Some("2.5")),
            ],
            old: vec![edit("name", Some("it's"))],
        }],
        inserts: vec![vec![
            edit("id", Some("4")),
            edit("name", Some("Deniz")),
            edit("joined", Some("2026-12-07 10:00:00")),
        ]],
        deletes: vec![vec![Some("2".to_string())]],
        ..TableEdits::default()
    };
    let sql = driver.save_sql("main", "customers", &edits).await.unwrap();
    assert!(sql.starts_with("-- What Save runs."), "{sql}");
    assert!(sql.contains("\nBEGIN IMMEDIATE;\n"), "{sql}");
    assert!(sql.contains("'it''s \"new\" ? $1'"), "{sql}");
    assert!(sql.trim_end().ends_with("COMMIT;"), "{sql}");
    // the text shown runs as it is in another file, and does what Save does
    let copy = new_file();
    create_sqlite_file(&copy.to_string_lossy()).unwrap();
    let other = open(&copy).await;
    assert_eq!(other.run_query("", SHOP, false).await.unwrap().error, None);
    // WHY: joined is the time each file was made (CURRENT_TIMESTAMP), a second apart on a slow machine
    for file in [&driver, &other] {
        let run = file
            .run_query(
                "",
                "UPDATE customers SET joined = '2026-12-07 09:00:00'",
                true,
            )
            .await
            .unwrap();
        assert_eq!(run.error, None);
    }
    let run = other.run_query("", &sql, false).await.unwrap();
    assert_eq!(run.error, None, "{sql}");
    assert!(driver
        .save_changes("main", "customers", &edits)
        .await
        .is_ok());
    for table in ["customers", "orders"] {
        assert_eq!(
            rows(other.as_ref(), table, "").await,
            rows(driver.as_ref(), table, "").await
        );
    }
    let read_only = driver.save_sql("main", "big_orders", &edits).await;
    assert!(read_only.is_err());
}

#[tokio::test]
async fn an_import_writes_every_row_or_none() {
    let driver = shop().await;
    let import = CsvImport {
        database: "main".to_string(),
        table: "customers".to_string(),
        options: CsvOptions {
            delimiter: ",".to_string(),
            has_header: true,
        },
        columns: vec![
            Some("name".to_string()),
            Some("code".to_string()),
            Some("score".to_string()),
        ],
    };
    let mut good =
        std::io::Cursor::new("name,code,score\nDeniz,007,2.5\n\"Ece, E.\",,10\n".as_bytes());
    assert_eq!(driver.import_csv(&import, &mut good).await, Ok(2));
    let found = rows(driver.as_ref(), "customers", "name = 'Deniz'").await;
    assert_eq!(found[0][2], text("007"), "a text column keeps its zeros");
    assert_eq!(found[0][3], text("2.5"));
    let mut bad = std::io::Cursor::new("name,code,score\nFatma,f,1\n,g,2\n".as_bytes());
    let error = driver.import_csv(&import, &mut bad).await.unwrap_err();
    assert!(error.starts_with("Line 3: "), "{error}");
    assert!(rows(driver.as_ref(), "customers", "name = 'Fatma'")
        .await
        .is_empty());
}

#[tokio::test]
async fn an_import_stops_at_a_row_the_table_does_not_take() {
    let driver = file_of(
        "CREATE TABLE codes (code TEXT UNIQUE ON CONFLICT IGNORE);
         CREATE TABLE picky (code TEXT);
         CREATE TRIGGER picky_only BEFORE INSERT ON picky WHEN new.code = 'B' BEGIN SELECT RAISE(IGNORE); END;",
    )
    .await;
    for (table, file) in [("codes", "code\nA\nA\n"), ("picky", "code\nA\nB\n")] {
        let import = import_of(table, &["code"]);
        let error = driver
            .import_csv(&import, &mut file.as_bytes())
            .await
            .unwrap_err();
        assert!(error.starts_with("Line 3: "), "{error}");
        assert!(rows(driver.as_ref(), table, "").await.is_empty(), "{table}");
    }
}

/// A UNIQUE ON CONFLICT REPLACE never deletes a row (and the rows that point at it) for a Save or an import: the row of
/// the same code is an error, and nothing of the file or of the Save is written
#[tokio::test]
async fn a_row_of_the_same_code_never_replaces_the_old_one() {
    let driver = file_of(
        "CREATE TABLE members (id INTEGER PRIMARY KEY, code TEXT UNIQUE ON CONFLICT REPLACE, note TEXT);
         CREATE TABLE visits (id INTEGER PRIMARY KEY, member_id INTEGER REFERENCES members ON DELETE CASCADE);
         INSERT INTO members VALUES (1, 'A', 'old'), (2, 'B', 'b');
         INSERT INTO visits VALUES (1, 1);",
    )
    .await;
    let import = import_of("members", &["id", "code"]);
    let error = driver
        .import_csv(&import, &mut "id,code\n3,C\n4,A\n".as_bytes())
        .await
        .unwrap_err();
    assert!(error.starts_with("Line 3: "), "{error}");
    let insert = TableEdits {
        inserts: vec![vec![edit("id", Some("5")), edit("code", Some("A"))]],
        ..TableEdits::default()
    };
    assert!(driver
        .save_changes("main", "members", &insert)
        .await
        .is_err());
    let update = change(
        &["2"],
        vec![edit("code", Some("A"))],
        vec![edit("code", Some("B"))],
    );
    assert!(driver
        .save_changes("main", "members", &update)
        .await
        .is_err());
    let kept = first_value(
        driver.as_ref(),
        "SELECT group_concat(id || code || note, ' ') FROM members",
    )
    .await;
    assert_eq!(kept, text("1Aold 2Bb"));
    let visits = first_value(driver.as_ref(), "SELECT count(*) FROM visits").await;
    assert_eq!(visits, text("1"));
}

/// The structure changes nothing in another table: a drop whose ON DELETE would delete or change the rows that point
/// at its rows, and a drop of the index a foreign key finds its rows by, are refused before they run
#[tokio::test]
async fn a_drop_changes_no_other_table() {
    let driver = file_of(
        "CREATE TABLE baskets (id INTEGER PRIMARY KEY, code TEXT);
         CREATE UNIQUE INDEX baskets_code ON baskets (code);
         CREATE INDEX baskets_by_code ON baskets (code);
         CREATE TABLE fruits (id INTEGER PRIMARY KEY, basket_id INTEGER REFERENCES baskets ON DELETE CASCADE,
             basket_code TEXT REFERENCES baskets (code));
         CREATE TABLE labels (id INTEGER PRIMARY KEY, basket_id INTEGER REFERENCES baskets ON DELETE SET NULL);
         INSERT INTO baskets VALUES (1, 'X');
         INSERT INTO fruits VALUES (1, 1, 'X'), (2, 1, NULL);",
    )
    .await;
    let drop_table = driver
        .schema_sql("main", "baskets", &SchemaChange::DropTable)
        .await
        .unwrap_err();
    assert!(
        drop_table.contains("fruits") && drop_table.contains("CASCADE"),
        "{drop_table}"
    );
    assert!(driver
        .change_schema("main", "baskets", &SchemaChange::DropTable)
        .await
        .is_err());
    let fruits = first_value(driver.as_ref(), "SELECT count(*) FROM fruits").await;
    assert_eq!(fruits, text("2"));
    let drop_index = SchemaChange::DropIndex {
        name: "baskets_code".to_string(),
    };
    let error = driver
        .change_schema("main", "baskets", &drop_index)
        .await
        .unwrap_err();
    assert!(error.contains("fruits_basket_code_fkey"), "{error}");
    // an index no key needs is dropped; with another unique index of code the first one may go too
    let drop_other = SchemaChange::DropIndex {
        name: "baskets_by_code".to_string(),
    };
    driver
        .change_schema("main", "baskets", &drop_other)
        .await
        .unwrap();
    // a unique index of another collation or a partial one does not serve the key: the first one stays
    let others = driver
        .run_query(
            "",
            "CREATE UNIQUE INDEX baskets_code_nocase ON baskets (code COLLATE NOCASE); \
             CREATE UNIQUE INDEX baskets_code_some ON baskets (code) WHERE code > 'A'",
            true,
        )
        .await
        .unwrap();
    assert_eq!(others.error, None);
    let error = driver
        .change_schema("main", "baskets", &drop_index)
        .await
        .unwrap_err();
    assert!(error.contains("fruits_basket_code_fkey"), "{error}");
    for name in ["baskets_code_nocase", "baskets_code_some"] {
        let drop = SchemaChange::DropIndex {
            name: name.to_string(),
        };
        driver
            .change_schema("main", "baskets", &drop)
            .await
            .unwrap();
    }
    assert_eq!(
        driver
            .run_query(
                "",
                "CREATE UNIQUE INDEX baskets_code_2 ON baskets (code)",
                true
            )
            .await
            .unwrap()
            .error,
        None
    );
    driver
        .change_schema("main", "baskets", &drop_index)
        .await
        .unwrap();
    let write = driver
        .run_query("", "INSERT INTO fruits VALUES (3, 1, 'X')", true)
        .await
        .unwrap();
    assert_eq!(write.error, None);
    // with no row that points at its rows the table is dropped (the rows of labels point at none)
    let empty = driver
        .run_query("", "DELETE FROM fruits", true)
        .await
        .unwrap();
    assert_eq!(empty.error, None);
    let drop_sql = driver
        .schema_sql("main", "baskets", &SchemaChange::DropTable)
        .await
        .unwrap();
    assert_eq!(drop_sql, "DROP TABLE \"main\".\"baskets\"");
}

/// SQLite takes "Ürün" and "ürün" as two tables (only the ASCII letters have no case), so a key of one is not shown as a
/// key of the other, and the rows that point at the one to be dropped are found
#[tokio::test]
async fn a_key_belongs_to_the_table_of_its_own_letters() {
    let driver = file_of(
        "CREATE TABLE \"Ürün\" (id INTEGER PRIMARY KEY, name TEXT);
         CREATE TABLE \"ürün\" (id INTEGER PRIMARY KEY, name TEXT);
         CREATE TABLE sales (id INTEGER PRIMARY KEY, product_id INTEGER REFERENCES \"Ürün\" ON DELETE CASCADE,
             other_id INTEGER REFERENCES SALES (id));
         INSERT INTO \"Ürün\" VALUES (1, 'a'); INSERT INTO \"ürün\" VALUES (1, 'b');
         INSERT INTO sales VALUES (1, 1, NULL);",
    )
    .await;
    let info = driver.table_info("main", "sales").await.unwrap();
    let mut referenced: Vec<&str> = info
        .foreign_keys
        .iter()
        .map(|key| key.referenced_table.as_str())
        .collect();
    referenced.sort();
    assert_eq!(referenced, ["sales", "Ürün"]);
    for table in ["Ürün", "ürün"] {
        let refused = driver
            .change_schema("main", table, &SchemaChange::DropTable)
            .await;
        assert_eq!(refused.is_err(), table == "Ürün", "{table}: {refused:?}");
    }
    let sales = first_value(driver.as_ref(), "SELECT count(*) FROM sales").await;
    assert_eq!(sales, text("1"));
}

/// tools/sample-shop-sqlite.sql (the file of tools/test-sqlite.sh) runs on the SQLite of the app and makes the shop of
/// the test servers: its rows, their links, a number over 2^53 kept whole
#[test]
fn the_sample_file_of_tools_makes_the_shop() {
    let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tools/sample-shop-sqlite.sql");
    let sql = std::fs::read_to_string(sample).unwrap();
    let db = rusqlite::Connection::open_in_memory().unwrap();
    db.execute_batch(&sql).unwrap();
    let number = |query: &str| -> i64 { db.query_row(query, [], |row| row.get(0)).unwrap() };
    let counts = ["customers", "products", "orders", "order_items"]
        .map(|table| number(&format!("SELECT count(*) FROM {table}")));
    assert_eq!(counts, [1284, 40, 3000, 6000]);
    assert_eq!(number("SELECT count(*) FROM pragma_foreign_key_check"), 0);
    assert_eq!(
        number("SELECT external_id FROM customers WHERE id = 5"),
        9_007_199_254_740_998
    );
}

#[tokio::test]
async fn a_null_of_a_file_of_one_column_comes_back() {
    let driver = file_of(
        "CREATE TABLE one (v TEXT); CREATE TABLE back (v TEXT);
         INSERT INTO one VALUES (NULL), ('x'), (NULL), (''), (NULL);",
    )
    .await;
    let mut file: Vec<u8> = Vec::new();
    let exported = driver
        .export_query(
            "",
            "",
            "SELECT v FROM one ORDER BY rowid",
            ExportFormat::Csv,
            &mut file,
        )
        .await;
    assert_eq!(exported.map(|exported| exported.rows), Ok(5));
    let mut input: &[u8] = &file;
    let imported = driver
        .import_csv(&import_of("back", &["v"]), &mut input)
        .await;
    assert_eq!(imported, Ok(5));
    let sql = "SELECT group_concat(quote(v), ' ') FROM (SELECT v FROM back ORDER BY rowid)";
    assert_eq!(
        first_value(driver.as_ref(), sql).await,
        text("NULL 'x' NULL '' NULL")
    );
}

#[tokio::test]
async fn nothing_writes_through_a_read_only_connection() {
    let (file, other) = (new_file(), new_file());
    for path in [&file, &other] {
        create_sqlite_file(&path.to_string_lossy()).expect("a new file");
    }
    let free = open(&file).await;
    let made = "CREATE TABLE kept (id INTEGER PRIMARY KEY, n INT NOT NULL); INSERT INTO kept VALUES (1, 10), (2, 20)";
    assert_eq!(free.run_query("", made, false).await.unwrap().error, None);
    let only_reads = ConnectionSettings {
        read_only: true,
        ..settings_of(&file)
    };
    let driver = connect(&only_reads, &Secrets::default(), &SshTrust::default())
        .await
        .expect("the file opens");
    let attached = format!(
        "ATTACH '{}' AS other; CREATE TABLE other.t (v)",
        other.to_string_lossy()
    );
    let writes = [
        "WITH a AS (SELECT 1) DELETE FROM kept",
        "PRAGMA query_only = OFF; DELETE FROM kept WHERE id = 1",
        "PRAGMA user_version = 7",
        attached.as_str(),
    ];
    locked::check(free.as_ref(), driver.as_ref(), "main", &writes).await;
    // WHY with no answer asked first: a DELETE of every row is refused at once, not after a question
    let run = driver
        .run_query("", "DELETE FROM kept", false)
        .await
        .unwrap();
    assert!(!run.every_row && run.error.is_some());
}

#[tokio::test]
async fn a_database_file_is_counted_and_never_dropped() {
    let driver = shop().await;
    let content = driver.database_content("main").await.unwrap();
    assert!(content.tables > 0 && content.rows > 0);
    assert!(content.locked_reason.contains("never deletes"));
    for change in [DatabaseChange::Create, DatabaseChange::Drop] {
        assert!(driver.database_sql("main", change).is_err());
        assert!(driver.change_database("main", change).await.is_err());
    }
    assert_eq!(driver.database_content("main").await.unwrap(), content);
}

// *** A NAME IN DOUBLE QUOTES: SQLite reads one that is no column as a text, so a name with a mistake gives no error

const QUOTED: &str = "
    CREATE TABLE tasks (id INTEGER PRIMARY KEY, \"the state\" TEXT, who TEXT, place TEXT);
    INSERT INTO tasks VALUES (1, 'done', 'Ada', 'x'), (2, 'done', 'Can', 'y'), (3, 'open', 'Ada', 'z');
    CREATE TABLE log (what TEXT);
    CREATE VIEW who_does AS SELECT who, \"place\" FROM tasks;
    CREATE TRIGGER moved AFTER UPDATE OF \"the state\" ON tasks BEGIN
        INSERT INTO log SELECT \"place\" FROM tasks WHERE id = new.id;
    END;
";

#[tokio::test]
async fn a_wrong_name_in_double_quotes_changes_and_shows_nothing() {
    let driver = file_of(QUOTED).await;
    let driver = driver.as_ref();
    // (the key finds the rows, so nobody is asked about every row)
    let wrong = "DELETE FROM tasks WHERE id > 1 AND \"the stat\" <> 'done'";
    let run = driver.run_query("", wrong, false).await.unwrap();
    assert!(
        run.error.as_deref().unwrap_or("").contains("the stat"),
        "{run:?}"
    );
    assert_eq!(rows(driver, "tasks", "").await.len(), 3);

    let condition = "\"the stat\" <> 'done'";
    let page = driver.table_page(&request("tasks", condition)).await;
    assert!(page.is_err_and(|error| error.contains("the stat")));
    let mut out = Vec::new();
    let exported = driver
        .export_table(&request("tasks", condition), ExportFormat::Csv, &mut out)
        .await;
    assert!(exported.is_err_and(|error| error.contains("the stat")));
    let read = "SELECT \"the stat\" FROM tasks";
    let exported = driver
        .export_query("", "", read, ExportFormat::Csv, &mut out)
        .await;
    assert!(exported.is_err_and(|error| error.contains("the stat")));

    let right = rows(driver, "tasks", "\"the state\" <> 'done'").await;
    assert_eq!(right.len(), 1);
    driver.close().await;
}

/// A foreign key may write the names of its columns in other letters, and compares its values as the column it points
/// at does: the page finds both columns by their names, and a link shows the rows a delete takes
#[tokio::test]
async fn a_link_finds_the_rows_the_foreign_key_holds() {
    let driver = file_of(
        "CREATE TABLE Parent (ID INTEGER PRIMARY KEY, Code TEXT COLLATE NOCASE UNIQUE);
         CREATE TABLE child (id INTEGER PRIMARY KEY, Pid REFERENCES parent(id) ON UPDATE SET NULL,
                             code TEXT, num TEXT REFERENCES parent ON DELETE CASCADE,
                             FOREIGN KEY (CODE) REFERENCES PARENT (code) ON DELETE CASCADE);
         INSERT INTO Parent VALUES (7, 'ABC'), (8, 'x');
         INSERT INTO child VALUES (1, 7, 'abc', '8'), (2, 8, 'ABC', '07'), (3, NULL, 'x', NULL);",
    )
    .await;
    let driver = driver.as_ref();
    let parent = driver.table_page(&request("Parent", "")).await.unwrap();
    let columns = |key: &ForeignKey| (key.columns.clone(), key.referenced_columns.clone());
    let keys: Vec<_> = parent.info.referenced_by.iter().map(columns).collect();
    let name = |text: &str| vec![text.to_string()];
    for pair in [
        (name("Pid"), name("ID")),
        (name("code"), name("Code")),
        (name("num"), name("ID")),
    ] {
        assert!(keys.contains(&pair), "{pair:?}: {keys:?}");
    }
    let child = driver.table_page(&request("child", "")).await.unwrap();
    assert!(child
        .info
        .foreign_keys
        .iter()
        .all(|key| key.referenced_table == "Parent"));
    for (column, value, expected) in [("code", "ABC", "1 2"), ("num", "7", "2"), ("Pid", "7", "1")]
    {
        let key = parent
            .info
            .referenced_by
            .iter()
            .find(|key| key.columns == [column])
            .unwrap();
        let link = LinkAsk {
            values: vec![text(value)],
            key: Some(key.clone()),
            ..Default::default()
        };
        let filter = driver.link_filter(&link).unwrap();
        let found = rows(driver, "child", &filter).await;
        let ids: Vec<String> = found.iter().map(|row| format!("{:?}", row[0])).collect();
        let wanted: Vec<String> = expected
            .split(' ')
            .map(|id| format!("{:?}", text(id)))
            .collect();
        assert_eq!(ids, wanted, "{filter}");
    }
    driver.close().await;
}

/// A column without a type keeps the text '5' and the number 5 apart, and the page shows 5 of both: the link of each opens
/// the rows of its own key, in both directions
#[tokio::test]
async fn a_link_of_a_text_that_reads_as_a_number_opens_its_own_row() {
    let driver = file_of(
        "CREATE TABLE teams (id INTEGER PRIMARY KEY, code UNIQUE);
         CREATE TABLE kids (id INTEGER PRIMARY KEY, code TEXT REFERENCES teams (code), raw REFERENCES teams (code));
         INSERT INTO teams VALUES (1, '5'), (2, 5);
         INSERT INTO kids VALUES (1, '5', 5), (2, NULL, '5');",
    )
    .await;
    let driver = driver.as_ref();
    let teams = driver.table_page(&request("teams", "")).await.unwrap();
    assert_eq!(teams.number_texts, [(0, 1)]);
    let found = async |table: &str, link: LinkAsk| {
        let filter = driver.link_filter(&link).unwrap();
        let found = rows(driver, table, &filter).await;
        assert_eq!(found.len(), 1, "{filter}");
        found[0][0].clone()
    };
    for (type_name, team, by_text, by_raw) in [("TEXT", "1", "1", "2"), ("", "2", "", "1")] {
        let to_team = LinkAsk {
            columns: vec!["code".to_string()],
            values: vec![text("5")],
            types: vec![type_name.to_string()],
            key: None,
        };
        assert_eq!(found("teams", to_team.clone()).await, text(team));
        for (column, kid) in [("code", by_text), ("raw", by_raw)] {
            let mut keys = teams.info.referenced_by.iter();
            let key = keys.find(|key| key.columns == [column]).cloned();
            // (no text of a column of texts is the number 5)
            if !kid.is_empty() {
                let to_kid = LinkAsk {
                    key,
                    ..to_team.clone()
                };
                assert_eq!(found("kids", to_kid).await, text(kid), "{column}");
            }
        }
    }
    driver.close().await;
}

/// A view of an old file has a text in double quotes: a new column of that name would take its place, without a word
#[tokio::test]
async fn a_new_column_is_not_what_a_view_means_by_its_text() {
    let file = new_file();
    let db = rusqlite::Connection::open(&file).unwrap();
    db.execute_batch(
        "CREATE TABLE clients (id INTEGER PRIMARY KEY, state TEXT);
         INSERT INTO clients VALUES (1, 'active'), (2, 'closed');
         CREATE TABLE log (what TEXT);
         CREATE VIEW present AS SELECT \"id\" FROM clients WHERE state = \"active\";
         CREATE TRIGGER noted AFTER INSERT ON clients WHEN NEW.state = \"closed\"
            BEGIN INSERT INTO log VALUES (\"it is closed\"); END;",
    )
    .unwrap();
    let driver = open(&file).await;
    let driver = driver.as_ref();
    let added = add_column("Active");
    let changed = driver.change_schema("main", "clients", &added).await;
    assert_eq!(changed, Ok(()));
    let by_hand = "ALTER TABLE clients ADD COLUMN closed INTEGER; \
                   INSERT INTO clients (id, state) VALUES (3, 'closed'), (4, 'active')";
    let run = driver
        .run_in_session("tab", "main", by_hand, false)
        .await
        .unwrap();
    assert_eq!(run.error, None);
    let present: Vec<i64> = read_numbers(&db, "SELECT id FROM present ORDER BY id");
    assert_eq!(present, [1, 4]);
    let noted: Vec<i64> = read_numbers(&db, "SELECT count(*) FROM log");
    assert_eq!(noted, [1]);
    driver.close().await;
}

/// SQLite lets a column go that a trigger writes in the list of an INSERT, and says nothing of one that writes whole rows
/// when their table gets another number of columns: no row could be added to the table of the trigger after it
#[tokio::test]
async fn a_change_that_stops_a_trigger_is_taken_back() {
    let driver = file_of(
        "CREATE TABLE orders (id INTEGER PRIMARY KEY, total REAL);
         CREATE TABLE log (id INTEGER PRIMARY KEY, what TEXT, note TEXT);
         CREATE TABLE whole (id INTEGER PRIMARY KEY, what TEXT);
         CREATE TABLE free (id INTEGER PRIMARY KEY, what TEXT);
         CREATE TRIGGER noted AFTER INSERT ON orders BEGIN INSERT INTO log (what) VALUES ('it''s new'); END;
         CREATE TRIGGER copied AFTER DELETE ON orders BEGIN INSERT INTO whole VALUES (NULL, OLD.total); END;",
    )
    .await;
    let driver = driver.as_ref();
    let run = async |table: &str, change: SchemaChange| {
        driver.change_schema("main", table, &change).await
    };
    let drop = |name: &str| SchemaChange::DropColumn {
        name: name.to_string(),
    };
    for (table, change, act) in [
        ("log", drop("what"), "added"),
        ("whole", drop("what"), "deleted"),
        ("whole", add_column("more"), "deleted"),
    ] {
        let error = run(table, change).await.unwrap_err();
        assert!(
            error.contains("\"orders\"") && error.contains(act),
            "{error}"
        );
    }
    // (what breaks nothing goes on, a new name too: SQLite writes it into the triggers)
    for (table, change) in [
        ("log", drop("note")),
        ("log", add_column("more")),
        ("free", drop("what")),
    ] {
        assert_eq!(run(table, change).await, Ok(()), "{table}");
    }
    for (table, new_name) in [("log", "diary"), ("orders", "sales")] {
        let new_name = new_name.to_string();
        let renamed = run(table, SchemaChange::RenameTable { new_name }).await;
        assert_eq!(renamed, Ok(()));
    }
    let sql = "INSERT INTO sales VALUES (1, 2.5); DELETE FROM sales WHERE id = 1; \
               SELECT (SELECT what FROM diary) || (SELECT what FROM whole)";
    let run = driver.run_query("", sql, false).await.unwrap();
    assert_eq!(run.error, None);
    assert_eq!(run.results[2].rows[0][0], text("it's new2.5"));
    driver.close().await;
}

/// SQLite drops a table other tables point at or write into: no new row could be added to them after it. Also when no row
/// of them points at it yet (the rows that do are the ones of a_drop_changes_no_other_table)
#[tokio::test]
async fn a_table_another_one_needs_is_not_dropped() {
    let driver = file_of(
        "CREATE TABLE teams (id INTEGER PRIMARY KEY);
         CREATE TABLE kids (id INTEGER PRIMARY KEY, team INTEGER REFERENCES teams ON DELETE CASCADE);
         CREATE TABLE sales (id INTEGER PRIMARY KEY);
         CREATE TABLE journal (id INTEGER PRIMARY KEY, sale INTEGER);
         CREATE TRIGGER noted AFTER INSERT ON sales BEGIN INSERT INTO journal (sale) VALUES (NEW.id); END;
         INSERT INTO teams VALUES (1);",
    )
    .await;
    let driver = driver.as_ref();
    let drop = async |table: &str| {
        driver
            .change_schema("main", table, &SchemaChange::DropTable)
            .await
    };
    for (table, user) in [("teams", "kids"), ("journal", "sales")] {
        let error = drop(table).await.unwrap_err();
        assert!(error.contains(&format!("\"{user}\"")), "{error}");
    }
    let sql = "INSERT INTO sales VALUES (1); INSERT INTO kids VALUES (1, 1); \
               SELECT (SELECT count(*) FROM kids) || ' ' || (SELECT count(*) FROM journal)";
    let run = driver.run_query("", sql, false).await.unwrap();
    assert_eq!(run.error, None);
    assert_eq!(run.results[2].rows[0][0], text("1 1"));
    // (what needs it first, then the table)
    for table in ["kids", "teams", "sales", "journal"] {
        assert_eq!(drop(table).await, Ok(()), "{table}");
    }
    driver.close().await;
}

/// A file of another program may have a virtual table of a module this SQLite does not know, and a view whose table is gone:
/// they stop no change of another table, and what would stop a trigger is still found
#[tokio::test]
async fn a_table_that_can_not_be_read_stops_no_other_change() {
    let file = new_file();
    let db = rusqlite::Connection::open(&file).unwrap();
    db.execute_batch(
        "CREATE TABLE books (id INTEGER PRIMARY KEY, name TEXT);
         CREATE TABLE log (id INTEGER PRIMARY KEY, what TEXT);
         CREATE TRIGGER noted AFTER INSERT ON books BEGIN INSERT INTO log (what) VALUES (NEW.name); END;
         CREATE TABLE gone (a);
         CREATE VIEW broken AS SELECT a FROM gone;
         CREATE TRIGGER through INSTEAD OF INSERT ON broken BEGIN INSERT INTO log (what) VALUES (NEW.a); END;
         DROP TABLE gone;
         PRAGMA writable_schema = ON;
         INSERT INTO sqlite_schema VALUES ('table', 'catalog', 'catalog', 0,
                                           'CREATE VIRTUAL TABLE catalog USING no_such_module(''books.zip'')');",
    )
    .unwrap();
    drop(db);
    let driver = open(&file).await;
    let driver = driver.as_ref();
    let added = driver
        .change_schema("main", "books", &add_column("more"))
        .await;
    assert_eq!(added, Ok(()));
    let drop = SchemaChange::DropTable;
    let error = driver
        .change_schema("main", "log", &drop)
        .await
        .unwrap_err();
    assert!(error.contains("\"books\""), "{error}");
    let kept = driver
        .run_query(
            "",
            "SELECT count(*) FROM sqlite_schema WHERE name = 'catalog'",
            false,
        )
        .await
        .unwrap();
    assert_eq!(kept.results[0].rows[0][0], text("1"));
    driver.close().await;
}

/// A column without a type keeps 5 and '5' apart, and the page shows 5 of both: the list of a condition has it once
#[tokio::test]
async fn a_value_that_shows_twice_is_listed_once() {
    let driver = file_of(
        "CREATE TABLE codes (code); INSERT INTO codes VALUES (5), ('5'), ('a'), (7), ('5');",
    )
    .await;
    let request = ozden_db_core::ValuesRequest {
        database: "main".to_string(),
        table: "codes".to_string(),
        column: "code".to_string(),
        search: String::new(),
        limit: 10,
        cancel_key: String::new(),
    };
    let found = driver.column_values(&request).await.unwrap();
    assert_eq!(found.values, ["5", "7", "a"]);
    driver.close().await;
}

fn add_column(name: &str) -> SchemaChange {
    SchemaChange::AddColumn {
        column: ColumnDefinition {
            name: name.to_string(),
            type_name: "INTEGER".to_string(),
            is_nullable: true,
            default: ColumnDefault::None,
            is_auto: false,
            on_update: String::new(),
            comment: String::new(),
            charset: String::new(),
            collation: String::new(),
        },
        after: None,
    }
}

fn read_numbers(db: &rusqlite::Connection, sql: &str) -> Vec<i64> {
    let mut statement = db.prepare(sql).unwrap();
    let rows = statement.query_map([], |row| row.get(0)).unwrap();
    rows.map(Result::unwrap).collect()
}

/// A view or a trigger with a text in double quotes makes SQLite read its texts; the names of the person stay names
#[tokio::test]
async fn a_text_of_a_view_does_not_make_a_wrong_name_a_text() {
    let file = new_file();
    let db = rusqlite::Connection::open(&file).unwrap();
    db.execute_batch(
        "CREATE TABLE tasks (id INTEGER PRIMARY KEY, state TEXT);
         INSERT INTO tasks VALUES (1, 'open'), (2, 'done'), (3, 'done');
         CREATE TABLE log (what TEXT);
         CREATE VIEW marked AS SELECT id, state, \"old\" AS mark FROM tasks;
         CREATE TRIGGER gone AFTER DELETE ON tasks BEGIN INSERT INTO log VALUES (\"done\"); END;",
    )
    .unwrap();
    drop(db);
    let driver = open(&file).await;
    let driver = driver.as_ref();
    for wrong in [
        "SELECT * FROM marked WHERE \"stat\" <> 'done'",
        "DELETE FROM tasks WHERE id IN (SELECT id FROM marked WHERE \"stat\" <> 'done')",
        "DELETE FROM tasks WHERE id > 0 AND \"stat\" <> 'done'",
        "DELETE FROM tasks WHERE id > 0 AND /* \"state\" */ \"stat\" <> '\"state\"' -- \"state\"",
    ] {
        let run = driver.run_query("", wrong, false).await.unwrap();
        let error = run.error.unwrap_or_default();
        assert!(
            error.contains("no such column: \"stat\""),
            "{wrong}: {error}"
        );
    }
    let condition = "\"stat\" <> 'done'";
    let page = driver.table_page(&request("marked", condition)).await;
    assert!(page.is_err_and(|error| error.contains("\"stat\"")));
    let mut out = Vec::new();
    let exported = driver
        .export_table(&request("marked", condition), ExportFormat::Csv, &mut out)
        .await;
    assert!(exported.is_err_and(|error| error.contains("\"stat\"")));
    assert_eq!(rows(driver, "tasks", "").await.len(), 3);

    // The same words as a text of the person ('old', 'done') are no names
    let mark = "\"mark\" = 'old'";
    assert_eq!(rows(driver, "marked", mark).await.len(), 3);
    let right = "SELECT * FROM marked WHERE mark = 'old'; DELETE FROM tasks WHERE id = 2 AND \"state\" = 'done'";
    let run = driver.run_query("", right, false).await.unwrap();
    assert_eq!(run.error, None);
    assert_eq!(run.results[0].rows.len(), 3);
    let logged = first_value(driver, "SELECT what FROM log").await;
    assert_eq!(logged, text("done"));
    driver.close().await;
}

#[tokio::test]
async fn a_column_a_view_or_a_trigger_uses_is_not_dropped() {
    let driver = file_of(QUOTED).await;
    let driver = driver.as_ref();
    let drop = SchemaChange::DropColumn {
        name: "place".to_string(),
    };
    let dropped = driver.change_schema("", "tasks", &drop).await;
    assert!(
        dropped
            .as_ref()
            .is_err_and(|error| error.contains("who_does") || error.contains("moved")),
        "{dropped:?}"
    );
    assert_eq!(
        rows(driver, "who_does", "").await[0],
        [text("Ada"), text("x")]
    );
    // the same by hand, in an SQL tab
    let by_hand = "ALTER TABLE tasks DROP COLUMN place";
    let run = driver.run_query("", by_hand, false).await.unwrap();
    assert!(run.error.is_some(), "{run:?}");
    // a name that holds a quote: SQLite tells it in another way than a statement writes it
    let made = "CREATE TABLE parts (id INTEGER PRIMARY KEY, \"6\"\" pipe\" TEXT); INSERT INTO parts VALUES (1, 'steel'); \
                CREATE VIEW pipes AS SELECT \"6\"\" pipe\" AS kind FROM parts";
    let run = driver.run_query("", made, false).await.unwrap();
    assert_eq!(run.error, None);
    let drop = SchemaChange::DropColumn {
        name: "6\" pipe".to_string(),
    };
    let dropped = driver.change_schema("", "parts", &drop).await;
    assert!(dropped.is_err_and(|error| error.contains("pipes")));
    assert_eq!(rows(driver, "pipes", "").await, [[text("steel")]]);
    driver.close().await;
}

/// The views and the triggers of an older program may hold their texts in double quotes: they work as before
#[tokio::test]
async fn a_schema_with_texts_in_double_quotes_still_works() {
    let file = new_file();
    let db = rusqlite::Connection::open(&file).unwrap();
    db.execute_batch(
        "CREATE TABLE tasks (id INTEGER PRIMARY KEY, who TEXT, spare TEXT);
         INSERT INTO tasks VALUES (1, 'Ada', 's'), (2, 'Can', 's');
         CREATE TABLE log (what TEXT);
         CREATE VIEW marked AS SELECT who, \"a text\" AS mark FROM tasks WHERE who <> \"nobody\";
         CREATE TRIGGER moved AFTER UPDATE ON tasks BEGIN INSERT INTO log VALUES (\"changed\"); END;",
    )
    .unwrap();
    drop(db);
    let driver = open(&file).await;
    let driver = driver.as_ref();
    assert_eq!(
        rows(driver, "marked", "who = 'Can'").await,
        [[text("Can"), text("a text")]]
    );
    let update =
        "UPDATE tasks SET who = 'Ada L.' WHERE id = 1; SELECT mark FROM marked WHERE who = 'Can'";
    let run = driver.run_query("", update, false).await.unwrap();
    assert_eq!(run.error, None);
    assert_eq!(run.results[1].rows, [[text("a text")]]);
    let edits = change(
        &["2"],
        vec![edit("who", Some("Can B."))],
        vec![edit("who", Some("Can"))],
    );
    assert_eq!(driver.save_changes("", "tasks", &edits).await, Ok(1));
    assert_eq!(rows(driver, "log", "").await.len(), 2);
    let drop = SchemaChange::DropColumn {
        name: "spare".to_string(),
    };
    assert_eq!(driver.change_schema("", "tasks", &drop).await, Ok(()));
    assert_eq!(rows(driver, "marked", "").await.len(), 2);
    // A view with a text beside one that uses the column: the column stays, in the dialog and in an SQL tab
    let made = "ALTER TABLE tasks ADD COLUMN place TEXT DEFAULT 'x'; CREATE VIEW places AS SELECT \"place\" FROM tasks";
    let run = driver.run_query("", made, false).await.unwrap();
    assert_eq!(run.error, None);
    let old_view = "CREATE VIEW old AS SELECT \"a text\" AS mark";
    rusqlite::Connection::open(&file)
        .and_then(|db| db.execute_batch(old_view))
        .unwrap();
    let dropped = driver
        .change_schema(
            "",
            "tasks",
            &SchemaChange::DropColumn {
                name: "place".to_string(),
            },
        )
        .await;
    assert!(
        dropped
            .as_ref()
            .is_err_and(|error| error.contains("places")),
        "{dropped:?}"
    );
    let by_hand = "ALTER TABLE tasks DROP COLUMN place";
    let run = driver.run_query("", by_hand, false).await.unwrap();
    assert!(
        run.error.as_deref().unwrap_or("").contains("places"),
        "{run:?}"
    );
    assert_eq!(rows(driver, "places", "").await[0], [text("x")]);
    let kept = "SELECT sql FROM sqlite_schema WHERE name = 'old'";
    assert_eq!(first_value(driver, kept).await, text(old_view));
    let renamed = "ALTER TABLE tasks RENAME COLUMN place TO room";
    let run = driver.run_query("", renamed, false).await.unwrap();
    assert_eq!(run.error, None);
    assert_eq!(rows(driver, "places", "").await[0], [text("x")]);
    assert_eq!(rows(driver, "old", "").await, [[text("a text")]]);
    driver.close().await;
}

/// The types of the two columns of a key, each with the end of its table
const KEY_TYPES: &[(&str, &str)] = &[
    ("", ""),
    ("TEXT", ""),
    ("INTEGER", ""),
    ("REAL", ""),
    ("NUMERIC", ""),
    ("BLOB", ""),
    ("ANY", ""),
    ("DECIMAL(10,2)", ""),
    ("TEXT COLLATE NOCASE", ""),
    ("VARCHAR(20) COLLATE RTRIM", ""),
    ("TEXT", "STRICT"),
    ("INT", "STRICT"),
    ("REAL", "STRICT"),
    ("ANY", "STRICT"),
];
const KEYS: &[&str] = &[
    "5",
    "'5'",
    "'05'",
    "'5 '",
    "'5.0'",
    "7.0",
    "5.5",
    "'5.5'",
    "'5.50'",
    "'-0'",
    "0",
    "'1e3'",
    "1000",
    "'+6'",
    "' 8'",
    "1e16",
    "0.00001",
    "'0.00001'",
    "'abc'",
    "'ABC'",
    "'abd '",
    "''",
    "12345678912345678",
    "123456789012345678",
    "9223372036854775807",
];

/// The row a saved key points at, as SQLite says it ("": none)
const POINTED: &str = "SELECT group_concat(k.word || ' ' || coalesce(t.name, '')) FROM kids k \
                       LEFT JOIN teams t ON t.code = +k.team";

/// Every key the list of a foreign key offers finds its own row after a Save, and one it does not offer could not: for each
/// pair of types, SQLite says both
#[tokio::test]
async fn a_key_is_offered_only_the_rows_it_can_point_at() {
    let file = new_file();
    create_sqlite_file(&file.to_string_lossy()).expect("a new file");
    let driver = open(&file).await;
    let mut wrong = Vec::new();
    let (mut offered_count, mut left_out_count) = (0, 0);
    for (team_type, team_end) in KEY_TYPES {
        // (a cell of bytes takes a file, so it has no list)
        for (kid_type, kid_end) in KEY_TYPES.iter().filter(|(name, _)| *name != "BLOB") {
            let pair = format!("{kid_type} {kid_end} to {team_type} {team_end}");
            let made = format!(
                "DROP TABLE IF EXISTS kids; DROP TABLE IF EXISTS teams; \
                 CREATE TABLE teams (code {team_type} UNIQUE, name TEXT) {team_end}; \
                 CREATE TABLE kids (id INTEGER PRIMARY KEY, team {kid_type} REFERENCES teams (code), word TEXT) \
                 {kid_end}"
            );
            let run = driver.run_query("", &made, true).await.unwrap();
            assert_eq!(run.error, None, "{pair}");
            for (number, key) in KEYS.iter().enumerate() {
                // (a STRICT table does not take every key)
                let sql = format!("INSERT OR IGNORE INTO teams VALUES ({key}, 'r{number}')");
                driver.run_query("", &sql, true).await.unwrap();
            }
            let info = driver.table_info("main", "kids").await.unwrap();
            let mut asked = request("teams", "");
            asked.listed_for = info.foreign_keys.first().cloned();
            let page = driver.table_page(&asked).await.unwrap();
            for (place, row) in page.rows.iter().enumerate() {
                let [CellValue::Text(key), CellValue::Text(name)] = &row[row.len() - 2..] else {
                    panic!("{pair}: {row:?}");
                };
                let is_offered = !page.unreached.contains(&place);
                let key_place = row.len() - 2;
                let team = CellEdit {
                    is_text: page.number_texts.contains(&(place, key_place)),
                    ..edit("team", Some(key))
                };
                let edits = TableEdits {
                    inserts: vec![vec![team, edit("word", Some(name))]],
                    ..Default::default()
                };
                let saved = driver.save_changes("main", "kids", &edits).await;
                let pointed = driver
                    .run_query("", &format!("{POINTED}; DELETE FROM kids"), true)
                    .await
                    .unwrap();
                let pointed = pointed.results[0].rows[0][0].clone();
                let is_found = saved.is_ok() && pointed == text(&format!("{name} {name}"));
                if is_offered != is_found {
                    wrong.push(format!(
                        "{pair}: {key} offered {is_offered}, {pointed:?}, {saved:?}"
                    ));
                }
                match is_offered {
                    true => offered_count += 1,
                    false => left_out_count += 1,
                }
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "{} wrong:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
    assert!(
        offered_count > 2500 && left_out_count > 500,
        "{offered_count}, {left_out_count}"
    );
    driver.close().await;
}

/// A collation of another app (Android writes COLLATE LOCALIZED), which SQLite does not know here: a Save works, since a
/// key is compared by the column it points at, and so does the list it is chosen from
#[tokio::test]
async fn a_key_with_an_unknown_collation_has_its_list() {
    let file = new_file();
    let db = rusqlite::Connection::open(&file).unwrap();
    db.execute_batch(
        "CREATE TABLE teams (code TEXT PRIMARY KEY); INSERT INTO teams VALUES ('a'), ('05'); \
         CREATE TABLE kids (id INTEGER PRIMARY KEY, team INT REFERENCES teams (code)); \
         PRAGMA writable_schema = ON; \
         UPDATE sqlite_schema SET sql = replace(sql, 'team INT', 'team INT COLLATE LOCALIZED') WHERE name = 'kids'",
    )
    .unwrap();
    drop(db);
    let driver = open(&file).await;
    let info = driver.table_info("main", "kids").await.unwrap();
    let mut asked = request("teams", "");
    asked.listed_for = info.foreign_keys.first().cloned();
    let page = driver.table_page(&asked).await.unwrap();
    assert_eq!(page.rows, [[text("05")], [text("a")]]);
    assert_eq!(page.unreached, [0]);
    let edits = TableEdits {
        inserts: vec![vec![edit("team", Some("a"))]],
        ..Default::default()
    };
    let saved = driver.save_changes("main", "kids", &edits).await;
    assert!(saved.is_ok(), "{saved:?}");
    driver.close().await;
}

/// The same collation on a key that is the rowid itself: the rowid takes no collation, so its list opens as a Save works
#[tokio::test]
async fn a_rowid_key_with_an_unknown_collation_has_its_list() {
    let file = new_file();
    let db = rusqlite::Connection::open(&file).unwrap();
    db.execute_batch(
        "CREATE TABLE cities (id INTEGER PRIMARY KEY, name TEXT); \
         INSERT INTO cities VALUES (11, 'Ankara'), (12, 'Izmir'); \
         CREATE TABLE people (id INTEGER PRIMARY KEY, city INT REFERENCES cities (id)); \
         PRAGMA writable_schema = ON; \
         UPDATE sqlite_schema SET sql = replace(sql, 'id INTEGER PRIMARY KEY', \
         'id INTEGER PRIMARY KEY COLLATE LOCALIZED') WHERE name = 'cities'",
    )
    .unwrap();
    drop(db);
    let driver = open(&file).await;
    let info = driver.table_info("main", "people").await.unwrap();
    let mut asked = request("cities", "");
    asked.listed_for = info.foreign_keys.first().cloned();
    let page = driver.table_page(&asked).await;
    let page = page.expect("the list of the key opens");
    assert_eq!(page.rows.len(), 2);
    assert!(page.unreached.is_empty(), "{:?}", page.unreached);
    let edits = TableEdits {
        inserts: vec![vec![edit("city", Some("11"))]],
        ..Default::default()
    };
    let saved = driver.save_changes("main", "people", &edits).await;
    assert!(saved.is_ok(), "{saved:?}");
    driver.close().await;
}
