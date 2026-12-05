// Bismillah
//
// mysql.rs - Ozden DB v0.2
// THE TESTS OF THE MYSQL DRIVER on the test server of the project: ./tools/test-mysql.sh start (127.0.0.1:3307, the
// sample data of tools/sample-shop.sql). OZDEN_DB_TEST_MYSQL=host:port chooses another server with that data.
// A test that changes a row puts its value back; each test changes its own rows (the tests run at the same time).
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use ozden_db_core::{
    connect, CellEdit, CellValue, ConnectionSettings, Driver, ExportFormat, PageRequest, RowChange,
    Secrets, SshTrust, TableEdits,
};
use std::time::{Duration, Instant};

const DEFAULT_SERVER: &str = "127.0.0.1:3307";

fn settings() -> ConnectionSettings {
    let server =
        std::env::var("OZDEN_DB_TEST_MYSQL").unwrap_or_else(|_| DEFAULT_SERVER.to_string());
    let (host, port) = server
        .split_once(':')
        .expect("OZDEN_DB_TEST_MYSQL is host:port");
    ConnectionSettings {
        kind: "mysql".to_string(),
        host: host.to_string(),
        port: port.parse().expect("a port number"),
        user: "root".to_string(),
        database: String::new(),
        use_tls: false,
        ssh: None,
    }
}

async fn open() -> Box<dyn Driver> {
    match connect(&settings(), &Secrets::default(), &SshTrust::default()).await {
        Ok(driver) => driver,
        Err(error) => panic!(
            "The test server does not answer ({error}). Start it: ./tools/test-mysql.sh start"
        ),
    }
}

fn page(table: &str, filter: &str, offset: u64, limit: u64) -> PageRequest {
    PageRequest {
        database: "shop".to_string(),
        table: table.to_string(),
        filter: filter.to_string(),
        order_by: String::new(),
        descending: false,
        offset,
        limit,
    }
}

fn text(value: &CellValue) -> String {
    match value {
        CellValue::Text(text) => text.clone(),
        other => format!("{other:?}"),
    }
}

async fn name_of(driver: &dyn Driver, id: u32) -> String {
    let found = driver
        .table_page(&page("customers", &format!("id = {id}"), 0, 1))
        .await
        .unwrap();
    text(&found.rows[0][1])
}

fn updates(changes: Vec<RowChange>) -> TableEdits {
    TableEdits {
        updates: changes,
        ..TableEdits::default()
    }
}

fn edit(column: &str, value: &str) -> CellEdit {
    CellEdit {
        column: column.to_string(),
        value: Some(value.to_string()),
    }
}

fn name_change(id: &str, name: &str) -> RowChange {
    RowChange {
        key: vec![Some(id.to_string())],
        values: vec![CellEdit {
            column: "name".to_string(),
            value: Some(name.to_string()),
        }],
    }
}

#[tokio::test]
async fn it_connects_and_lists_the_databases_and_tables() {
    let driver = open().await;
    assert!(
        driver.server_version().starts_with('8'),
        "{}",
        driver.server_version()
    );
    let databases = driver.children(&[]).await.unwrap();
    assert!(databases
        .iter()
        .any(|node| node.name == "shop" && node.kind == "database"));
    let tables = driver.children(&["shop".to_string()]).await.unwrap();
    let kind_of = |name: &str| {
        tables
            .iter()
            .find(|node| node.name == name)
            .map(|node| node.kind.clone())
    };
    assert_eq!(kind_of("customers").as_deref(), Some("table"));
    assert_eq!(kind_of("recent_orders").as_deref(), Some("view"));
    assert_eq!(kind_of("odd `name").as_deref(), Some("table"));
    driver.close().await;
}

#[tokio::test]
async fn it_knows_which_tables_can_be_changed() {
    let driver = open().await;
    let customers = driver.table_info("shop", "customers").await.unwrap();
    assert_eq!(customers.key, vec!["id"]);
    assert!(customers.can_edit);
    assert_eq!(customers.columns[6].type_name, "decimal(12,2)");
    let items = driver.table_info("shop", "order_items").await.unwrap();
    assert_eq!(items.key, vec!["order_id", "product_id"]);
    let log = driver.table_info("shop", "log_lines").await.unwrap();
    assert!(!log.can_edit && log.read_only_reason.contains("primary key"));
    let view = driver.table_info("shop", "recent_orders").await.unwrap();
    assert!(!view.can_edit && view.kind == "view");
    assert!(driver.table_info("shop", "nothing").await.is_err());
    driver.close().await;
}

#[tokio::test]
async fn a_page_keeps_every_value_as_the_server_wrote_it() {
    let driver = open().await;
    let first = driver
        .table_page(&page("customers", "", 0, 100))
        .await
        .unwrap();
    assert_eq!(first.total, 1284);
    assert_eq!(first.rows.len(), 100);
    // id 5: a BIGINT UNSIGNED over 2^53; id 6: bytes; id 9: a NULL e-mail
    assert_eq!(text(&first.rows[4][7]), "9007199254740998");
    assert_eq!(
        first.rows[5][9],
        CellValue::Binary {
            binary: 8,
            hex: "89504E4700000006".to_string()
        }
    );
    assert_eq!(first.rows[8][2], CellValue::Null);
    assert_eq!(text(&first.rows[11][1]), "Ayşe Smith");
    let last = driver
        .table_page(&page("customers", "", 1200, 100))
        .await
        .unwrap();
    assert_eq!(last.rows.len(), 84);
    let izmir = driver
        .table_page(&page("customers", "city = 'İzmir' -- a note", 0, 10))
        .await
        .unwrap();
    assert_eq!(izmir.total, 129);
    assert!(driver
        .table_page(&page("customers", "1 = 1; DROP TABLE customers", 0, 10))
        .await
        .is_err());
    let odd = driver
        .table_page(&page("odd `name", "", 0, 10))
        .await
        .unwrap();
    assert_eq!(odd.info.columns[2].name, "<b>html</b>");
    assert_eq!(text(&odd.rows[0][2]), "<img src=x onerror=alert(1)>");
    driver.close().await;
}

#[tokio::test]
async fn changes_are_saved_and_a_lost_row_saves_nothing() {
    let driver = open().await;
    let before = name_of(driver.as_ref(), 3).await;
    let saved = driver
        .save_changes(
            "shop",
            "customers",
            &updates(vec![name_change("3", "Çanakkale")]),
        )
        .await
        .unwrap();
    assert_eq!(saved, 1);
    assert_eq!(name_of(driver.as_ref(), 3).await, "Çanakkale");
    // The second row is not there: the first change must be taken back
    let lost = driver
        .save_changes(
            "shop",
            "customers",
            &updates(vec![
                name_change("3", "Sinop"),
                name_change("999999", "Sinop"),
            ]),
        )
        .await;
    assert!(lost.is_err());
    assert_eq!(name_of(driver.as_ref(), 3).await, "Çanakkale");
    // The same value again still counts its row
    let same = driver
        .save_changes(
            "shop",
            "customers",
            &updates(vec![name_change("3", "Çanakkale")]),
        )
        .await;
    assert_eq!(same, Ok(1));
    driver
        .save_changes(
            "shop",
            "customers",
            &updates(vec![name_change("3", &before)]),
        )
        .await
        .unwrap();
    let log = driver
        .save_changes("shop", "log_lines", &updates(vec![name_change("1", "x")]))
        .await;
    assert!(log.is_err());
    driver.close().await;
}

#[tokio::test]
async fn the_structure_of_a_table_and_of_a_view() {
    let driver = open().await;
    let customers = driver.table_structure("shop", "customers").await.unwrap();
    assert_eq!(customers.columns.len(), 10);
    let id = &customers.columns[0];
    assert!(
        id.is_key && !id.is_nullable && id.extra.contains("auto_increment"),
        "{id:?}"
    );
    let active = customers
        .columns
        .iter()
        .find(|column| column.name == "is_active")
        .unwrap();
    assert_eq!(active.default_value.as_deref(), Some("1"));
    assert!(
        customers.create_sql.starts_with("CREATE TABLE `customers`"),
        "{}",
        customers.create_sql
    );
    assert!(
        customers.create_sql.contains("KEY `city` (`city`)"),
        "{}",
        customers.create_sql
    );
    let view = driver
        .table_structure("shop", "recent_orders")
        .await
        .unwrap();
    assert_eq!(view.kind, "view");
    assert!(
        view.create_sql.contains("VIEW `shop`.`recent_orders`"),
        "{}",
        view.create_sql
    );
    assert!(driver.table_structure("shop", "nothing").await.is_err());
    driver.close().await;
}

// WHY products: the other tests count the rows of customers, and the tests run at the same time
#[tokio::test]
async fn a_new_row_takes_the_defaults_and_a_deleted_row_goes() {
    let driver = open().await;
    let insert = TableEdits {
        inserts: vec![vec![
            edit("sku", "T-000001"),
            edit("title", "A test"),
            edit("price", "1.50"),
        ]],
        ..TableEdits::default()
    };
    assert_eq!(
        driver.save_changes("shop", "products", &insert).await,
        Ok(1)
    );
    let added = driver
        .table_page(&page("products", "sku = 'T-000001'", 0, 1))
        .await
        .unwrap();
    assert_eq!(added.total, 1);
    let column = |name: &str| {
        added
            .info
            .columns
            .iter()
            .position(|column| column.name == name)
            .unwrap()
    };
    assert_eq!(text(&added.rows[0][column("stock")]), "0");
    assert!(added.info.columns[column("id")].is_auto);
    assert_eq!(
        added.info.columns[column("stock")].default_value.as_deref(),
        Some("0")
    );
    let key = vec![Some(text(&added.rows[0][column("id")]))];
    // A new row without its title fails: the deletion before it must be taken back
    let failed = TableEdits {
        deletes: vec![key.clone()],
        inserts: vec![vec![edit("sku", "T-000002")]],
        ..TableEdits::default()
    };
    assert!(driver
        .save_changes("shop", "products", &failed)
        .await
        .is_err());
    let still = driver
        .table_page(&page("products", "sku = 'T-000001'", 0, 1))
        .await
        .unwrap();
    assert_eq!(still.total, 1);
    let delete = TableEdits {
        deletes: vec![key.clone()],
        ..TableEdits::default()
    };
    assert_eq!(
        driver.save_changes("shop", "products", &delete).await,
        Ok(1)
    );
    // The row is gone: deleting it again finds nothing and saves nothing
    assert!(driver
        .save_changes("shop", "products", &delete)
        .await
        .is_err());
    driver.close().await;
}

async fn export_table(driver: &dyn Driver, filter: &str, format: ExportFormat) -> (u64, String) {
    let mut out: Vec<u8> = Vec::new();
    let count = driver
        .export_table(&page("customers", filter, 0, 1), format, &mut out)
        .await
        .unwrap();
    (count, String::from_utf8(out).unwrap())
}

async fn export_query(driver: &dyn Driver, sql: &str) -> Result<(u64, String), String> {
    let mut out: Vec<u8> = Vec::new();
    let count = driver
        .export_query("shop", sql, ExportFormat::Sql, &mut out)
        .await?;
    Ok((count, String::from_utf8(out).unwrap()))
}

#[tokio::test]
async fn a_table_is_exported_whole_with_its_bytes() {
    let driver = open().await;
    let (count, csv) = export_table(driver.as_ref(), "city = 'İzmir'", ExportFormat::Csv).await;
    assert_eq!(count, 129);
    assert_eq!(csv.lines().count(), 130);
    assert!(csv.starts_with("\u{FEFF}id,name,email,city,created_at,is_active,balance,external_id,preferences,avatar\r\n"));
    assert!(csv.contains(",İzmir,"));
    let (count, csv) = export_table(driver.as_ref(), "id IN (6, 9)", ExportFormat::Csv).await;
    assert_eq!(count, 2);
    let rows: Vec<&str> = csv.lines().collect();
    assert!(rows[1].starts_with("6,") && rows[1].ends_with(",0x89504E4700000006"));
    assert!(rows[2].starts_with("9,") && rows[2].contains(",,"));
    let (_, sql) = export_table(driver.as_ref(), "id IN (5, 6)", ExportFormat::Sql).await;
    assert!(sql.contains("INSERT INTO `customers` (`id`, `name`, `email`, `city`, `created_at`, `is_active`, `balance`, `external_id`, `preferences`, `avatar`) VALUES\n(5, '"));
    assert!(sql.contains(", 9007199254740998, NULL, NULL),\n(6, '"));
    assert!(sql.trim_end().ends_with("X'89504E4700000006');"));
    driver.close().await;
}

#[tokio::test]
async fn a_query_is_exported_again_and_can_not_change_data() {
    let driver = open().await;
    let (count, sql) = export_query(
        driver.as_ref(),
        "SELECT id, name FROM customers WHERE id < 3;",
    )
    .await
    .unwrap();
    assert_eq!(count, 2);
    assert!(sql.contains("-- Exported by Ozden DB from a query"));
    assert!(sql.contains("INSERT INTO `customers` (`id`, `name`) VALUES\n(1, '"));
    let (count, sql) = export_query(
        driver.as_ref(),
        "SELECT city, COUNT(*) AS n FROM customers GROUP BY city",
    )
    .await
    .unwrap();
    assert_eq!(count, 10);
    assert!(sql.contains("INSERT INTO `result` (`city`, `n`) VALUES"));
    assert!(export_query(driver.as_ref(), "SELECT 1; SELECT 2")
        .await
        .is_err());
    assert!(export_query(driver.as_ref(), "DELETE FROM log_lines")
        .await
        .is_err());
    let changing = "WITH x AS (SELECT 1) UPDATE customers SET name = 'Changed' WHERE id = 1";
    assert!(export_query(driver.as_ref(), changing).await.is_err());
    assert_ne!(name_of(driver.as_ref(), 1).await, "Changed");
    driver.close().await;
}

#[tokio::test]
async fn a_query_gives_a_result_for_each_statement() {
    let driver = open().await;
    let run = driver
        .run_query(
            "shop",
            "SELECT 1 AS one; UPDATE products SET stock = stock WHERE id = 1; \
             SELECT city, COUNT(*) AS customers FROM customers GROUP BY city ORDER BY city",
        )
        .await
        .unwrap();
    assert_eq!(run.error, None);
    assert_eq!(run.results.len(), 3);
    assert_eq!(run.results[0].columns[0].name, "one");
    assert!(!run.results[1].has_rows);
    assert_eq!(run.results[1].affected_rows, 1);
    assert_eq!(run.results[2].row_count, 10);
    assert_eq!(run.results[2].columns[1].kind, "number");
    let failed = driver
        .run_query("shop", "SELECT 1; SELECT emial FROM customers")
        .await
        .unwrap();
    assert_eq!(failed.results.len(), 1);
    assert!(failed.error.unwrap().starts_with("Error 1054 (42S22)"));
    let many = driver
        .run_query("shop", "SELECT * FROM order_items")
        .await
        .unwrap();
    assert_eq!(many.results[0].rows.len(), 1000);
    assert_eq!(many.results[0].row_count, 6000);
    driver.close().await;
}

#[tokio::test]
async fn a_running_query_is_stopped() {
    let driver: std::sync::Arc<dyn Driver> = std::sync::Arc::from(open().await);
    let running = driver.clone();
    let started = Instant::now();
    let query = tokio::spawn(async move {
        running
            .run_query("shop", "SELECT SLEEP(5) FROM products LIMIT 2")
            .await
    });
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(
        driver.cancel_query().await.unwrap(),
        "a running query is found to stop"
    );
    let run = query.await.unwrap().unwrap();
    assert!(
        started.elapsed() < Duration::from_secs(4),
        "it ran {:?}",
        started.elapsed()
    );
    assert!(run.error.is_some(), "{:?}", run.results);
    assert!(
        !driver.cancel_query().await.unwrap(),
        "after it, no query runs"
    );
    driver.close().await;
}
