// Bismillah
//
// postgres.rs - Ozden DB v0.4
// THE DRIVER OF POSTGRESQL against the test server of the project (./tools/test-postgres.sh start, 127.0.0.1:5433;
// OZDEN_DB_TEST_POSTGRES=host:port chooses another one with the same sample data): the tree of the schemas, the values
// as the page gets them, a Save that finds a change of another session, the question before an UPDATE or a DELETE of
// every row, the sessions of the SQL tabs and their Stop, the structure and its changes, an export and an import. The
// tests that write make a schema of their own in the database ozden_test; shop is only read.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

#[path = "common/cable.rs"]
mod cable;
#[path = "common/conditions.rs"]
mod conditions;
#[path = "common/locked.rs"]
mod locked;
#[path = "common/offered.rs"]
mod offered;

use cable::Cable;
use ozden_db_core::{
    connect, BytesStart, CellEdit, CellRequest, CellValue, ColumnDefault, ColumnDefinition,
    ConnectionSettings, CsvImport, CsvOptions, DatabaseChange, DatabaseContent, Driver,
    ExportFormat, FilterAsk, FilterColumn, FilterRow, PageRequest, QueryRun, RowChange,
    SchemaChange, Secrets, SshTrust, TableEdits,
};
use std::sync::Arc;
use std::time::{Duration, Instant};

const DEFAULT_SERVER: &str = "127.0.0.1:5433";
const TEST_DATABASE: &str = "ozden_test";

fn settings(database: &str) -> ConnectionSettings {
    let server =
        std::env::var("OZDEN_DB_TEST_POSTGRES").unwrap_or_else(|_| DEFAULT_SERVER.to_string());
    let (host, port) = server
        .split_once(':')
        .expect("OZDEN_DB_TEST_POSTGRES is host:port");
    ConnectionSettings {
        kind: "postgres".to_string(),
        host: host.to_string(),
        port: port.parse().expect("a port number"),
        user: "postgres".to_string(),
        file: String::new(),
        database: database.to_string(),
        use_tls: false,
        ssh: None,
        read_only: false,
    }
}

async fn open(database: &str) -> Box<dyn Driver> {
    match connect(
        &settings(database),
        &Secrets::default(),
        &SshTrust::default(),
    )
    .await
    {
        Ok(driver) => driver,
        Err(error) => panic!(
            "The test server does not answer ({error}). Start it: ./tools/test-postgres.sh start"
        ),
    }
}

/// A schema of its own for a test, in the database ozden_test (made when it is missing), with the statements of sql
/// run in it
async fn test_schema(schema: &str, sql: &str) -> Box<dyn Driver> {
    let server = open("postgres").await;
    let made = server
        .run_query("", &format!("CREATE DATABASE {TEST_DATABASE}"), false)
        .await
        .unwrap();
    server.close().await;
    // WHY "duplicate key" too: two tests that make it at the same time
    if let Some(error) = &made.error {
        let is_there = error.contains("already exists") || error.contains("duplicate key");
        assert!(is_there, "{error}");
    }
    let driver = open(TEST_DATABASE).await;
    let sql = format!("DROP SCHEMA IF EXISTS {schema} CASCADE; CREATE SCHEMA {schema}; {sql}");
    let run = driver.run_query(schema, &sql, true).await.unwrap();
    assert_eq!(run.error, None, "the schema {schema}");
    driver
}

/// 18 for "18.1"; 0 for a version it can not read
fn major_version(driver: &dyn Driver) -> u32 {
    driver
        .server_version()
        .split('.')
        .next()
        .and_then(|part| part.parse().ok())
        .unwrap_or(0)
}

fn request(schema: &str, table: &str, filter: &str) -> PageRequest {
    PageRequest {
        database: schema.to_string(),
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

async fn rows(driver: &dyn Driver, schema: &str, table: &str, filter: &str) -> Vec<Vec<CellValue>> {
    driver
        .table_page(&request(schema, table, filter))
        .await
        .unwrap()
        .rows
}

async fn first_value(driver: &dyn Driver, schema: &str, sql: &str) -> CellValue {
    let run: QueryRun = driver.run_query(schema, sql, false).await.unwrap();
    assert_eq!(run.error, None, "{sql}");
    run.results[0].rows[0][0].clone()
}

fn names_of(nodes: &[ozden_db_core::TreeNode]) -> Vec<String> {
    nodes.iter().map(|node| node.name.clone()).collect()
}

#[tokio::test]
async fn the_tree_shows_the_schemas_and_their_tables() {
    let driver = open("shop").await;
    // WHY not one version: the test server is PostgreSQL 18, the one of the Windows runner of GitHub is older
    assert!(
        major_version(driver.as_ref()) >= 13,
        "{}",
        driver.server_version()
    );
    let schemas = driver.children(&[]).await.unwrap();
    assert_eq!(names_of(&schemas), vec!["billing", "public"]);
    assert!(schemas
        .iter()
        .all(|node| node.kind == "database" && node.has_children));
    let tables = driver.children(&["public".to_string()]).await.unwrap();
    assert_eq!(
        names_of(&tables),
        vec![
            "customers",
            "log_lines",
            "odd \"name",
            "order_items",
            "orders",
            "products",
            "recent_orders"
        ]
    );
    let view = tables
        .iter()
        .find(|node| node.name == "recent_orders")
        .unwrap();
    assert_eq!(view.kind, "view");
    let columns = driver.database_columns("billing").await.unwrap();
    let names: Vec<&str> = columns.iter().map(|column| column.name.as_str()).collect();
    assert_eq!(names, vec!["id", "customer_id", "issued_at", "total"]);

    let missing = connect(
        &settings("no_such_database"),
        &Secrets::default(),
        &SshTrust::default(),
    )
    .await;
    let error = missing.err().expect("a database that is not there");
    // WHY the reset too on Windows: an older PostgreSQL there (the runner of tests.yml) may close a connection it refused
    // before its error is read (os error 10054); it failed in some runs, with and without the code of that day
    let is_reset_on_windows = cfg!(windows) && error.contains("10054");
    assert!(
        error.contains("no_such_database") || is_reset_on_windows,
        "{error}"
    );
    let mut with_tls = settings("shop");
    with_tls.use_tls = true;
    let error = connect(&with_tls, &Secrets::default(), &SshTrust::default())
        .await
        .err()
        .expect("the test server has no TLS");
    assert!(error.contains("TLS"), "{error}");
}

#[tokio::test]
async fn the_names_the_editor_offers_run_as_they_are_offered() {
    let driver = test_schema("offered", "").await;
    let keywords = "SELECT word FROM pg_get_keywords() ORDER BY word";
    let run = driver.run_query("offered", keywords, false).await.unwrap();
    assert_eq!(run.error, None);
    let words: Vec<String> = run.results[0]
        .rows
        .iter()
        .map(|row| match &row[0] {
            CellValue::Text(word) => word.clone(),
            other => panic!("a word is {other:?}"),
        })
        .collect();
    assert!(
        words.len() > 300,
        "the words of the server: {}",
        words.len()
    );
    offered::check(&*driver, "offered", in_quotes, &words).await;
    driver.close().await;
}

fn in_quotes(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

#[tokio::test]
async fn the_list_of_a_foreign_key_finds_a_part_of_a_key_or_a_name() {
    let driver = open("shop").await;
    let columns = vec!["id".to_string(), "name".to_string()];
    let mut search = request("public", "customers", "");
    search.skip_count = true;
    search.limit = 5;
    // The case is not counted; a % of the text is a letter (no name or id has one)
    search.filter = driver.search_filter(&columns, "zEyNeP").unwrap();
    let page = driver.table_page(&search).await.unwrap();
    let names: Vec<String> = page
        .rows
        .iter()
        .map(|row| match &row[1] {
            CellValue::Text(name) => name.clone(),
            other => format!("{other:?}"),
        })
        .collect();
    assert!(
        !names.is_empty() && names.iter().all(|name| name.contains("Zeynep")),
        "{names:?}"
    );
    assert_eq!(page.total, page.rows.len() as u64, "skip_count: no COUNT");
    search.filter = driver.search_filter(&columns, "100%").unwrap();
    assert!(driver.table_page(&search).await.unwrap().rows.is_empty());
}

#[tokio::test]
async fn a_value_reaches_the_page_as_the_server_writes_it() {
    let driver = open("shop").await;
    let page = driver
        .table_page(&request("public", "customers", "id = 60"))
        .await
        .unwrap();
    assert_eq!(page.total, 1);
    let kinds: Vec<&str> = page
        .info
        .columns
        .iter()
        .map(|column| column.kind.as_str())
        .collect();
    assert_eq!(
        kinds,
        vec![
            "number", "text", "text", "text", "date", "text", "number", "number", "json", "binary",
            "text"
        ]
    );
    assert_eq!(page.info.key, vec!["id"]);
    assert!(page.info.can_edit);
    assert!(page.info.columns[0].is_auto);
    assert!(page
        .info
        .columns
        .iter()
        .all(|column| column.choices.is_empty()));
    // An ENUM type says its labels, in their order (the list of a cell)
    let orders = driver
        .table_page(&request("public", "orders", "id = 1"))
        .await
        .unwrap();
    let status = orders
        .info
        .columns
        .iter()
        .find(|column| column.name == "status")
        .unwrap();
    assert_eq!(status.choices, vec!["new", "paid", "sent", "cancelled"]);
    let row = &page.rows[0];
    assert_eq!(row[0], text("60"));
    assert_eq!(row[4], text("2026-01-17 01:00:00"));
    assert_eq!(row[5], text("true"));
    assert_eq!(row[6], text("2227.80"));
    // WHY the text: 9007199254741053 is over 2^53, a number of JavaScript would round it
    assert_eq!(row[7], text("9007199254741053"));
    assert_eq!(row[8], text("{\"lang\": \"tr\", \"mails\": true}"));
    assert_eq!(
        row[9],
        CellValue::Binary {
            binary: 8,
            hex: "89504E470000003C".to_string()
        }
    );
    assert_eq!(row[10], text("{vip,\"since 2020\"}"));

    let page = driver
        .table_page(&PageRequest {
            order_by: "balance".to_string(),
            descending: true,
            offset: 10,
            limit: 5,
            ..request("public", "customers", "city = 'İzmir'")
        })
        .await
        .unwrap();
    assert_eq!(page.total, 129);
    assert_eq!(page.rows.len(), 5);

    // the order of a column of the table, not of the texts of the page (1, 10, 100, 1000...)
    let first = rows(driver.as_ref(), "public", "customers", "").await;
    let ids: Vec<CellValue> = first.iter().take(12).map(|row| row[0].clone()).collect();
    let expected: Vec<CellValue> = (1..=12).map(|id| text(&id.to_string())).collect();
    assert_eq!(ids, expected);
    let richest = driver
        .table_page(&PageRequest {
            order_by: "balance".to_string(),
            descending: true,
            ..request("public", "customers", "")
        })
        .await
        .unwrap();
    let most = first_value(
        driver.as_ref(),
        "public",
        "SELECT max(balance) FROM customers",
    )
    .await;
    assert_eq!(richest.rows[0][6], most);
    // a column named as a value of the page is still sorted as a column of the table
    let named = test_schema(
        "t_names",
        "CREATE TABLE named (value_0 integer PRIMARY KEY, n integer); \
         INSERT INTO named SELECT g, 13 - g FROM generate_series(1, 12) g",
    )
    .await;
    assert_eq!(
        rows(named.as_ref(), "t_names", "named", "").await[2][0],
        text("3")
    );

    let odd = rows(driver.as_ref(), "public", "odd \"name", "").await;
    assert_eq!(odd[0][2], text("<img src=x onerror=alert(1)>"));
    assert_eq!(odd[1][1], CellValue::Null);
    let log = driver.table_info("public", "log_lines").await.unwrap();
    assert!(!log.can_edit);
    let view = driver.table_info("public", "recent_orders").await.unwrap();
    assert!(!view.can_edit);
}

#[tokio::test]
async fn a_page_reads_only_the_start_of_its_files() {
    let schema = "t_photos";
    // 60 files of 2 MB that do not become smaller in the table; a server may write a bytea as escapes too
    let driver = test_schema(
        schema,
        "CREATE TABLE photos (id int PRIMARY KEY, octet_length int, photo bytea); \
         INSERT INTO photos SELECT g, 60 - g, decode(repeat('89504e47', 524288), 'hex') \
             FROM generate_series(1, 60) g; \
         UPDATE photos SET photo = NULL WHERE id = 2; UPDATE photos SET photo = '' WHERE id = 3",
    )
    .await;
    let mut page = request(schema, "photos", "");
    let read = driver.table_page(&page).await.unwrap();
    let bytes = |binary: usize, hex: &str| CellValue::Binary {
        binary,
        hex: hex.to_string(),
    };
    assert_eq!(read.rows.len(), 60);
    assert_eq!(read.rows[0][2], bytes(2 << 20, &"89504E47".repeat(4)));
    assert_eq!(read.rows[1][2], CellValue::Null);
    assert_eq!(read.rows[2][2], bytes(0, ""));
    // a column named as the size of the file is still the one of the table
    page.order_by = "octet_length".to_string();
    let sorted = driver.table_page(&page).await.unwrap();
    assert_eq!(sorted.rows[0][..2], [text("60"), text("0")]);
    page.order_by = "photo".to_string();
    let by_photo = driver.table_page(&page).await.unwrap();
    assert_eq!(by_photo.rows[0][2], bytes(0, ""));
}

#[tokio::test]
async fn the_condition_of_the_rows_runs_no_second_statement() {
    let driver = open("shop").await;
    let second = driver
        .table_page(&request(
            "public",
            "products",
            "id = 1; DROP TABLE products",
        ))
        .await;
    assert!(second.is_err());
    let quoted = rows(
        driver.as_ref(),
        "public",
        "products",
        "title <> 'a;b' AND id = 2",
    )
    .await;
    assert_eq!(quoted.len(), 1);
    let dollars = rows(
        driver.as_ref(),
        "public",
        "products",
        "title <> $$x;y$$ AND id = 3",
    )
    .await;
    assert_eq!(dollars.len(), 1);
    let wrong = driver
        .table_page(&request("public", "products", "no_such_column = 1"))
        .await
        .err()
        .unwrap();
    assert!(wrong.contains("42703"), "{wrong}");
}

#[tokio::test]
async fn a_save_finds_a_change_of_another_session() {
    let driver = test_schema(
        "t_conflict",
        "CREATE TABLE people (id integer PRIMARY KEY, name text NOT NULL, score numeric(6,2), born date, \
         prefs jsonb, tags text[]); \
         INSERT INTO people VALUES (1, 'Ayşe', 12.50, '2000-01-02', '{\"b\": 1, \"a\": 2}', '{x,y}'), \
         (2, 'Can', NULL, NULL, NULL, NULL)",
    )
    .await;
    let schema = "t_conflict";
    let saved = driver
        .save_changes(
            schema,
            "people",
            &change(
                &["1"],
                vec![
                    edit("score", Some("13")),
                    edit("prefs", Some("{\"c\": 3}")),
                    edit("tags", Some("{a,\"b c\"}")),
                ],
                vec![
                    edit("score", Some("12.50")),
                    edit("prefs", Some("{\"a\": 2, \"b\": 1}")),
                    edit("tags", Some("{x,y}")),
                ],
            ),
        )
        .await;
    assert_eq!(saved, Ok(1));
    let row = &rows(driver.as_ref(), schema, "people", "id = 1").await[0];
    assert_eq!(row[2], text("13.00"));
    assert_eq!(row[4], text("{\"c\": 3}"));
    assert_eq!(row[5], text("{a,\"b c\"}"));

    let other = open(TEST_DATABASE).await;
    let run = other
        .run_query(
            schema,
            "UPDATE people SET name = 'Canan' WHERE id = 2",
            false,
        )
        .await
        .unwrap();
    assert_eq!(run.error, None);
    let lost = driver
        .save_changes(
            schema,
            "people",
            &change(
                &["2"],
                vec![edit("name", Some("Cem"))],
                vec![edit("name", Some("Can"))],
            ),
        )
        .await
        .err()
        .unwrap();
    assert!(lost.contains("Another session changed name"), "{lost}");
    let gone = driver
        .save_changes(
            schema,
            "people",
            &change(
                &["9"],
                vec![edit("name", Some("Cem"))],
                vec![edit("name", Some("Can"))],
            ),
        )
        .await
        .err()
        .unwrap();
    assert!(gone.contains("is not in the table any more"), "{gone}");
    assert_eq!(
        rows(driver.as_ref(), schema, "people", "id = 2").await[0][1],
        text("Canan")
    );

    let null_old = driver
        .save_changes(
            schema,
            "people",
            &change(
                &["2"],
                vec![edit("born", Some("2001-02-03"))],
                vec![edit("born", None)],
            ),
        )
        .await;
    assert_eq!(null_old, Ok(1));
}

#[tokio::test]
async fn a_save_is_all_or_nothing_and_waits_for_a_held_row_only_a_while() {
    let driver = test_schema(
        "t_all",
        "CREATE TABLE items (id integer GENERATED BY DEFAULT AS IDENTITY PRIMARY KEY, n integer NOT NULL \
         DEFAULT 1 CHECK (n > 0), note text DEFAULT 'new'); INSERT INTO items (n) VALUES (10), (20)",
    )
    .await;
    let schema = "t_all";
    let edits = TableEdits {
        updates: vec![RowChange {
            key: vec![Some("1".to_string())],
            values: vec![edit("n", Some("11"))],
            old: Vec::new(),
        }],
        inserts: vec![vec![edit("n", Some("-5"))]],
        deletes: Vec::new(),
        ..TableEdits::default()
    };
    let failed = driver
        .save_changes(schema, "items", &edits)
        .await
        .err()
        .unwrap();
    assert!(failed.contains("23514"), "{failed}");
    assert_eq!(
        rows(driver.as_ref(), schema, "items", "id = 1").await[0][1],
        text("10")
    );

    let added = TableEdits {
        inserts: vec![Vec::new(), vec![edit("n", Some("7")), edit("note", None)]],
        deletes: vec![vec![Some("2".to_string())]],
        ..TableEdits::default()
    };
    assert_eq!(driver.save_changes(schema, "items", &added).await, Ok(3));
    let all = rows(driver.as_ref(), schema, "items", "").await;
    assert_eq!(all.len(), 3);
    // WHY 4 and 5: the Save that failed took the number 3 (a sequence does not take a number back)
    assert_eq!(all[1], vec![text("4"), text("1"), text("new")]);
    assert_eq!(all[2], vec![text("5"), text("7"), CellValue::Null]);

    // a row held by the open transaction of a session: the Save stops after its wait, and saves nothing
    let holder = open(TEST_DATABASE).await;
    let held = holder
        .run_in_session(
            "a",
            schema,
            "BEGIN; UPDATE items SET n = 99 WHERE id = 1",
            false,
        )
        .await
        .unwrap();
    assert_eq!(held.error, None);
    assert!(held.in_transaction);
    let waited = driver
        .save_changes(
            schema,
            "items",
            &change(&["1"], vec![edit("n", Some("5"))], Vec::new()),
        )
        .await
        .err()
        .unwrap();
    assert!(waited.contains("waited 10 s"), "{waited}");
    holder.close_session("a").await;
    assert_eq!(
        rows(driver.as_ref(), schema, "items", "id = 1").await[0][1],
        text("10")
    );
}

/// A function of SQL with its body (BEGIN ATOMIC ...; END) is one statement, a line of a comment ends at a "\r" too,
/// and a COMMIT after a comment in another one is still found
#[tokio::test]
async fn the_statements_are_read_as_postgresql_reads_them() {
    let schema = "t_statements";
    let driver = test_schema(schema, "CREATE TABLE batch (id integer PRIMARY KEY)").await;
    let made = driver
        .run_query(
            schema,
            "CREATE FUNCTION two() RETURNS int LANGUAGE sql BEGIN ATOMIC SELECT 1; SELECT CASE WHEN true THEN 2 END; END; \
             SELECT two()",
            false,
        )
        .await
        .unwrap();
    assert_eq!(made.error, None);
    assert_eq!(made.results.len(), 2);
    assert_eq!(made.results[1].rows[0][0], text("2"));
    let lines = driver
        .run_query(schema, "SELECT 1; -- a note\rSELECT 2;\rSELECT 3", false)
        .await
        .unwrap();
    assert_eq!(lines.results.len(), 3, "{lines:?}");
    let failed = driver
        .run_in_session(
            "tab",
            schema,
            "BEGIN; INSERT INTO batch VALUES (1); SELECT bogus",
            false,
        )
        .await
        .unwrap();
    assert!(failed.error.is_some() && failed.in_transaction);
    let committed = driver
        .run_in_session(
            "tab",
            schema,
            "/* a /* b */ c */ COMMIT; INSERT INTO batch VALUES (2)",
            false,
        )
        .await
        .unwrap();
    assert!(
        committed
            .notice
            .as_deref()
            .is_some_and(|notice| notice.starts_with("COMMIT saved nothing")),
        "{committed:?}"
    );
    assert_eq!(
        first_value(driver.as_ref(), schema, "SELECT count(*) FROM batch").await,
        text("0")
    );
    driver.close_session("tab").await;
}

/// PostgreSQL drops every index and constraint of a dropped column with it, also the ones that hold others: a primary
/// key with the column in its INCLUDE, a unique key of two columns, a CHECK between two
#[tokio::test]
async fn a_dropped_column_takes_no_key_of_others_with_it() {
    let driver = test_schema(
        "t_drop_key",
        "CREATE TABLE goods (id integer, label text, shop integer, sku text, low integer, high integer, \
                             note text UNIQUE CHECK (note <> ''), \
                             PRIMARY KEY (id) INCLUDE (label), UNIQUE (shop, sku), CHECK (low < high)); \
         CREATE INDEX by_low ON goods (lower(sku), low); \
         INSERT INTO goods VALUES (1, 'a', 1, 'x', 1, 2, 'n')",
    )
    .await;
    let drop = async |name: &str| {
        let change = SchemaChange::DropColumn {
            name: name.to_string(),
        };
        let shown = driver.schema_sql("t_drop_key", "goods", &change).await;
        let done = driver.change_schema("t_drop_key", "goods", &change).await;
        assert_eq!(shown.is_ok(), done.is_ok(), "{name}: {shown:?} {done:?}");
        done
    };
    for (column, named) in [
        ("label", "PRIMARY KEY (id) INCLUDE (label)"),
        ("sku", "UNIQUE (shop, sku)"),
        ("high", "CHECK ((low < high))"),
        ("low", "by_low"),
    ] {
        let error = drop(column).await.unwrap_err();
        assert!(error.contains(named), "{column}: {error}");
    }
    let again = "INSERT INTO goods VALUES (1, 'b', 2, 'y', 1, 2, 'm')";
    let run = driver.run_query("t_drop_key", again, false).await.unwrap();
    assert!(run.error.unwrap().contains("goods_pkey"));
    // What is only of the column goes with it
    assert_eq!(drop("note").await, Ok(()));
    driver.close().await;
}

/// A partition has an index of its own, with a column of its table in it: the column is dropped in the partition too
#[tokio::test]
async fn a_dropped_column_takes_no_key_of_a_partition_with_it() {
    let driver = test_schema(
        "t_drop_part",
        "CREATE TABLE stock (region integer, sku text, retired boolean, free text) PARTITION BY LIST (region); \
         CREATE TABLE stock_one PARTITION OF stock FOR VALUES IN (1) PARTITION BY LIST (region); \
         CREATE TABLE stock_deep PARTITION OF stock_one FOR VALUES IN (1); \
         CREATE INDEX of_all ON stock (region, free); DROP INDEX of_all; \
         CREATE UNIQUE INDEX only_live ON stock_deep (sku) WHERE NOT retired; \
         INSERT INTO stock VALUES (1, 'abc', false, 'x')",
    )
    .await;
    let drop = async |name: &str| {
        let change = SchemaChange::DropColumn {
            name: name.to_string(),
        };
        driver.change_schema("t_drop_part", "stock", &change).await
    };
    let error = drop("retired").await.unwrap_err();
    assert!(error.contains("only_live"), "{error}");
    assert_eq!(drop("free").await, Ok(()));
    let again = "INSERT INTO stock VALUES (1, 'abc', false)";
    let run = driver.run_query("t_drop_part", again, false).await.unwrap();
    assert!(run.error.unwrap().contains("only_live"));
    driver.close().await;
}

/// The trigger of one table writes into another: a new name of that one, or of its column, stops every new row of the
/// first
#[tokio::test]
async fn a_table_the_function_of_a_trigger_writes_keeps_its_names() {
    let driver = test_schema(
        "t_trigger_log",
        "CREATE TABLE goods (id integer PRIMARY KEY, name text); CREATE TABLE log (what text, name text, at integer); \
         CREATE FUNCTION keep_log() RETURNS trigger LANGUAGE plpgsql AS \
            $$ BEGIN INSERT INTO t_trigger_log.log (what, at) VALUES (NEW.name, NEW.id); RETURN NEW; END $$; \
         CREATE TRIGGER logged BEFORE INSERT ON goods FOR EACH ROW EXECUTE FUNCTION keep_log()",
    )
    .await;
    let change =
        async |change: SchemaChange| driver.change_schema("t_trigger_log", "log", &change).await;
    let drop = |name: &str| SchemaChange::DropColumn {
        name: name.to_string(),
    };
    let rename = SchemaChange::RenameTable {
        new_name: "notes".to_string(),
    };
    for refused in [drop("what"), drop("at"), rename] {
        let error = change(refused).await.unwrap_err();
        assert!(error.contains("keep_log"), "{error}");
    }
    assert_eq!(change(drop("name")).await, Ok(()));
    let add = "INSERT INTO goods VALUES (1, 'a')";
    let run = driver.run_query("t_trigger_log", add, false).await.unwrap();
    assert_eq!(run.error, None);
    driver.close().await;
}

/// What the function of a trigger does with whole rows, with a partition by its own name, or with a column that only has the
/// same name: what it writes is the same before and after a change that is not refused
#[tokio::test]
async fn a_new_row_goes_where_it_went_before_the_change() {
    let drop = |name: &str| SchemaChange::DropColumn {
        name: name.to_string(),
    };
    let more = || SchemaChange::AddColumn {
        column: column("more", "text"),
        after: None,
    };
    let copied = "INSERT INTO history SELECT NEW.*";
    let by_table = "INSERT INTO history SELECT * FROM rows WHERE id = NEW.id";
    let by_parts = "INSERT INTO history VALUES (NEW.id, NEW.note)";
    let by_alias = "INSERT INTO journal (sale, note) SELECT NEW.id, b.name FROM buyers b";
    let in_part = "INSERT INTO logs_2026 (yr, id, note) VALUES (2026, NEW.id, 'new')";
    for (does, table, change, is_refused) in [
        (copied, "rows", drop("note"), true),
        (copied, "rows", more(), true),
        (copied, "history", drop("note"), true),
        (by_table, "rows", drop("note"), true),
        (by_table, "rows", more(), true),
        (by_parts, "rows", more(), false),
        (by_parts, "history", drop("note"), true),
        // (the two values of the INSERT go into the columns before it)
        (by_parts, "history", drop("city"), false),
        (by_parts, "history", more(), false),
        (by_alias, "journal", drop("name"), false),
        (by_alias, "buyers", drop("name"), true),
        (by_alias, "journal", SchemaChange::DropTable, true),
        (by_alias, "history", SchemaChange::DropTable, false),
        (in_part, "archive", drop("note"), true),
        (in_part, "archive", drop("free"), false),
        (in_part, "archive", SchemaChange::DropTable, true),
        // (a partition keeps its name)
        (
            in_part,
            "archive",
            SchemaChange::RenameTable {
                new_name: "older".to_string(),
            },
            false,
        ),
    ] {
        let driver = test_schema(
            "t_trigger_rows",
            &format!(
                "CREATE TABLE rows (id integer, note text, city text); CREATE TABLE history (id integer, note text, city text); \
                 CREATE TABLE buyers (id integer, name text); INSERT INTO buyers VALUES (7, 'Ada'); \
                 CREATE TABLE journal (sale integer, name text, note text); \
                 CREATE TABLE archive (yr integer, id integer, note text, free text) PARTITION BY LIST (yr); \
                 CREATE TABLE logs_2026 PARTITION OF archive FOR VALUES IN (2026); \
                 CREATE FUNCTION does() RETURNS trigger LANGUAGE plpgsql SET search_path = t_trigger_rows AS \
                    $$ BEGIN {does}; RETURN NULL; END $$; \
                 CREATE TRIGGER noted AFTER INSERT ON rows FOR EACH ROW EXECUTE FUNCTION does()"
            ),
        )
        .await;
        let done = driver.change_schema("t_trigger_rows", table, &change).await;
        assert_eq!(done.is_err(), is_refused, "{does}, {table}: {done:?}");
        let add = "INSERT INTO rows (id, city) VALUES (1, 'Izmir')";
        let run = driver.run_query("t_trigger_rows", add, false).await;
        assert_eq!(run.unwrap().error, None, "{does}, {table}, {change:?}");
        driver.close().await;
    }
}

/// A table that inherits a column and has it of its own too keeps it, and its keys, when the column of the parent goes
#[tokio::test]
async fn a_column_of_a_child_keeps_its_key_when_the_one_of_the_parent_goes() {
    let driver = test_schema(
        "t_inherits",
        "CREATE TABLE master (id integer, city text); CREATE TABLE other (city text); \
         CREATE TABLE own (city text, UNIQUE (id, city)) INHERITS (master); \
         CREATE TABLE of_two (UNIQUE (id, city)) INHERITS (master, other); \
         CREATE TABLE only_his () INHERITS (master); \
         INSERT INTO own VALUES (1, 'Izmir')",
    )
    .await;
    let drop = SchemaChange::DropColumn {
        name: "city".to_string(),
    };
    let sql = "CREATE UNIQUE INDEX of_his ON only_his (id, city)";
    let run = driver.run_query("t_inherits", sql, false).await.unwrap();
    assert_eq!(run.error, None);
    let refused = driver.change_schema("t_inherits", "master", &drop).await;
    let error = refused.unwrap_err();
    assert!(
        error.contains("of_his") && !error.contains("own") && !error.contains("of_two"),
        "{error}"
    );
    let sql = "DROP INDEX of_his";
    let run = driver.run_query("t_inherits", sql, false).await.unwrap();
    assert_eq!(run.error, None);
    let done = driver.change_schema("t_inherits", "master", &drop).await;
    assert_eq!(done, Ok(()));
    let again = "INSERT INTO own (id, city) VALUES (1, 'Izmir')";
    let run = driver.run_query("t_inherits", again, false).await.unwrap();
    assert!(run.error.unwrap().contains("own_id_city_key"));
    driver.close().await;
}

/// The function of a trigger reads a column of its row by its name: PostgreSQL gives the column a new name without a word,
/// and every row added after it fails
#[tokio::test]
async fn a_column_the_function_of_a_trigger_reads_keeps_its_name() {
    let driver = test_schema(
        "t_trigger_column",
        "CREATE TABLE goods (id integer PRIMARY KEY, code text, free text); \
         CREATE FUNCTION upper_code() RETURNS trigger LANGUAGE plpgsql AS \
            $$ BEGIN NEW.code := upper(NEW.\"code\"); RETURN NEW; END $$; \
         CREATE TRIGGER make_upper BEFORE INSERT ON goods FOR EACH ROW EXECUTE FUNCTION upper_code()",
    )
    .await;
    let drop = async |name: &str| {
        let change = SchemaChange::DropColumn {
            name: name.to_string(),
        };
        driver
            .change_schema("t_trigger_column", "goods", &change)
            .await
    };
    let error = drop("code").await.unwrap_err();
    assert!(error.contains("make_upper"), "{error}");
    assert_eq!(drop("free").await, Ok(()));
    let add = "INSERT INTO goods VALUES (1, 'a')";
    let run = driver
        .run_query("t_trigger_column", add, false)
        .await
        .unwrap();
    assert_eq!(run.error, None);
    driver.close().await;
}

/// A type of the person over numeric is compared as a number (its own name is no type the driver knows)
#[tokio::test]
async fn a_condition_on_a_domain_compares_its_values_not_their_texts() {
    let driver = test_schema(
        "t_domain_filter",
        "CREATE DOMAIN money_amt AS numeric(8,2); CREATE DOMAIN moment AS timestamp; \
         CREATE TABLE sums (id integer PRIMARY KEY, plain numeric(8,2), amount money_amt, made moment); \
         INSERT INTO sums VALUES (1, 2, 2, '2026-12-10 09:00'), (2, 10, 10, '2026-12-11 14:00'), \
                                 (3, 100, 100, '2026-12-12 00:00')",
    )
    .await;
    let page = driver
        .table_page(&request("t_domain_filter", "sums", ""))
        .await
        .unwrap();
    let columns: Vec<FilterColumn> = page
        .info
        .columns
        .iter()
        .map(|column| FilterColumn {
            name: column.name.clone(),
            kind: column.kind.clone(),
            type_name: column.type_name.clone(),
            base_type: column.base_type.clone(),
        })
        .collect();
    for (ask, values, expected) in [
        (FilterAsk::Greater, vec!["9"], 2),
        (FilterAsk::Less, vec!["9"], 1),
        (FilterAsk::Between, vec!["3", "99.5"], 1),
        (FilterAsk::Equals, vec!["10"], 1),
        (FilterAsk::InList, vec!["2.00", "10.00"], 2),
    ] {
        for column in ["plain", "amount"] {
            let row = FilterRow {
                column: column.to_string(),
                ask,
                values: values.iter().map(|value| value.to_string()).collect(),
                ..Default::default()
            };
            let written = driver.filter_text(&columns, std::slice::from_ref(&row));
            let found = driver
                .table_page(&request("t_domain_filter", "sums", &written.filter))
                .await
                .unwrap();
            assert_eq!(found.rows.len(), expected, "{written:?}");
            assert_eq!(driver.filter_rows(&columns, &written.filter), [row]);
        }
    }
    let days = FilterRow {
        column: "made".to_string(),
        ask: FilterAsk::Between,
        values: vec!["2026-12-10".to_string(), "2026-12-11".to_string()],
        ..Default::default()
    };
    let written = driver.filter_text(&columns, &[days]);
    let found = driver
        .table_page(&request("t_domain_filter", "sums", &written.filter))
        .await
        .unwrap();
    assert_eq!(found.rows.len(), 2, "{written:?}");
    driver.close().await;
}

#[tokio::test]
async fn a_change_of_every_row_is_asked_first() {
    let driver = test_schema(
        "t_every",
        "CREATE TABLE big (id integer PRIMARY KEY, n integer, code text); CREATE INDEX big_code ON big (code); \
         INSERT INTO big SELECT g, g, 'c' || g FROM generate_series(1, 2000) g",
    )
    .await;
    let schema = "t_every";
    let asked = driver
        .run_query(schema, "UPDATE big SET n = 0", false)
        .await
        .unwrap();
    assert!(asked.every_row);
    assert!(asked.results.is_empty());
    let asked = driver
        .run_query(schema, "DELETE FROM big WHERE n > 5", false)
        .await
        .unwrap();
    assert!(asked.every_row);
    // a comment before the statement hides nothing, also with no space after its --
    let commented = driver
        .run_query(schema, "--all of them\nDELETE FROM big", false)
        .await
        .unwrap();
    assert!(commented.every_row, "{commented:?}");
    // a comment in another one, and EXPLAIN ANALYZE (it runs the statement it plans), hide nothing either
    for hidden in [
        "/* a /* b; */ c */ DELETE FROM big",
        ";;DELETE FROM big;",
        "EXPLAIN ANALYZE DELETE FROM big",
        "explain (buffers, analyze) update big set n = 0",
    ] {
        let asked = driver.run_query(schema, hidden, false).await.unwrap();
        assert!(asked.every_row, "{hidden}: {asked:?}");
    }
    assert_eq!(
        first_value(driver.as_ref(), schema, "SELECT count(*) FROM big").await,
        text("2000")
    );
    let with = driver
        .run_query(
            schema,
            "WITH gone AS (DELETE FROM big WHERE n = 3 RETURNING id) SELECT count(*) FROM gone",
            false,
        )
        .await
        .unwrap();
    assert!(with.every_row);
    let by_key = driver
        .run_query(schema, "UPDATE big SET n = 0 WHERE id = 5", false)
        .await
        .unwrap();
    assert_eq!(by_key.error, None);
    assert_eq!(by_key.results[0].affected_rows, 1);
    let by_index = driver
        .run_query(schema, "DELETE FROM big WHERE code = 'c7'", false)
        .await
        .unwrap();
    assert_eq!(by_index.error, None);
    assert_eq!(by_index.results[0].affected_rows, 1);
    let in_two = driver
        .run_query(schema, "SELECT 1; UPDATE big SET n = 1", false)
        .await
        .unwrap();
    assert!(!in_two.every_row);
    assert!(in_two.error.unwrap().contains("whole table"));
    // in the open transaction of a session: the question leaves the transaction as it was
    let begun = driver
        .run_in_session(
            "tab",
            schema,
            "BEGIN; INSERT INTO big VALUES (5000, 1, 'new')",
            false,
        )
        .await
        .unwrap();
    assert!(begun.in_transaction);
    let asked = driver
        .run_in_session("tab", schema, "UPDATE big SET n = 2", false)
        .await
        .unwrap();
    assert!(asked.every_row && asked.in_transaction);
    let seen = driver
        .run_in_session(
            "tab",
            schema,
            "SELECT count(*) FROM big WHERE id = 5000",
            false,
        )
        .await
        .unwrap();
    assert_eq!(seen.error, None);
    assert_eq!(seen.results[0].rows[0][0], text("1"));
    let by_key = driver
        .run_in_session("tab", schema, "UPDATE big SET n = 2 WHERE id = 5000", false)
        .await
        .unwrap();
    assert_eq!(by_key.results[0].affected_rows, 1);
    let rolled = driver
        .run_in_session("tab", schema, "ROLLBACK", false)
        .await
        .unwrap();
    assert!(!rolled.in_transaction);
    let allowed = driver
        .run_query(schema, "UPDATE big SET n = 1", true)
        .await
        .unwrap();
    assert_eq!(allowed.error, None);
    assert_eq!(allowed.results[0].affected_rows, 1999);
    assert_eq!(
        first_value(
            driver.as_ref(),
            schema,
            "SELECT count(*) FROM big WHERE n = 1"
        )
        .await,
        text("1999")
    );
}

#[tokio::test]
async fn a_run_reads_each_statement_and_takes_back_an_open_transaction() {
    let driver = test_schema(
        "t_run",
        "CREATE TABLE notes (id serial PRIMARY KEY, body text)",
    )
    .await;
    let schema = "t_run";
    let run = driver
        .run_query(
            schema,
            "INSERT INTO notes (body) VALUES ('a;b'), ($$it's$$); \
             SELECT id, body, 1.50::numeric AS price, now()::date AS today, '\\x0102'::bytea AS bytes FROM notes \
             ORDER BY id; \
             DO $$ BEGIN RAISE NOTICE 'hello %', 7; END $$",
            false,
        )
        .await
        .unwrap();
    assert_eq!(run.error, None);
    assert_eq!(run.results.len(), 3);
    assert_eq!(run.results[0].affected_rows, 2);
    assert!(!run.results[0].has_rows);
    let select = &run.results[1];
    assert!(select.has_rows);
    assert_eq!(select.row_count, 2);
    let kinds: Vec<&str> = select
        .columns
        .iter()
        .map(|column| column.kind.as_str())
        .collect();
    assert_eq!(kinds, vec!["number", "text", "number", "date", "binary"]);
    assert_eq!(select.rows[1][1], text("it's"));
    assert_eq!(
        select.rows[0][4],
        CellValue::Binary {
            binary: 2,
            hex: "0102".to_string()
        }
    );
    assert_eq!(run.warnings, vec!["NOTICE: hello 7"]);

    let open_one = driver
        .run_query(
            schema,
            "BEGIN; INSERT INTO notes (body) VALUES ('kept?')",
            false,
        )
        .await
        .unwrap();
    assert_eq!(open_one.error, None);
    assert!(open_one.notice.unwrap().contains("took it back"));
    assert_eq!(
        first_value(driver.as_ref(), schema, "SELECT count(*) FROM notes").await,
        text("2")
    );

    let failed = driver
        .run_query(schema, "SELECT 1; SELECT 1/0; SELECT 3", false)
        .await
        .unwrap();
    assert_eq!(failed.results.len(), 1);
    assert!(failed.error.unwrap().contains("22012"));

    let many = driver
        .run_query(schema, "SELECT g FROM generate_series(1, 2500) g", false)
        .await
        .unwrap();
    assert_eq!(many.results[0].rows.len(), 1000);
    assert_eq!(many.results[0].row_count, 2500);
}

#[tokio::test]
async fn a_session_keeps_its_transaction_until_it_ends() {
    let driver = test_schema(
        "t_session",
        "CREATE TABLE notes (id integer PRIMARY KEY, body text)",
    )
    .await;
    let schema = "t_session";
    let begun = driver
        .run_in_session(
            "tab-1",
            schema,
            "BEGIN; INSERT INTO notes VALUES (1, 'one')",
            false,
        )
        .await
        .unwrap();
    assert!(begun.in_transaction);
    assert_eq!(
        first_value(driver.as_ref(), schema, "SELECT count(*) FROM notes").await,
        text("0")
    );
    let failed = driver
        .run_in_session(
            "tab-1",
            schema,
            "INSERT INTO notes VALUES (1, 'again')",
            false,
        )
        .await
        .unwrap();
    assert!(failed.error.unwrap().contains("23505"));
    assert!(failed.in_transaction);
    let rolled = driver
        .run_in_session("tab-1", schema, "ROLLBACK", false)
        .await
        .unwrap();
    assert!(!rolled.in_transaction);
    let committed = driver
        .run_in_session(
            "tab-1",
            schema,
            "BEGIN; INSERT INTO notes VALUES (2, 'two'); COMMIT",
            false,
        )
        .await
        .unwrap();
    assert!(!committed.in_transaction);
    assert_eq!(
        first_value(driver.as_ref(), schema, "SELECT count(*) FROM notes").await,
        text("1")
    );
    let temporary = driver
        .run_in_session(
            "tab-2",
            schema,
            "CREATE TEMPORARY TABLE scratch (n int); INSERT INTO scratch VALUES (5)",
            false,
        )
        .await
        .unwrap();
    assert_eq!(temporary.error, None);
    let read = driver
        .run_in_session("tab-2", schema, "SELECT n FROM scratch", false)
        .await
        .unwrap();
    assert_eq!(read.results[0].rows[0][0], text("5"));
    let left = driver
        .run_in_session(
            "tab-1",
            schema,
            "BEGIN; INSERT INTO notes VALUES (3, 'three')",
            false,
        )
        .await
        .unwrap();
    assert!(left.in_transaction);
    driver.close_session("tab-1").await;
    assert_eq!(
        first_value(driver.as_ref(), schema, "SELECT count(*) FROM notes").await,
        text("1")
    );
}

#[tokio::test]
async fn a_commit_the_server_turns_into_a_rollback_is_said() {
    let schema = "t_failed_commit";
    let driver = test_schema(
        schema,
        "CREATE TABLE notes (id integer PRIMARY KEY, body text)",
    )
    .await;
    let driver = driver.as_ref();
    let run_in = |sql: &'static str| async move {
        driver
            .run_in_session("tab-1", schema, sql, false)
            .await
            .unwrap()
    };
    for commit in ["COMMIT", "-- the end\nend transaction"] {
        let failed = run_in(
            "BEGIN; INSERT INTO notes VALUES (1, 'one'); INSERT INTO notes VALUES (1, 'again')",
        )
        .await;
        assert!(failed.error.unwrap().contains("23505"));
        let ended = run_in(commit).await;
        assert!(!ended.in_transaction);
        assert_eq!(ended.error, None);
        let notice = ended.notice.expect("the COMMIT that saved nothing is said");
        assert!(notice.contains("rolled the transaction back"), "{notice}");
    }
    let left = first_value(driver, schema, "SELECT count(*) FROM notes").await;
    assert_eq!(left, text("0"));
    // the statements after it counted on its changes: they do not run
    run_in("CREATE TABLE old_notes (id integer); INSERT INTO old_notes VALUES (1)").await;
    run_in("BEGIN; INSERT INTO notes SELECT id FROM old_notes; SELECT missing").await;
    let ended = run_in("COMMIT; DELETE FROM old_notes WHERE id = 1").await;
    assert_eq!((ended.results.len(), ended.in_transaction), (1, false));
    let notice = ended.notice.unwrap();
    assert!(notice.contains("after it did not run"), "{notice}");
    let old = first_value(driver, schema, "SELECT count(*) FROM old_notes").await;
    assert_eq!(
        old,
        text("1"),
        "the rows that were not copied are still there"
    );
    // a COMMIT that saves says nothing, also after an error taken back to a savepoint
    run_in("BEGIN; INSERT INTO notes VALUES (1, 'one'); SAVEPOINT s").await;
    let failed = run_in("INSERT INTO notes VALUES (1, 'again')").await;
    assert!(failed.error.is_some());
    let saved = run_in("ROLLBACK TO s; COMMIT").await;
    assert_eq!((saved.error, saved.notice), (None, None));
    let kept = first_value(driver, schema, "SELECT count(*) FROM notes").await;
    assert_eq!(kept, text("1"));
}

#[tokio::test]
async fn stop_ends_a_long_query() {
    let driver: Arc<dyn Driver> = Arc::from(open("shop").await);
    let running = {
        let driver = driver.clone();
        tokio::spawn(async move {
            driver
                .run_in_session("slow", "public", "SELECT pg_sleep(30)", false)
                .await
        })
    };
    let mut stopped = false;
    for _ in 0..50 {
        tokio::time::sleep(Duration::from_millis(100)).await;
        if driver.cancel_query("slow").await.unwrap() {
            stopped = true;
            break;
        }
    }
    assert!(stopped);
    let run = tokio::time::timeout(Duration::from_secs(5), running)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    // (on a slow computer the Stop comes before the statement goes to the server)
    let error = run.error.unwrap();
    assert!(
        error.contains("57014") || error.contains("stopped"),
        "{error}"
    );
    assert!(!driver.cancel_query("slow").await.unwrap());
}

/// A Stop may come at any moment of a run: between two statements of the app (the plan, the mode of the session) nothing
/// runs on the server, and a cancel that comes there is lost
#[tokio::test]
async fn a_stop_at_any_moment_ends_the_query() {
    let driver: Arc<dyn Driver> = Arc::from(open("shop").await);
    for step in 0..40u64 {
        let running = driver.clone();
        let query = tokio::spawn(async move {
            let sql = "SELECT pg_sleep(3)";
            running.run_in_session("early", "public", sql, false).await
        });
        let started = Instant::now();
        while !driver.cancel_query("early").await.unwrap() {
            tokio::time::sleep(Duration::from_micros(50 * step)).await;
        }
        let run = query.await.unwrap().unwrap();
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "step {step}: it ran {:?}: {:?}",
            started.elapsed(),
            run.error
        );
    }
    driver.close().await;
}

#[tokio::test]
async fn a_stop_while_the_table_is_locked_changes_nothing() {
    let schema = "t_stop_locked";
    let driver: Arc<dyn Driver> = Arc::from(
        test_schema(
            schema,
            "CREATE TABLE waits (id int PRIMARY KEY, n int); INSERT INTO waits VALUES (1, 10)",
        )
        .await,
    );
    let locked = driver
        .run_in_session(
            "holder",
            schema,
            "BEGIN; ALTER TABLE waits ADD COLUMN note text",
            false,
        )
        .await
        .unwrap();
    assert!(locked.in_transaction, "{:?}", locked.error);
    let running = {
        let driver = driver.clone();
        tokio::spawn(async move {
            driver
                .run_in_session(
                    "waiter",
                    schema,
                    "UPDATE waits SET n = 20 WHERE id = 1",
                    false,
                )
                .await
        })
    };
    let waiting = format!(
        "SELECT count(*) FROM pg_stat_activity WHERE wait_event_type = 'Lock' AND query LIKE '%{}%'",
        "UPDATE waits"
    );
    let mut is_waiting = false;
    for _ in 0..50 {
        tokio::time::sleep(Duration::from_millis(100)).await;
        if first_value(driver.as_ref(), schema, &waiting).await == text("1") {
            is_waiting = true;
            break;
        }
    }
    assert!(is_waiting, "the statement waits for the lock");
    let stopped = driver.cancel_query("waiter").await.unwrap();
    driver
        .run_in_session("holder", schema, "ROLLBACK", false)
        .await
        .unwrap();
    let run = tokio::time::timeout(Duration::from_secs(5), running)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(
        first_value(driver.as_ref(), schema, "SELECT n FROM waits").await,
        text("10"),
        "the statement ran after its Stop"
    );
    assert!(stopped);
    assert!(run.error.unwrap().contains("stopped"));
    // the session of the tab goes on
    let after = driver
        .run_in_session(
            "waiter",
            schema,
            "UPDATE waits SET n = 30 WHERE id = 1",
            false,
        )
        .await
        .unwrap();
    assert_eq!(after.error, None);
    assert!(!after.in_transaction);
}

#[tokio::test]
async fn the_conditions_of_the_window_find_their_rows() {
    let driver = test_schema("t_conditions", &conditions::make_sql("TIMESTAMP")).await;
    conditions::check(driver.as_ref(), "t_conditions").await;
}

#[tokio::test]
async fn stop_ends_a_long_list_of_values() {
    let driver: Arc<dyn Driver> = Arc::from(
        test_schema(
            "t_stop_values",
            "CREATE VIEW endless AS SELECT g AS i FROM generate_series(1, 2000000000) g",
        )
        .await,
    );
    let reading = driver.clone();
    let values = tokio::spawn(async move {
        let request = ozden_db_core::ValuesRequest {
            database: "t_stop_values".to_string(),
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
        tokio::time::sleep(Duration::from_millis(100)).await;
        if driver.cancel_query("values-1").await.unwrap() {
            stopped = true;
            break;
        }
    }
    assert!(stopped);
    let values = tokio::time::timeout(Duration::from_secs(5), values)
        .await
        .unwrap()
        .unwrap();
    assert!(values.unwrap_err().contains("57014"));
}

#[tokio::test]
async fn stop_ends_a_long_page() {
    // its first rows come at once, the count of its rows takes long
    let driver: Arc<dyn Driver> = Arc::from(
        test_schema(
            "t_stop_page",
            "CREATE VIEW endless AS SELECT g AS i FROM generate_series(1, 2000000000) g",
        )
        .await,
    );
    let reading = driver.clone();
    let page = tokio::spawn(async move {
        let request = PageRequest {
            cancel_key: "page-1".to_string(),
            ..request("t_stop_page", "endless", "")
        };
        reading.table_page(&request).await
    });
    let mut stopped = false;
    for _ in 0..50 {
        tokio::time::sleep(Duration::from_millis(100)).await;
        if driver.cancel_query("page-1").await.unwrap() {
            stopped = true;
            break;
        }
    }
    assert!(stopped);
    let page = tokio::time::timeout(Duration::from_secs(5), page)
        .await
        .unwrap()
        .unwrap();
    assert!(page.unwrap_err().contains("57014"));
    assert!(!driver.cancel_query("page-1").await.unwrap());
}

#[tokio::test]
async fn the_keys_of_a_schema_and_the_select_of_a_page() {
    let driver = open("shop").await;
    let names = |keys: Vec<ozden_db_core::ForeignKey>| -> Vec<String> {
        keys.iter()
            .map(|key| format!("{}.{} {}", key.database, key.table, key.name))
            .collect()
    };
    assert_eq!(
        names(driver.database_foreign_keys("public").await.unwrap()),
        vec![
            "public.order_items items_order",
            "public.order_items items_product",
            "public.orders orders_customer"
        ]
    );
    let billing = driver.database_foreign_keys("billing").await.unwrap();
    assert_eq!(billing.len(), 1);
    assert_eq!(
        (
            billing[0].referenced_database.as_str(),
            billing[0].referenced_table.as_str()
        ),
        ("public", "customers")
    );

    let mut page = request("public", "customers", "city = 'İzmir'");
    page.order_by = "name".to_string();
    page.descending = true;
    page.offset = 100;
    assert_eq!(
        driver.page_sql(&page).await.unwrap(),
        "SELECT *\nFROM \"public\".\"customers\"\nWHERE city = 'İzmir'\nORDER BY \"name\" DESC, \"id\" DESC\nLIMIT 100 OFFSET 100;"
    );
    page.filter = "true; DROP TABLE customers".to_string();
    assert!(driver.page_sql(&page).await.is_err());
}

#[tokio::test]
async fn the_structure_shows_the_keys_the_indexes_and_the_links() {
    let driver = open("shop").await;
    let structure = driver.table_structure("public", "customers").await.unwrap();
    assert_eq!(structure.kind, "table");
    let id = &structure.columns[0];
    assert!(id.is_key);
    assert!(id.extra.starts_with("identity"));
    assert!(id.definition.as_ref().unwrap().is_auto);
    let active = &structure.columns[5];
    assert_eq!(active.default_value.as_deref(), Some("true"));
    assert_eq!(
        active.definition.as_ref().unwrap().default,
        ColumnDefault::Text("true".to_string())
    );
    let index_names: Vec<&str> = structure
        .indexes
        .iter()
        .map(|index| index.name.as_str())
        .collect();
    assert_eq!(index_names, vec!["PRIMARY", "customers_city"]);
    assert_eq!(structure.indexes[1].index_type, "BTREE");
    assert!(structure.create_sql.starts_with("CREATE TABLE \"public\".\"customers\" (\n    \"id\" integer GENERATED BY DEFAULT AS IDENTITY NOT NULL,"), "{}", structure.create_sql);
    assert!(structure
        .create_sql
        .contains("CREATE INDEX customers_city ON public.customers USING btree (city);"));
    assert!(structure
        .create_sql
        .contains("CONSTRAINT \"customers_pkey\" PRIMARY KEY (id)"));
    let pointing: Vec<String> = structure
        .referenced_by
        .iter()
        .map(|key| format!("{}.{} {}", key.database, key.table, key.on_delete))
        .collect();
    assert_eq!(
        pointing,
        vec!["billing.invoices CASCADE", "public.orders NO ACTION"]
    );

    let items = driver
        .table_structure("public", "order_items")
        .await
        .unwrap();
    assert_eq!(items.indexes[0].columns, vec!["order_id", "product_id"]);
    let own: Vec<String> = items
        .foreign_keys
        .iter()
        .map(|key| {
            format!(
                "{} {:?} {}.{} {:?}",
                key.name,
                key.columns,
                key.referenced_database,
                key.referenced_table,
                key.referenced_columns
            )
        })
        .collect();
    assert_eq!(
        own,
        vec![
            "items_order [\"order_id\"] public.orders [\"id\"]",
            "items_product [\"product_id\"] public.products [\"id\"]"
        ]
    );
    assert!(items.create_sql.contains("CHECK (quantity > 0)"));

    let orders = driver.table_structure("public", "orders").await.unwrap();
    let status = orders
        .columns
        .iter()
        .find(|column| column.name == "status")
        .unwrap();
    assert_eq!(status.type_name, "order_status");
    assert_eq!(
        status.definition.as_ref().unwrap().default,
        ColumnDefault::Text("new".to_string())
    );

    let invoices = driver.table_structure("billing", "invoices").await.unwrap();
    let issued = &invoices.columns[2];
    assert_eq!(
        issued.definition.as_ref().unwrap().default,
        ColumnDefault::Expression("CURRENT_TIMESTAMP".to_string())
    );
    assert_eq!(invoices.columns[3].comment, "With the tax");
    assert!(invoices
        .create_sql
        .contains("COMMENT ON COLUMN \"billing\".\"invoices\".\"total\" IS 'With the tax';"));

    let view = driver
        .table_structure("public", "recent_orders")
        .await
        .unwrap();
    assert_eq!(view.kind, "view");
    assert!(view
        .create_sql
        .starts_with("CREATE VIEW \"public\".\"recent_orders\" AS\n"));
    assert!(view
        .columns
        .iter()
        .all(|column| column.definition.is_none()));

    let filter = driver
        .row_filter(&["customer_id".to_string()], &[text("12")])
        .unwrap();
    assert_eq!(filter, "\"customer_id\" = '12'");
    let count = first_value(
        driver.as_ref(),
        "public",
        "SELECT count(*) FROM orders WHERE customer_id = 12",
    )
    .await;
    assert_eq!(
        text(
            &rows(driver.as_ref(), "public", "orders", &filter)
                .await
                .len()
                .to_string()
        ),
        count
    );
    let back = driver
        .row_filter(&["id".to_string()], &[text("12")])
        .unwrap();
    assert_eq!(
        rows(driver.as_ref(), "public", "customers", &back)
            .await
            .len(),
        1
    );
}

fn column(name: &str, type_name: &str) -> ColumnDefinition {
    ColumnDefinition {
        name: name.to_string(),
        type_name: type_name.to_string(),
        is_nullable: true,
        default: ColumnDefault::None,
        is_auto: false,
        on_update: String::new(),
        comment: String::new(),
        charset: String::new(),
        collation: String::new(),
    }
}

#[tokio::test]
async fn the_structure_changes_in_one_transaction() {
    let driver = test_schema(
        "t_schema",
        "CREATE TABLE items (id integer PRIMARY KEY, code integer NOT NULL, title varchar(80), price numeric(8,2), \
         CONSTRAINT items_title UNIQUE (title)); \
         INSERT INTO items VALUES (1, 10, 'a long title', 1.25), (2, 20, 'b', 2.00)",
    )
    .await;
    let schema = "t_schema";
    let run = |change: SchemaChange| {
        let driver = &driver;
        async move { driver.change_schema(schema, "items", &change).await }
    };

    let mut note = column("note", "text");
    note.default = ColumnDefault::Text("it's \\ new".to_string());
    note.comment = "A note".to_string();
    let add = SchemaChange::AddColumn {
        column: note.clone(),
        after: None,
    };
    assert_eq!(
        driver.schema_sql(schema, "items", &add).await.unwrap(),
        "ALTER TABLE \"t_schema\".\"items\" ADD COLUMN \"note\" text DEFAULT E'it''s \\\\ new';\n\
         COMMENT ON COLUMN \"t_schema\".\"items\".\"note\" IS 'A note';"
    );
    assert_eq!(run(add).await, Ok(()));
    let first = &rows(driver.as_ref(), schema, "items", "id = 1").await[0];
    assert_eq!(first[4], text("it's \\ new"));
    let structure = driver.table_structure(schema, "items").await.unwrap();
    assert_eq!(structure.columns[4].definition.as_ref().unwrap(), &note);

    // a new type that would cut a value is stopped, and nothing of the change stays
    let mut short = column("title", "varchar(5)");
    short.is_nullable = false;
    let cut = run(SchemaChange::ChangeColumn {
        name: "title".to_string(),
        column: short,
    })
    .await;
    let error = cut.err().unwrap();
    assert!(
        error.contains("would change (1 of them, Ex: \"a long title\")"),
        "{error}"
    );
    let title = &driver
        .table_structure(schema, "items")
        .await
        .unwrap()
        .columns[2];
    assert_eq!(title.type_name, "character varying(80)");
    assert!(title.is_nullable);
    let rounded = run(SchemaChange::ChangeColumn {
        name: "price".to_string(),
        column: column("price", "integer"),
    })
    .await;
    assert!(rounded.err().unwrap().contains("would change (1 of them"));
    let not_a_number = run(SchemaChange::ChangeColumn {
        name: "title".to_string(),
        column: column("title", "integer"),
    })
    .await;
    assert!(not_a_number
        .err()
        .unwrap()
        .contains("can not become integer"));

    // a type that keeps every value, a new name and NULL
    let mut wide = column("label", "text");
    wide.is_nullable = false;
    wide.comment = "The label".to_string();
    assert_eq!(
        run(SchemaChange::ChangeColumn {
            name: "title".to_string(),
            column: wide.clone()
        })
        .await,
        Ok(())
    );
    let label = &driver
        .table_structure(schema, "items")
        .await
        .unwrap()
        .columns[2];
    assert_eq!(label.definition.as_ref().unwrap(), &wide);
    assert_eq!(
        run(SchemaChange::ChangeColumn {
            name: "price".to_string(),
            column: column("price", "numeric(10,3)")
        })
        .await,
        Ok(())
    );
    assert_eq!(
        rows(driver.as_ref(), schema, "items", "id = 1").await[0][3],
        text("1.250")
    );

    // auto increment on a column with rows: the next number is after the greatest one
    let mut auto = column("code", "integer");
    auto.is_nullable = false;
    auto.is_auto = true;
    assert_eq!(
        run(SchemaChange::ChangeColumn {
            name: "code".to_string(),
            column: auto
        })
        .await,
        Ok(())
    );
    let inserted = driver
        .save_changes(
            schema,
            "items",
            &TableEdits {
                inserts: vec![vec![edit("id", Some("3")), edit("label", Some("c"))]],
                ..TableEdits::default()
            },
        )
        .await;
    assert_eq!(inserted, Ok(1));
    assert_eq!(
        rows(driver.as_ref(), schema, "items", "id = 3").await[0][1],
        text("21")
    );

    // the indexes: a unique constraint is dropped as a constraint, the primary key is not dropped here
    let index = SchemaChange::AddIndex {
        name: String::new(),
        columns: vec!["note".to_string(), "price".to_string()],
        is_unique: false,
    };
    assert_eq!(run(index).await, Ok(()));
    let names: Vec<String> = driver
        .table_structure(schema, "items")
        .await
        .unwrap()
        .indexes
        .iter()
        .map(|index| index.name.clone())
        .collect();
    assert_eq!(
        names,
        vec!["PRIMARY", "items_note_price_idx", "items_title"]
    );
    let drop_unique = SchemaChange::DropIndex {
        name: "items_title".to_string(),
    };
    assert_eq!(
        driver
            .schema_sql(schema, "items", &drop_unique)
            .await
            .unwrap(),
        "ALTER TABLE \"t_schema\".\"items\" DROP CONSTRAINT \"items_title\";"
    );
    assert_eq!(run(drop_unique).await, Ok(()));
    assert_eq!(
        run(SchemaChange::DropIndex {
            name: "items_note_price_idx".to_string()
        })
        .await,
        Ok(())
    );
    assert!(run(SchemaChange::DropIndex {
        name: "PRIMARY".to_string()
    })
    .await
    .is_err());
    assert!(run(SchemaChange::DropIndex {
        name: "items_pkey".to_string()
    })
    .await
    .is_err());
    assert!(run(SchemaChange::AddColumn {
        column: column("x", "text"),
        after: Some(String::new())
    })
    .await
    .is_err());
    assert!(run(SchemaChange::AddColumn {
        column: column("x", "text); DROP TABLE items; --"),
        after: None
    })
    .await
    .is_err());

    assert_eq!(
        run(SchemaChange::DropColumn {
            name: "note".to_string()
        })
        .await,
        Ok(())
    );
    let mut title = column("title", "varchar(40)");
    title.is_nullable = false;
    title.comment = "The title".to_string();
    let create = SchemaChange::CreateTable {
        columns: vec![title, note.clone()],
    };
    assert_eq!(
        driver.schema_sql(schema, "made", &create).await.unwrap(),
        "CREATE TABLE \"t_schema\".\"made\" (\"id\" integer GENERATED BY DEFAULT AS IDENTITY PRIMARY KEY, \
         \"title\" varchar(40) NOT NULL, \"note\" text DEFAULT E'it''s \\\\ new');\n\
         COMMENT ON COLUMN \"t_schema\".\"made\".\"title\" IS 'The title';\n\
         COMMENT ON COLUMN \"t_schema\".\"made\".\"note\" IS 'A note';"
    );
    assert!(driver
        .schema_sql(
            schema,
            "made",
            &SchemaChange::CreateTable {
                columns: vec![column("ID", "int")]
            }
        )
        .await
        .is_err());
    assert_eq!(driver.change_schema(schema, "made", &create).await, Ok(()));
    let made = driver.table_info(schema, "made").await.unwrap();
    assert_eq!(made.key, vec!["id"]);
    assert!(made.columns[0].is_auto);
    let structure = driver.table_structure(schema, "made").await.unwrap();
    assert_eq!(structure.columns[2].definition.as_ref().unwrap(), &note);
    assert_eq!(
        driver
            .change_schema(
                schema,
                "made",
                &SchemaChange::RenameTable {
                    new_name: "kept".to_string()
                }
            )
            .await,
        Ok(())
    );
    assert_eq!(
        driver
            .change_schema(schema, "kept", &SchemaChange::DropTable)
            .await,
        Ok(())
    );
    let tables = driver.children(&[schema.to_string()]).await.unwrap();
    assert_eq!(names_of(&tables), vec!["items"]);
}

#[tokio::test]
async fn an_export_with_its_structure_makes_the_table_again() {
    let schema = "t_structure";
    let driver = test_schema(
        schema,
        "CREATE TABLE makers (id integer PRIMARY KEY, name text NOT NULL); \
         CREATE TABLE things (id integer PRIMARY KEY, maker_id integer REFERENCES makers, \
         body text DEFAULT 'x', price numeric(8,2)); CREATE INDEX things_by_maker ON things (maker_id); \
         INSERT INTO makers VALUES (1, 'a'); INSERT INTO things VALUES (1, 1, E'it''s\\nok', 1.50), (2, NULL, NULL, NULL); \
         CREATE VIEW cheap AS SELECT * FROM things WHERE price < 2",
    )
    .await;
    let mut file: Vec<u8> = Vec::new();
    let count = driver
        .export_table(
            &request(schema, "things", ""),
            ExportFormat::SqlWithStructure,
            &mut file,
        )
        .await
        .unwrap();
    assert_eq!(count.rows, 2);
    let sql = String::from_utf8(file).unwrap();
    let create = sql.find("CREATE TABLE").expect("the CREATE TABLE");
    assert!(sql.find("SET client_encoding").unwrap() < create, "{sql}");
    assert!(create < sql.find("CREATE INDEX").unwrap(), "{sql}");
    assert!(
        sql.find("CREATE INDEX").unwrap() < sql.find("INSERT INTO").unwrap(),
        "{sql}"
    );
    assert!(
        sql.contains("-- Its foreign keys point at makers: make those tables first."),
        "{sql}"
    );
    // a view has no table to make
    let mut file: Vec<u8> = Vec::new();
    let error = driver
        .export_table(
            &request(schema, "cheap", ""),
            ExportFormat::SqlWithStructure,
            &mut file,
        )
        .await
        .unwrap_err();
    assert!(
        error.starts_with("A view has no rows of its own"),
        "{error}"
    );
    let before = rows(driver.as_ref(), schema, "things", "").await;
    let dropped = driver
        .run_query(schema, "DROP TABLE things CASCADE", true)
        .await
        .unwrap();
    assert_eq!(dropped.error, None);
    let back = driver.run_query(schema, &sql, false).await.unwrap();
    assert_eq!(back.error, None, "{sql}");
    assert_eq!(rows(driver.as_ref(), schema, "things", "").await, before);
}

/// The table made again in its schema from its SQL file with its structure, after a DROP; returns the file
async fn make_again(driver: &dyn Driver, schema: &str, table: &str) -> String {
    let mut file: Vec<u8> = Vec::new();
    driver
        .export_table(
            &request(schema, table, ""),
            ExportFormat::SqlWithStructure,
            &mut file,
        )
        .await
        .unwrap();
    let sql = String::from_utf8(file).unwrap();
    let before = rows(driver, schema, table, "").await;
    let dropped = driver
        .run_query(schema, &format!("DROP TABLE \"{table}\""), true)
        .await
        .unwrap();
    assert_eq!(dropped.error, None);
    let back = driver.run_query("", &sql, false).await.unwrap();
    assert_eq!(back.error, None, "{sql}");
    assert_eq!(rows(driver, schema, table, "").await, before, "{sql}");
    sql
}

#[tokio::test]
async fn an_sql_file_leaves_the_generated_columns_to_postgresql() {
    let schema = "t_generated";
    let driver = test_schema(
        schema,
        "CREATE TABLE areas (id integer PRIMARY KEY, x integer, y integer GENERATED ALWAYS AS (x * 2) STORED, \
         note text); INSERT INTO areas (id, x, note) VALUES (1, 5, 'a'), (2, 7, 'b')",
    )
    .await;
    let sql = make_again(driver.as_ref(), schema, "areas").await;
    assert!(
        sql.contains("(\"id\", \"x\", \"note\") VALUES\n(1, 5, 'a'),"),
        "{sql}"
    );
    let found = rows(driver.as_ref(), schema, "areas", "").await;
    assert_eq!(found[1], [text("2"), text("7"), text("14"), text("b")]);
}

// (PostgreSQL 14 and older drop it without a word: servers.yml has one)
#[tokio::test]
async fn a_column_another_one_is_computed_from_is_not_dropped() {
    let schema = "t_computed";
    let driver = test_schema(
        schema,
        "CREATE TABLE areas (id integer PRIMARY KEY, x integer, \"Two x\" integer GENERATED ALWAYS AS (x * 2) STORED, \
         note text DEFAULT 'a'); INSERT INTO areas (id, x) VALUES (1, 5)",
    )
    .await;
    let drop = |name: &str| SchemaChange::DropColumn {
        name: name.to_string(),
    };
    let refused = "The column \"x\" is used by a generated column of the table: \"Two x\". Drop that one first.";
    let shown = driver.schema_sql(schema, "areas", &drop("x")).await;
    assert_eq!(shown, Err(refused.to_string()));
    let run = driver.change_schema(schema, "areas", &drop("x")).await;
    assert_eq!(run, Err(refused.to_string()));
    for name in ["note", "Two x", "x"] {
        let run = driver.change_schema(schema, "areas", &drop(name)).await;
        assert_eq!(run, Ok(()), "{name}");
    }
    assert_eq!(
        rows(driver.as_ref(), schema, "areas", "").await,
        [[text("1")]]
    );
}

#[tokio::test]
async fn an_sql_file_brings_the_numbers_of_its_rows_back() {
    let schema = "t_numbers";
    let driver = test_schema(
        schema,
        "CREATE TABLE always (id integer GENERATED ALWAYS AS IDENTITY PRIMARY KEY, name text); \
         CREATE TABLE by_default (id bigint GENERATED BY DEFAULT AS IDENTITY PRIMARY KEY, name text); \
         CREATE TABLE \"Old 'serial\" (\"Id\" serial PRIMARY KEY, name text); \
         CREATE TABLE stepped (id integer GENERATED ALWAYS AS IDENTITY (START WITH 100 INCREMENT BY 10 MAXVALUE 900 \
         CACHE 5 CYCLE) PRIMARY KEY, name text); \
         CREATE TABLE down (id smallint GENERATED BY DEFAULT AS IDENTITY (INCREMENT BY -1) PRIMARY KEY, name text); \
         CREATE TABLE untouched (id integer GENERATED BY DEFAULT AS IDENTITY (START WITH 7) PRIMARY KEY, name text)",
    )
    .await;
    let driver = driver.as_ref();
    for table in ["always", "by_default", "\"Old 'serial\"", "down"] {
        // WHY the last row is deleted: its number was given, so the copy must not give it again
        let sql = format!(
            "INSERT INTO {table} (name) VALUES ('a'), ('b'), ('c'); DELETE FROM {table} WHERE name = 'c'"
        );
        let run = driver.run_query(schema, &sql, true).await.unwrap();
        assert_eq!(run.error, None);
    }
    let run = driver
        .run_query(schema, "INSERT INTO stepped (name) VALUES ('a')", true)
        .await
        .unwrap();
    assert_eq!(run.error, None);
    let expected = [
        ("always", "4"),
        ("by_default", "4"),
        ("Old 'serial", "4"),
        ("down", "-4"),
        ("untouched", "7"),
    ];
    for (table, next) in expected {
        let quoted = format!("\"{table}\"");
        let before = driver.table_structure(schema, table).await.unwrap();
        let sql = make_again(driver, schema, table).await;
        let after = driver.table_structure(schema, table).await.unwrap();
        assert_eq!(after.create_sql, before.create_sql, "{sql}");
        let new_row = format!("INSERT INTO {quoted} (name) VALUES ('new') RETURNING *");
        let added = driver.run_query(schema, &new_row, true).await.unwrap();
        assert_eq!(added.error, None, "{sql}");
        assert_eq!(added.results[0].rows[0][0], text(next), "{sql}");
    }
    let sql = make_again(driver, schema, "stepped").await;
    let options = first_value(
        driver,
        schema,
        "SELECT concat_ws(' ', seqstart, seqincrement, seqmin, seqmax, seqcache, seqcycle) FROM pg_sequence \
         WHERE seqrelid = pg_get_serial_sequence('stepped', 'id')::regclass",
    )
    .await;
    assert_eq!(options, text("100 10 1 900 5 t"), "{sql}");
    // the rows alone go into a table that is there: its own numbers are not touched
    let mut file: Vec<u8> = Vec::new();
    driver
        .export_table(&request(schema, "always", ""), ExportFormat::Sql, &mut file)
        .await
        .unwrap();
    let sql = String::from_utf8(file).unwrap();
    assert!(sql.contains("OVERRIDING SYSTEM VALUE VALUES"), "{sql}");
    assert!(!sql.contains("setval"), "{sql}");
    let sql = format!("TRUNCATE always; {sql}");
    let back = driver
        .run_query("", &format!("SET search_path TO {schema}; {sql}"), false)
        .await
        .unwrap();
    assert_eq!(back.error, None, "{sql}");
}

#[tokio::test]
async fn show_sql_is_what_save_runs() {
    let schema = "t_show_sql";
    let start = "DROP TABLE IF EXISTS things; \
         CREATE TABLE things (id integer PRIMARY KEY, body text, price numeric(8,2)); \
         INSERT INTO things VALUES (1, 'one', 1.50), (2, 'two', NULL)";
    let driver = test_schema(schema, start).await;
    let edits = TableEdits {
        updates: vec![RowChange {
            key: vec![Some("1".to_string())],
            values: vec![
                edit("body", Some("it's $1 ? a \\ b\nline")),
                edit("price", Some("2.25")),
            ],
            old: vec![edit("body", Some("one"))],
        }],
        inserts: vec![vec![edit("id", Some("3")), edit("body", Some("three"))]],
        deletes: vec![vec![Some("2".to_string())]],
        ..TableEdits::default()
    };
    let sql = driver.save_sql(schema, "things", &edits).await.unwrap();
    assert!(sql.starts_with("-- What Save runs."), "{sql}");
    assert!(sql.contains("\nBEGIN;\nSET LOCAL lock_timeout = "), "{sql}");
    assert!(sql.trim_end().ends_with("COMMIT;"), "{sql}");
    // the text shown runs as it is, and does what Save does
    let run = driver.run_query(schema, &sql, false).await.unwrap();
    assert_eq!(run.error, None, "{sql}");
    let by_text = rows(driver.as_ref(), schema, "things", "").await;
    let again = driver.run_query(schema, start, true).await.unwrap();
    assert_eq!(again.error, None);
    assert_eq!(driver.save_changes(schema, "things", &edits).await, Ok(3));
    assert_eq!(rows(driver.as_ref(), schema, "things", "").await, by_text);
    assert_eq!(by_text.len(), 2, "{by_text:?}");
}

#[tokio::test]
async fn an_export_writes_the_rows_as_postgresql_reads_them_back() {
    let driver = test_schema(
        "t_export",
        "CREATE TABLE things (id integer PRIMARY KEY, body text, price numeric(8,2), seen timestamptz, \
         raw bytea, doc jsonb, tags text[], ok boolean); \
         INSERT INTO things VALUES (1, E'it''s \\\\ a\\nline', 1.50, '2026-01-02 03:04:05+00', '\\x00ff', \
         '{\"a\": [1, 2]}', '{x,\"y z\"}', true), (2, NULL, NULL, NULL, NULL, NULL, NULL, NULL); \
         CREATE TABLE copied (LIKE things)",
    )
    .await;
    let schema = "t_export";
    let mut file: Vec<u8> = Vec::new();
    let count = driver
        .export_table(&request(schema, "things", ""), ExportFormat::Sql, &mut file)
        .await
        .unwrap();
    assert_eq!(count.rows, 2);
    let sql = String::from_utf8(file).unwrap();
    assert!(sql.contains("E'it''s \\\\ a\nline'"), "{sql}");
    assert!(sql.contains("decode('00FF', 'hex')"), "{sql}");
    let into_copy = sql.replace("\"t_export\".\"things\"", "\"t_export\".\"copied\"");
    let back = driver.run_query(schema, &into_copy, false).await.unwrap();
    assert_eq!(back.error, None, "{into_copy}");
    let same = first_value(
        driver.as_ref(),
        schema,
        "SELECT count(*) FROM (SELECT * FROM things EXCEPT SELECT * FROM copied) AS d",
    )
    .await;
    assert_eq!(same, text("0"));

    let mut csv: Vec<u8> = Vec::new();
    let count = driver
        .export_query(
            "",
            schema,
            "SELECT id, raw, body FROM things ORDER BY id",
            ExportFormat::Csv,
            &mut csv,
        )
        .await
        .unwrap();
    assert_eq!(count.rows, 2);
    let csv = String::from_utf8(csv).unwrap();
    assert_eq!(
        csv,
        "\u{feff}id,raw,body\r\n1,0x00FF,\"it's \\ a\nline\"\r\n2,,\r\n"
    );
    let changing = driver
        .export_query(
            "",
            schema,
            "DELETE FROM things RETURNING id",
            ExportFormat::Csv,
            &mut Vec::new(),
        )
        .await;
    assert!(changing.is_err());
    assert_eq!(
        first_value(driver.as_ref(), schema, "SELECT count(*) FROM things").await,
        text("2")
    );
}

/// The SETs of a tab change how its values are written (escapes of bytea, day before month, fewer digits): its result
/// shows the same bytes, and its export writes the same file as a session of the defaults
#[tokio::test]
async fn an_export_reads_the_same_whatever_its_tab_set() {
    let schema = "t_export_styles";
    let driver = test_schema(schema, "CREATE TABLE unused (id int)").await;
    let set = "SET bytea_output = 'escape'; SET DateStyle = 'SQL, DMY'; SET extra_float_digits = 0";
    let run = driver
        .run_in_session("tab-styles", schema, set, false)
        .await;
    assert_eq!(run.unwrap().error, None);
    let bytes = "SELECT '\\x00ff5c'::bytea AS b";
    let shown = driver
        .run_in_session("tab-styles", schema, bytes, false)
        .await
        .unwrap();
    let plain = driver.run_query(schema, bytes, false).await.unwrap();
    assert_eq!(shown.results[0].rows, plain.results[0].rows);
    let sql = "SELECT '\\x00ff5c'::bytea AS b, DATE '2026-04-03' AS d, 0.1::float8 + 0.2 AS f, \
               interval '-1 day 2 hours' AS i";
    for format in [ExportFormat::Csv, ExportFormat::Sql] {
        let mut in_tab: Vec<u8> = Vec::new();
        driver
            .export_query("tab-styles", schema, sql, format, &mut in_tab)
            .await
            .unwrap();
        let mut in_default: Vec<u8> = Vec::new();
        driver
            .export_query("", schema, sql, format, &mut in_default)
            .await
            .unwrap();
        let file = String::from_utf8(in_tab).unwrap();
        assert_eq!(file, String::from_utf8(in_default).unwrap());
        assert!(
            file.contains("2026-04-03") && file.contains("0.30000000000000004"),
            "{file}"
        );
    }
    let style = driver
        .run_in_session("tab-styles", schema, "SHOW DateStyle", false)
        .await
        .unwrap();
    assert_eq!(style.results[0].rows[0][0], text("SQL, DMY"));
    driver.close_session("tab-styles").await;
}

#[tokio::test]
async fn an_export_has_the_rows_its_tab_shows() {
    let schema = "t_export_session";
    let driver = test_schema(
        schema,
        "CREATE TABLE amounts (id int PRIMARY KEY, n int); INSERT INTO amounts VALUES (1, 10), (2, 20)",
    )
    .await;
    let run_in = async |sql: &str| {
        let run = driver.run_in_session("tab-1", schema, sql, false).await;
        assert_eq!(run.as_ref().unwrap().error, None, "{sql}");
    };
    let export_in = async |sql: &str| {
        let mut out: Vec<u8> = Vec::new();
        driver
            .export_query("tab-1", schema, sql, ExportFormat::Csv, &mut out)
            .await
            .map(|_| String::from_utf8(out).unwrap())
    };
    run_in("SET app.least = '15'; CREATE TEMP TABLE picked AS SELECT 1 AS id").await;
    let by_setting = "SELECT id FROM amounts WHERE n >= current_setting('app.least')::int";
    assert_eq!(
        export_in(by_setting).await,
        Ok("\u{feff}id\r\n2\r\n".to_string())
    );
    assert_eq!(
        export_in("SELECT id FROM picked").await,
        Ok("\u{feff}id\r\n1\r\n".to_string())
    );
    // a transaction that is open is neither committed nor taken back
    run_in("BEGIN; UPDATE amounts SET n = 11 WHERE id = 1").await;
    let error = export_in(by_setting).await.unwrap_err();
    assert!(error.contains("transaction open"), "{error}");
    run_in("COMMIT").await;
    assert_eq!(
        first_value(
            driver.as_ref(),
            schema,
            "SELECT n FROM amounts WHERE id = 1"
        )
        .await,
        text("11")
    );
}

#[tokio::test]
async fn a_lost_session_is_said_by_the_next_run() {
    let schema = "t_lost_session";
    let direct = test_schema(
        schema,
        "CREATE TABLE amounts (id int PRIMARY KEY, n int); INSERT INTO amounts VALUES (1, 10)",
    )
    .await;
    let mut by_cable = settings(TEST_DATABASE);
    let cable = Cable::to(format!("{}:{}", by_cable.host, by_cable.port)).await;
    (by_cable.host, by_cable.port) = ("127.0.0.1".to_string(), cable.port);
    let driver = connect(&by_cable, &Secrets::default(), &SshTrust::default())
        .await
        .unwrap();
    let run_in = async |sql: &str| {
        let run = driver.run_in_session("tab-1", schema, sql, false).await;
        run.unwrap()
    };
    // WHY a wait: the driver sees the end of a connection a moment after it
    let cut = async || {
        cable.cut();
        tokio::time::sleep(Duration::from_millis(200)).await;
    };
    let read_setting = "SELECT coalesce(current_setting('app.least', true), '')";

    let first = run_in("SET app.least = '15'").await;
    assert_eq!((first.error, first.session_note), (None, None));
    cut().await;
    assert!(run_in(read_setting).await.error.is_some(), "no network");
    cable.mend();
    let back = run_in(read_setting).await;
    assert_eq!((back.error, back.notice), (None, None));
    assert_eq!(back.results[0].rows[0][0], text(""), "the setting is gone");
    let note = back.session_note.expect("the new session is said");
    assert!(note.starts_with("New session"), "{note}");
    assert_eq!(run_in("SELECT 1").await.session_note, None, "said once");

    // with a transaction open: an error, and nothing runs
    run_in("BEGIN; UPDATE amounts SET n = 11 WHERE id = 1").await;
    cut().await;
    cable.mend();
    let lost = run_in("UPDATE amounts SET n = 12 WHERE id = 1").await;
    let error = lost.error.unwrap_or_default();
    assert!(error.contains("its changes are not saved"), "{error}");
    let next = run_in("SELECT n FROM amounts WHERE id = 1").await;
    assert_eq!(next.results[0].rows[0][0], text("10"));
    assert_eq!(next.session_note, None, "the error has said it");
    driver.close().await;
    direct.close().await;
}

#[tokio::test]
async fn an_import_writes_every_row_or_none() {
    let driver = test_schema(
        "t_import",
        "CREATE TABLE people (id integer GENERATED BY DEFAULT AS IDENTITY PRIMARY KEY, name text NOT NULL, \
         born date, photo bytea)",
    )
    .await;
    let schema = "t_import";
    let import = CsvImport {
        database: schema.to_string(),
        table: "people".to_string(),
        options: CsvOptions {
            delimiter: ",".to_string(),
            has_header: true,
        },
        columns: vec![
            Some("name".to_string()),
            Some("born".to_string()),
            Some("photo".to_string()),
        ],
    };
    let wrong = "name,born,photo\nAyşe,2000-01-02,0x0aff\nCan,not a date,\n";
    let error = driver
        .import_csv(&import, &mut wrong.as_bytes())
        .await
        .err()
        .unwrap();
    assert!(error.starts_with("Line 3: "), "{error}");
    assert_eq!(
        first_value(driver.as_ref(), schema, "SELECT count(*) FROM people").await,
        text("0")
    );
    let right = "name,born,photo\nAyşe,2000-01-02,0x0aff\n\"Can, Jr.\",,\n";
    assert_eq!(
        driver.import_csv(&import, &mut right.as_bytes()).await,
        Ok(2)
    );
    let all = rows(driver.as_ref(), schema, "people", "").await;
    assert_eq!(
        all[0][3],
        CellValue::Binary {
            binary: 2,
            hex: "0AFF".to_string()
        }
    );
    assert_eq!(all[1][1], text("Can, Jr."));
    assert_eq!(all[1][2], CellValue::Null);
}

#[tokio::test]
async fn an_export_needs_no_right_on_the_numbers_of_its_table() {
    let schema = "t_reader";
    let driver = test_schema(
        schema,
        "CREATE TABLE notes (id integer GENERATED BY DEFAULT AS IDENTITY PRIMARY KEY, body text); \
         INSERT INTO notes VALUES (1, 'one'), (8, 'eight'); \
         DO $$ BEGIN CREATE ROLE ozden_reader LOGIN; EXCEPTION WHEN duplicate_object THEN NULL; END $$; \
         GRANT USAGE ON SCHEMA t_reader TO ozden_reader; GRANT SELECT ON notes TO ozden_reader",
    )
    .await;
    let mut as_reader = settings(TEST_DATABASE);
    as_reader.user = "ozden_reader".to_string();
    let reader = connect(&as_reader, &Secrets::default(), &SshTrust::default())
        .await
        .unwrap();
    let mut file: Vec<u8> = Vec::new();
    reader
        .export_table(
            &request(schema, "notes", ""),
            ExportFormat::SqlWithStructure,
            &mut file,
        )
        .await
        .unwrap();
    let sql = format!("DROP TABLE notes; {}", String::from_utf8(file).unwrap());
    let back = driver.run_query(schema, &sql, false).await.unwrap();
    assert_eq!(back.error, None, "{sql}");
    let new_row = "INSERT INTO notes (body) VALUES ('new') RETURNING id";
    let next = first_value(driver.as_ref(), schema, new_row).await;
    assert_eq!(next, text("9"), "{sql}");
}

#[tokio::test]
async fn an_import_stops_at_a_row_the_table_does_not_take() {
    let schema = "t_import_skip";
    let driver = test_schema(
        schema,
        "CREATE TABLE picky (code text); \
         CREATE FUNCTION skip_b() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN \
         IF new.code = 'B' THEN RETURN NULL; END IF; RETURN new; END $$; \
         CREATE TRIGGER picky_only BEFORE INSERT ON picky FOR EACH ROW EXECUTE FUNCTION skip_b()",
    )
    .await;
    let import = CsvImport {
        database: schema.to_string(),
        table: "picky".to_string(),
        options: CsvOptions {
            delimiter: ",".to_string(),
            has_header: true,
        },
        columns: vec![Some("code".to_string())],
    };
    let error = driver
        .import_csv(&import, &mut "code\nA\nB\n".as_bytes())
        .await
        .unwrap_err();
    assert!(error.starts_with("Line 3: "), "{error}");
    assert!(rows(driver.as_ref(), schema, "picky", "").await.is_empty());
}

#[tokio::test]
async fn the_columns_a_key_only_includes_are_not_the_key() {
    let schema = "t_include";
    let driver = test_schema(
        schema,
        "CREATE TABLE notes (id integer, note text, PRIMARY KEY (id) INCLUDE (note)); \
         INSERT INTO notes VALUES (1, NULL), (2, 'two')",
    )
    .await;
    let info = driver.table_info(schema, "notes").await.unwrap();
    assert_eq!(info.key, vec!["id"]);
    let keys: Vec<bool> = info.columns.iter().map(|column| column.is_key).collect();
    assert_eq!(keys, vec![true, false]);
    for (id, old) in [("1", None), ("2", Some("two"))] {
        let edits = change(
            &[id],
            vec![edit("note", Some("new"))],
            vec![edit("note", old)],
        );
        assert_eq!(driver.save_changes(schema, "notes", &edits).await, Ok(1));
    }
    let found = rows(driver.as_ref(), schema, "notes", "note = 'new'").await;
    assert_eq!(found.len(), 2);
}

#[tokio::test]
async fn a_page_is_ordered_by_a_column_of_any_type() {
    // json, xml and the geometric types have no order of their own: the page orders them by their text
    let driver = test_schema(
        "t_order",
        "CREATE TABLE shapes (id integer PRIMARY KEY, doc json, docs json[], page xml, spot point, area box, \
         ring circle, note text); \
         INSERT INTO shapes VALUES (1, '{\"b\": 1}', ARRAY['{}'::json], '<b/>', '(2,1)', '((0,0),(1,1))', \
         '<(0,0),2>', 'x'), (2, '{\"a\": 1}', ARRAY['[]'::json], '<a/>', '(1,1)', '((0,0),(2,2))', '<(0,0),1>', 'y')",
    )
    .await;
    for column in ["doc", "docs", "page", "spot", "area", "ring", "note"] {
        let page = driver
            .table_page(&PageRequest {
                order_by: column.to_string(),
                ..request("t_order", "shapes", "")
            })
            .await;
        assert!(page.is_ok(), "{column}: {page:?}");
        assert_eq!(page.unwrap().order_by, column);
    }
    let by_doc = driver
        .table_page(&PageRequest {
            order_by: "doc".to_string(),
            ..request("t_order", "shapes", "")
        })
        .await
        .unwrap();
    assert_eq!(by_doc.rows[0][0], text("2"), "a before b, as texts");
    // A column the table has no more (a tab kept its name): the order of the key, and the page says so
    let gone = driver
        .table_page(&PageRequest {
            order_by: "renamed".to_string(),
            descending: true,
            ..request("t_order", "shapes", "")
        })
        .await
        .unwrap();
    assert_eq!(gone.order_by, "");
    assert_eq!(gone.rows[0][0], text("1"), "ascending, as a new tab");
    driver.close().await;
}

#[tokio::test]
async fn the_pages_of_a_sorted_column_show_each_row_once() {
    // city: a few values for 1284 rows, so most rows tie; the key after it gives them an order across the pages
    let driver = open("shop").await;
    let mut seen = std::collections::HashSet::new();
    for offset in (0..1284).step_by(100) {
        let found = driver
            .table_page(&PageRequest {
                order_by: "city".to_string(),
                offset,
                ..request("public", "customers", "")
            })
            .await
            .unwrap();
        for row in &found.rows {
            let id = format!("{:?}", row[0]);
            assert!(seen.insert(id.clone()), "{id} on two pages");
        }
    }
    assert_eq!(seen.len(), 1284);
    driver.close().await;
}

/// The numbers n of every page of a table, in the order they came
async fn numbers_of_pages(driver: &dyn Driver, first: &PageRequest, count: u64) -> Vec<u64> {
    let mut seen = Vec::new();
    for offset in (0..count).step_by(first.limit as usize) {
        let page = driver
            .table_page(&PageRequest {
                offset,
                ..first.clone()
            })
            .await
            .unwrap();
        assert_eq!(page.total, count);
        for row in &page.rows {
            match &row[0] {
                CellValue::Text(number) => seen.push(number.parse().unwrap()),
                other => panic!("n is {other:?}"),
            }
        }
    }
    seen
}

/// A table with no key and a view: the rows with the same value of the chosen column (or of a condition) have one
/// order on all the pages, so each row is shown exactly once
#[tokio::test]
async fn the_pages_of_a_table_without_a_key_show_each_row_once() {
    let schema = "t_no_key";
    let driver = test_schema(
        schema,
        "CREATE TABLE staged (n integer, state text, doc json, pad text); \
         INSERT INTO staged SELECT i, CASE WHEN i % 5 = 0 THEN 'old' ELSE 'new' END, '{}', repeat('x', i % 300) \
             FROM generate_series(1, 5001) i; \
         CREATE INDEX ON staged (n); ANALYZE staged; \
         CREATE VIEW staged_view AS SELECT * FROM staged; \
         CREATE TABLE parts (n integer, state text) PARTITION BY HASH (n); \
         CREATE TABLE parts_0 PARTITION OF parts FOR VALUES WITH (MODULUS 2, REMAINDER 0); \
         CREATE TABLE parts_1 PARTITION OF parts FOR VALUES WITH (MODULUS 2, REMAINDER 1); \
         INSERT INTO parts SELECT n, 'new' FROM staged",
    )
    .await;
    for (table, filter) in [
        ("staged", ""),
        ("staged", "n > 0"),
        ("staged_view", ""),
        ("parts", ""),
    ] {
        for order_by in ["state", ""] {
            let first = PageRequest {
                order_by: order_by.to_string(),
                limit: 500,
                ..request(schema, table, filter)
            };
            let mut seen = numbers_of_pages(driver.as_ref(), &first, 5001).await;
            seen.sort();
            let every: Vec<u64> = (1..=5001).collect();
            assert_eq!(seen, every, "{table} {filter} {order_by}");
        }
    }
    let shown = driver
        .page_sql(&PageRequest {
            order_by: "state".to_string(),
            ..request(schema, "staged", "")
        })
        .await
        .unwrap();
    assert!(
        shown.contains("ORDER BY \"state\" ASC, tableoid, ctid\n"),
        "{shown}"
    );
    driver.close().await;
}

/// A table with no key that is larger than a quarter of shared_buffers: the server begins a scan where the one before
/// it stopped, and a page read after a later one came with other rows
#[tokio::test]
async fn the_first_page_of_a_big_table_stays_the_first() {
    let schema = "t_big_no_key";
    // fillfactor 10: a row a page of 8 KB, so 5000 rows are 40 MB
    let driver = test_schema(
        schema,
        "CREATE TABLE big (n integer, pad text) WITH (fillfactor = 10); \
         INSERT INTO big SELECT i, repeat('x', 700) FROM generate_series(1, 5000) i",
    )
    .await;
    let mut page = request(schema, "big", "");
    let mut firsts = Vec::new();
    for offset in [0, 3000, 0, 4000, 0] {
        page.offset = offset;
        let found = driver.table_page(&page).await.unwrap();
        firsts.push(found.rows[0][0].clone());
        // WHY known: the COUNT reads the table to its end, and the next scan would begin at its start
        page.known_total = Some(5000);
    }
    assert_eq!(
        firsts,
        ["1", "3001", "1", "4001", "1"].map(text),
        "each page has its own rows"
    );
    let dropped = driver.run_query(schema, "DROP TABLE big", true).await;
    assert_eq!(dropped.unwrap().error, None);
    driver.close().await;
}

#[tokio::test]
async fn a_file_is_written_into_a_cell_of_bytes_and_read_back_whole() {
    let driver = test_schema(
        "bytes_files",
        "CREATE TABLE files (id int PRIMARY KEY, name text NOT NULL, body bytea);
         INSERT INTO files VALUES (1, 'a', '\\x0102'), (2, 'b', NULL);",
    )
    .await;
    let file: Vec<u8> = (0..=255u8).cycle().take(600).collect();
    let written = change(
        &["2"],
        vec![file_edit("body", &file)],
        vec![read_bytes("body", None)],
    );
    assert_eq!(
        driver.save_changes("bytes_files", "files", &written).await,
        Ok(1)
    );
    assert_eq!(
        driver
            .cell_bytes("bytes_files", "files", &cell_of("2", "body", &file))
            .await,
        Ok(file.clone())
    );
    // a value read before: another size, or the same size with other first bytes, is not written over
    let mut same_size = file.clone();
    same_size[3] = 200;
    for stale in [vec![1u8, 2], same_size] {
        let edits = change(
            &["2"],
            vec![file_edit("body", &[9])],
            vec![read_bytes("body", Some(&stale))],
        );
        let error = driver
            .save_changes("bytes_files", "files", &edits)
            .await
            .unwrap_err();
        assert!(
            error.starts_with("Another session changed body of the row id = 2"),
            "{error}"
        );
        let error = driver
            .cell_bytes("bytes_files", "files", &cell_of("2", "body", &stale))
            .await
            .unwrap_err();
        assert!(error.starts_with("Another session changed body"), "{error}");
    }
    let again = change(
        &["2"],
        vec![file_edit("body", &file)],
        vec![read_bytes("body", Some(&file))],
    );
    let sql = driver
        .save_sql("bytes_files", "files", &again)
        .await
        .unwrap();
    let hex: String = file
        .iter()
        .take(32)
        .map(|byte| format!("{byte:02X}"))
        .collect();
    let shown = format!("\"body\" = '\\x{hex}'::bytea /* the first 32 of 600 bytes */");
    assert!(sql.contains(&shown), "{sql}");
    assert!(sql.contains("octet_length(\"body\") = '600'"), "{sql}");
    // the value read is NULL again; a new row takes a file
    let to_null = change(
        &["2"],
        vec![edit("body", None)],
        vec![read_bytes("body", Some(&file))],
    );
    assert_eq!(
        driver.save_changes("bytes_files", "files", &to_null).await,
        Ok(1)
    );
    let added = TableEdits {
        inserts: vec![vec![
            edit("id", Some("3")),
            edit("name", Some("c")),
            file_edit("body", &[0, 255]),
        ]],
        ..TableEdits::default()
    };
    assert_eq!(
        driver.save_changes("bytes_files", "files", &added).await,
        Ok(1)
    );
    let run = driver
        .run_query(
            "bytes_files",
            "SELECT encode(body, 'hex') FROM files WHERE id = 3",
            false,
        )
        .await
        .unwrap();
    assert_eq!(run.results[0].rows[0][0], text("00ff"));
    let text_into_bytes = change(&["1"], vec![edit("body", Some("x"))], vec![]);
    assert!(driver
        .save_changes("bytes_files", "files", &text_into_bytes)
        .await
        .is_err());
    let bytes_into_text = change(&["1"], vec![file_edit("name", &file)], vec![]);
    let error = driver
        .save_changes("bytes_files", "files", &bytes_into_text)
        .await
        .unwrap_err();
    assert!(error.contains("does not hold bytes"), "{error}");
    driver.close().await;
}

#[tokio::test]
async fn an_sql_file_makes_the_partitions_again() {
    let schema = "t_partitions";
    let driver = test_schema(
        schema,
        "CREATE TABLE visits (id integer NOT NULL, day date NOT NULL, city text NOT NULL, PRIMARY KEY (id, day, city)) \
         PARTITION BY RANGE (day); \
         CREATE TABLE \"visits 2025\" PARTITION OF visits FOR VALUES FROM ('2025-01-01') TO ('2026-01-01'); \
         CREATE TABLE visits_2026 PARTITION OF visits FOR VALUES FROM ('2026-01-01') TO ('2027-01-01') \
         PARTITION BY LIST (city); \
         CREATE TABLE visits_2026_izmir PARTITION OF visits_2026 FOR VALUES IN ('İzmir', 'it''s'); \
         CREATE TABLE visits_2026_rest PARTITION OF visits_2026 DEFAULT; \
         CREATE INDEX by_city ON visits (city); \
         CREATE INDEX only_2025 ON \"visits 2025\" (day, city); \
         ALTER TABLE \"visits 2025\" ADD CONSTRAINT has_city CHECK (city <> ''); \
         INSERT INTO visits VALUES (1, '2025-05-01', 'Ankara'), (2, '2026-05-01', 'İzmir'), \
         (3, '2026-06-01', 'Bursa')",
    )
    .await;
    let places =
        "SELECT string_agg(id || ' ' || tableoid::regclass::text, ', ' ORDER BY id) FROM visits";
    let parts = "SELECT string_agg(x, '; ' ORDER BY x) FROM (\
         SELECT c.relname || ' ' || coalesce(pg_get_expr(c.relpartbound, c.oid), '') AS x FROM pg_class c \
         WHERE c.relnamespace = 't_partitions'::regnamespace AND c.relkind IN ('r', 'p') \
         UNION ALL SELECT tablename || ' ' || indexdef FROM pg_indexes WHERE schemaname = 't_partitions' \
         UNION ALL SELECT conrelid::regclass || ' ' || conname FROM pg_constraint \
         WHERE connamespace = 't_partitions'::regnamespace AND contype = 'c') AS made";
    let read = |sql: &'static str| {
        let driver = &driver;
        async move {
            let run = driver.run_query(schema, sql, false).await.unwrap();
            assert_eq!(run.error, None);
            run.results[0].rows[0][0].clone()
        }
    };
    let before = (read(places).await, read(parts).await);
    let sql = make_again(driver.as_ref(), schema, "visits").await;
    assert_eq!((read(places).await, read(parts).await), before, "{sql}");
}

#[tokio::test]
async fn a_change_of_case_is_a_change_in_every_collation() {
    let schema = "t_collation";
    let driver = test_schema(
        schema,
        "CREATE COLLATION t_collation.no_case (provider = icu, locale = 'und-u-ks-level2', deterministic = false); \
         CREATE TABLE names (id integer PRIMARY KEY, name text COLLATE t_collation.no_case); \
         INSERT INTO names VALUES (1, 'ANKARA')",
    )
    .await;
    let edits = change(
        &["1"],
        vec![edit("name", Some("mine"))],
        vec![edit("name", Some("ankara"))],
    );
    let saved = driver.save_changes(schema, "names", &edits).await;
    assert!(saved.is_err(), "another session's ANKARA was written over");
}

/// A value its column would round with no error stops the import, and no row of it stays
#[tokio::test]
async fn a_value_its_column_would_round_stops_the_import() {
    let schema = "t_round";
    let driver = test_schema(
        schema,
        "CREATE TABLE amounts (id integer PRIMARY KEY, amount numeric(8,2), seen timestamp(0))",
    )
    .await;
    let import = CsvImport {
        database: schema.to_string(),
        table: "amounts".to_string(),
        options: CsvOptions {
            delimiter: ",".to_string(),
            has_header: true,
        },
        columns: ["id", "amount", "seen"]
            .iter()
            .map(|name| Some(name.to_string()))
            .collect(),
    };
    for (file, rounded) in [
        ("id,amount,seen\n1,12.500,\n2,12.345,\n", "12.345"),
        ("id,amount,seen\n1,1,\n2.5,1,\n", "2.5"),
        (
            "id,amount,seen\n1,1,2026-01-01 10:00:00\n2,1,2026-01-01 10:00:00.6\n",
            "2026-01-01 10:00:00.6",
        ),
    ] {
        let error = driver
            .import_csv(&import, &mut file.as_bytes())
            .await
            .unwrap_err();
        assert!(
            error.starts_with("Line 3: ")
                && error.contains(&format!("would not keep {rounded} as it is")),
            "{error}"
        );
        assert_eq!(
            first_value(driver.as_ref(), schema, "SELECT count(*) FROM amounts").await,
            text("0")
        );
    }
    let file = "id,amount,seen\n1,12.500,2026-01-01 10:00:00.000\n";
    assert_eq!(
        driver.import_csv(&import, &mut file.as_bytes()).await,
        Ok(1)
    );
    assert_eq!(
        first_value(driver.as_ref(), schema, "SELECT amount::text FROM amounts").await,
        text("12.50")
    );
    // a negative scale rounds the whole part: numeric(2,-3) keeps 12000 and makes 12500 13000 (PostgreSQL 15 on;
    // the server of the CI matrix is 14)
    if major_version(driver.as_ref()) < 15 {
        return;
    }
    let made = driver
        .run_query(
            schema,
            "CREATE TABLE totals (id integer PRIMARY KEY, total numeric(2,-3))",
            false,
        )
        .await
        .unwrap();
    assert_eq!(made.error, None);
    let totals = CsvImport {
        table: "totals".to_string(),
        columns: vec![Some("id".to_string()), Some("total".to_string())],
        ..import.clone()
    };
    let error = driver
        .import_csv(&totals, &mut "id,total\n1,12000\n2,12500\n".as_bytes())
        .await
        .unwrap_err();
    assert!(
        error.starts_with(
            "Line 3: \"total\" would not keep 12500 as it is: numeric(2,-3) keeps multiples of 1000."
        ),
        "{error}"
    );
    assert_eq!(
        driver
            .import_csv(&totals, &mut "id,total\n1,12000\n".as_bytes())
            .await,
        Ok(1)
    );
}

/// A default its type would round is refused: PostgreSQL keeps the default as it was written and rounds it into a
/// new row (numeric(8,3) DEFAULT 12.345 as numeric(8,2) gives 12.35)
#[tokio::test]
async fn a_default_the_type_would_round_is_refused() {
    let schema = "t_defaults";
    let driver = test_schema(
        schema,
        "CREATE TABLE prices (id integer PRIMARY KEY, amount numeric(8,3) DEFAULT 12.345)",
    )
    .await;
    let structure = driver.table_structure(schema, "prices").await.unwrap();
    let mut amount = structure.columns[1].definition.clone().unwrap();
    amount.type_name = "numeric(8,2)".to_string();
    let change = |column: &ColumnDefinition| SchemaChange::ChangeColumn {
        name: "amount".to_string(),
        column: column.clone(),
    };
    let error = driver
        .change_schema(schema, "prices", &change(&amount))
        .await
        .unwrap_err();
    assert!(
        error.contains("default") && error.contains("\"amount\" would not keep 12.345 as it is"),
        "{error}"
    );
    amount.default = ColumnDefault::Text("12.34".to_string());
    driver
        .change_schema(schema, "prices", &change(&amount))
        .await
        .unwrap();
    let run = driver
        .run_query(schema, "INSERT INTO prices (id) VALUES (1)", false)
        .await
        .unwrap();
    assert_eq!(run.error, None);
    assert_eq!(
        first_value(driver.as_ref(), schema, "SELECT amount::text FROM prices").await,
        text("12.34")
    );
    let mut opens = column("opens", "time(0)");
    opens.default = ColumnDefault::Text("10:00:00.5".to_string());
    let add = SchemaChange::AddColumn {
        column: opens,
        after: None,
    };
    let error = driver.schema_sql(schema, "prices", &add).await.unwrap_err();
    assert!(error.contains("keeps whole seconds"), "{error}");
}

/// A default that does not fit its column is refused: PostgreSQL takes it with no error, and then every new row
/// without a value of that column fails
#[tokio::test]
async fn a_default_that_does_not_fit_its_column_is_refused() {
    let schema = "t_default_size";
    let driver = test_schema(
        schema,
        "CREATE TABLE parts (id integer PRIMARY KEY, code varchar(10) DEFAULT 'ABCDEFGHIJ', \
         box integer DEFAULT 100000, note char(8) DEFAULT 'ok'); \
         INSERT INTO parts (id, code, box) VALUES (1, 'okay', 1)",
    )
    .await;
    let structure = driver.table_structure(schema, "parts").await.unwrap();
    let of = |place: usize| structure.columns[place].definition.clone().unwrap();
    let change = async |name: &str, column: ColumnDefinition| {
        let change = SchemaChange::ChangeColumn {
            name: name.to_string(),
            column,
        };
        driver.change_schema(schema, "parts", &change).await
    };
    let mut code = of(1);
    code.type_name = "varchar(5)".to_string();
    let error = change("code", code.clone()).await.unwrap_err();
    assert!(
        error.contains("The default ABCDEFGHIJ of \"code\" does not fit varchar(5)"),
        "{error}"
    );
    let mut size = of(2);
    size.type_name = "smallint".to_string();
    let error = change("box", size).await.unwrap_err();
    assert!(error.contains("The default 100000"), "{error}");
    let mut long = column("extra", "varchar(3)");
    long.default = ColumnDefault::Text("long".to_string());
    for (table, added) in [
        (
            "parts",
            SchemaChange::AddColumn {
                column: long.clone(),
                after: None,
            },
        ),
        (
            "new_parts",
            SchemaChange::CreateTable {
                columns: vec![long.clone()],
            },
        ),
    ] {
        let error = driver
            .change_schema(schema, table, &added)
            .await
            .unwrap_err();
        assert!(error.contains("does not fit varchar(3)"), "{error}");
    }
    // a default that fits, in the same change: the next new row gets it
    code.default = ColumnDefault::Text("ABC".to_string());
    assert_eq!(change("code", code).await, Ok(()));
    let mut note = of(3);
    note.type_name = "char(4)".to_string();
    assert_eq!(change("note", note).await, Ok(()));
    let run = driver
        .run_query(schema, "INSERT INTO parts (id) VALUES (2)", false)
        .await
        .unwrap();
    assert_eq!(run.error, None);
    let added = "SELECT concat_ws(' ', code, box, note::text) FROM parts WHERE id = 2";
    assert_eq!(
        first_value(driver.as_ref(), schema, added).await,
        text("ABC 100000 ok")
    );
}

/// A jsonb keeps only one value of a key written twice: such a JSON is not saved and stops an import; a json keeps
/// its text
#[tokio::test]
async fn a_jsonb_loses_no_value_of_a_key_written_twice() {
    let schema = "t_json_keys";
    let driver = test_schema(
        schema,
        "CREATE TABLE docs (id integer PRIMARY KEY, b jsonb, j json); INSERT INTO docs VALUES (1, '{}', '{}')",
    )
    .await;
    let twice = r#"{"a": 1, "a": 2}"#;
    let save = async |name: &str| {
        let edits = change(&["1"], vec![edit(name, Some(twice))], Vec::new());
        driver.save_changes(schema, "docs", &edits).await
    };
    let error = save("b").await.unwrap_err();
    assert!(error.contains("a jsonb keeps only one value"), "{error}");
    assert_eq!(save("j").await, Ok(1));
    let import = CsvImport {
        database: schema.to_string(),
        table: "docs".to_string(),
        options: CsvOptions {
            delimiter: ";".to_string(),
            has_header: false,
        },
        columns: vec![Some("id".to_string()), Some("b".to_string())],
    };
    let file = "2;{}\n3;\"{\"\"a\"\": 1, \"\"a\"\": 2}\"\n";
    let error = driver
        .import_csv(&import, &mut file.as_bytes())
        .await
        .unwrap_err();
    assert!(
        error.starts_with("Line 2: \"b\" would not keep "),
        "{error}"
    );
    let kept = "SELECT concat(count(*), ' ', min(j::text)) FROM docs";
    assert_eq!(
        first_value(driver.as_ref(), schema, kept).await,
        text(&format!("1 {twice}"))
    );
}

/// A column of one value, and the value after a change of its type (Err: the change was refused)
async fn value_as_new_type(
    driver: &dyn Driver,
    schema: &str,
    (old, value, new): (&str, &str, &str),
) -> Result<CellValue, String> {
    let sql = format!(
        "DROP TABLE IF EXISTS amounts; CREATE TABLE amounts (id integer PRIMARY KEY, v {old}); \
         INSERT INTO amounts VALUES (1, {value}), (2, NULL)"
    );
    let made = driver.run_query(schema, &sql, false).await.unwrap();
    assert_eq!(made.error, None, "{old} {value}");
    let change = SchemaChange::ChangeColumn {
        name: "v".to_string(),
        column: column("v", new),
    };
    let changed = driver.change_schema(schema, "amounts", &change).await;
    let left = rows(driver, schema, "amounts", "id = 1").await[0][1].clone();
    changed.map(|()| left)
}

#[tokio::test]
async fn a_text_that_is_the_same_number_becomes_a_number() {
    let schema = "t_amounts";
    let driver = test_schema(
        schema,
        "CREATE COLLATION t_amounts.no_case (provider = icu, locale = 'und-u-ks-level2', deterministic = false);
         CREATE COLLATION t_amounts.no_signs (provider = icu, locale = 'und-u-ka-shifted', deterministic = false)",
    )
    .await;
    for (old, value, new, kept) in [
        ("text", "'10'", "numeric(10,2)", "10.00"),
        ("varchar(20)", "'-12.5'", "numeric(10,2)", "-12.50"),
        ("char(8)", "'0.5'", "decimal(8, 3)", "0.500"),
        (
            "text COLLATE t_amounts.no_case",
            "'7'",
            "numeric(5,1)",
            "7.0",
        ),
        ("text", "'12.50'", "numeric(8,1)", "12.5"),
        ("text", "'12.50'", "numeric", "12.50"),
        ("numeric", "1.5", "numeric(10,2)", "1.50"),
        ("text", "'42'", "integer", "42"),
        (
            "text",
            "'12345678901234567890.1'",
            "numeric(30,4)",
            "12345678901234567890.1000",
        ),
    ] {
        let found = value_as_new_type(driver.as_ref(), schema, (old, value, new)).await;
        assert_eq!(found, Ok(text(kept)), "{old} {value} as {new}");
    }
    for (old, value, new) in [
        ("text", "'12.345'", "numeric(10,2)"),
        ("text", "'0012'", "numeric(10,2)"),
        ("text", "'0012'", "integer"),
        ("text", "' 12'", "numeric(10,2)"),
        ("text", "'1e3'", "numeric(10,2)"),
        ("text", "'+5'", "numeric(10,2)"),
        ("numeric", "12.345", "numeric(10,2)"),
        // the collation takes "AB-" for "AB": the cut is still a change
        (
            "varchar(8) COLLATE t_amounts.no_signs",
            "'AB-'",
            "varchar(2)",
        ),
    ] {
        let found = value_as_new_type(driver.as_ref(), schema, (old, value, new)).await;
        let error = found.expect_err(&format!("{old} {value} as {new}"));
        assert!(error.contains("would change (1 of them"), "{error}");
    }
    let found =
        value_as_new_type(driver.as_ref(), schema, ("text", "'abc'", "numeric(10,2)")).await;
    assert!(found.unwrap_err().contains("can not become numeric(10,2)"));
}

#[tokio::test]
async fn nothing_writes_through_a_read_only_connection() {
    let schema = "locked";
    let free = test_schema(
        schema,
        "CREATE TABLE kept (id INT PRIMARY KEY, n INT NOT NULL);
         INSERT INTO kept VALUES (1, 10), (2, 20);
         CREATE FUNCTION kept_writes() RETURNS INT LANGUAGE sql VOLATILE
         AS 'UPDATE locked.kept SET n = 0 WHERE id = 1 RETURNING n';",
    )
    .await;
    let only_reads = ConnectionSettings {
        read_only: true,
        ..settings(TEST_DATABASE)
    };
    let driver = connect(&only_reads, &Secrets::default(), &SshTrust::default())
        .await
        .expect("the connection opens");
    let writes = [
        // (the server refuses these: their first word reads)
        "SELECT kept_writes()",
        "WITH gone AS (DELETE FROM kept RETURNING id) SELECT * FROM gone",
        "EXPLAIN ANALYZE DELETE FROM kept WHERE id = 1",
        "SELECT * INTO kept_copy FROM kept",
        "SELECT set_config('default_transaction_read_only', 'off', false); SELECT kept_writes()",
        "SET default_transaction_read_only = off; SELECT kept_writes()",
        "SET SESSION CHARACTERISTICS AS TRANSACTION READ WRITE; SELECT kept_writes()",
        "BEGIN READ WRITE; SELECT kept_writes(); COMMIT",
        "DO $$ BEGIN DELETE FROM locked.kept; END $$",
        "TRUNCATE kept",
        "VACUUM kept",
        "COPY kept TO STDOUT",
    ];
    locked::check(free.as_ref(), driver.as_ref(), schema, &writes).await;
    driver.close().await;
    free.close().await;
}

#[tokio::test]
async fn a_schema_is_made_counted_and_dropped() {
    const NAME: &str = "new \"one\"";
    let driver = test_schema(
        "schema_of_names",
        "DROP SCHEMA IF EXISTS \"new \"\"one\"\"\" CASCADE",
    )
    .await;
    driver
        .change_database(NAME, DatabaseChange::Create)
        .await
        .unwrap();
    let names = driver.children(&[]).await.unwrap();
    assert!(names.iter().any(|node| node.name == NAME));
    let again = driver.change_database(NAME, DatabaseChange::Create).await;
    assert!(again.unwrap_err().contains("already exists"));
    assert_eq!(
        driver.database_content(NAME).await.unwrap(),
        DatabaseContent::default()
    );

    let made = driver
        .run_query(
            NAME,
            "CREATE TYPE size AS ENUM ('small', 'big');
             CREATE TABLE parents (id int PRIMARY KEY, size size, no serial);
             CREATE TABLE children (id int PRIMARY KEY, parent int REFERENCES parents) PARTITION BY RANGE (id);
             CREATE TABLE children_1 PARTITION OF children FOR VALUES FROM (0) TO (10);
             CREATE TABLE heirs (more int) INHERITS (parents);
             INSERT INTO parents VALUES (1, 'small'), (2, 'big');
             INSERT INTO heirs VALUES (3, 'big', 1, 1);
             INSERT INTO children VALUES (1, 1), (2, 1), (3, 2);
             CREATE VIEW sizes AS SELECT size FROM parents;
             CREATE SEQUENCE numbers;
             CREATE FUNCTION one() RETURNS int LANGUAGE sql AS 'SELECT 1'",
            false,
        )
        .await
        .unwrap();
    assert_eq!(made.error, None);
    let content = driver.database_content(NAME).await.unwrap();
    assert_eq!((content.tables, content.views, content.rows), (3, 1, 6));
    assert_eq!(content.others, ["1 function", "1 type", "1 sequence"]);
    assert_eq!(content.locked_reason, "");
    driver
        .change_database(NAME, DatabaseChange::Drop)
        .await
        .unwrap();
    let names = driver.children(&[]).await.unwrap();
    assert!(!names.iter().any(|node| node.name == NAME));

    for name in ["pg_catalog", "information_schema"] {
        let error = driver.change_database(name, DatabaseChange::Drop).await;
        assert!(error.unwrap_err().contains("server itself"), "{name}");
    }
    driver.close().await;
}

/// WHY: DROP SCHEMA ... CASCADE takes what stands in other schemas with it, and says nothing
#[tokio::test]
async fn a_schema_other_schemas_need_is_not_dropped() {
    let driver = test_schema(
        "used_schema",
        "SET LOCAL search_path TO used_schema;
         CREATE TYPE used_schema.size AS ENUM ('small', 'big');
         CREATE TABLE used_schema.parents (id int PRIMARY KEY);
         CREATE FUNCTION used_schema.one() RETURNS int LANGUAGE sql AS 'SELECT 1';
         INSERT INTO used_schema.parents VALUES (1)",
    )
    .await;
    let users = [
        (
            "CREATE TABLE children (id int, parent int CONSTRAINT to_parent REFERENCES used_schema.parents)",
            "constraint to_parent on table",
        ),
        (
            "CREATE VIEW seen AS SELECT * FROM used_schema.parents",
            "view",
        ),
        (
            "CREATE TABLE sized (id int, size used_schema.size)",
            "column size of table",
        ),
        (
            "CREATE TABLE numbered (id int DEFAULT used_schema.one())",
            "default value for column id",
        ),
        (
            "CREATE TABLE heirs () INHERITS (used_schema.parents)",
            "table",
        ),
        (
            "CREATE FUNCTION sized(used_schema.size) RETURNS int LANGUAGE sql AS 'SELECT 1'",
            "function",
        ),
    ];
    for (sql, part) in users {
        let user = format!("DROP SCHEMA IF EXISTS user_schema CASCADE; CREATE SCHEMA user_schema; SET search_path TO user_schema; {sql}");
        let made = driver.run_query("used_schema", &user, false).await.unwrap();
        assert_eq!(made.error, None);
        let error = driver
            .change_database("used_schema", DatabaseChange::Drop)
            .await
            .expect_err(sql);
        assert!(
            error.contains(part) && error.contains("Nothing is dropped"),
            "{sql}: {error}"
        );
        let content = driver.database_content("used_schema").await.unwrap();
        assert_eq!((content.tables, content.rows), (1, 1), "{sql}");
    }
    // What points the other way goes with it: a foreign key of the schema at a table outside, its view of that table
    let made = driver
        .run_query(
            "used_schema",
            "DROP SCHEMA user_schema CASCADE; CREATE SCHEMA user_schema;
             CREATE TABLE user_schema.target (id int PRIMARY KEY);
             CREATE TABLE used_schema.pointer (id int REFERENCES user_schema.target);
             CREATE VIEW used_schema.seen AS SELECT * FROM user_schema.target",
            false,
        )
        .await
        .unwrap();
    assert_eq!(made.error, None);
    driver
        .change_database("used_schema", DatabaseChange::Drop)
        .await
        .unwrap();
    let outside = driver.database_content("user_schema").await.unwrap();
    assert_eq!(outside.tables, 1);
    driver.close().await;
}

#[tokio::test]
async fn an_open_transaction_does_not_hold_the_drop_of_a_schema_for_ever() {
    let driver = test_schema(
        "held_schema",
        "CREATE TABLE held_schema.t (id int PRIMARY KEY)",
    )
    .await;
    driver
        .run_in_session("tab", "held_schema", "BEGIN; SELECT * FROM t", false)
        .await
        .unwrap();
    let error = driver
        .change_database("held_schema", DatabaseChange::Drop)
        .await;
    assert!(error.unwrap_err().contains("Another session uses it"));
    assert_eq!(
        driver.database_content("held_schema").await.unwrap().tables,
        1
    );
    driver.close_session("tab").await;
    driver
        .change_database("held_schema", DatabaseChange::Drop)
        .await
        .unwrap();
    driver.close().await;
}
