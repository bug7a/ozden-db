// Bismillah
//
// links.rs - Ozden DB v0.3
// THE FOREIGN KEYS on the test server of the project: the links of the sample tables (both sides), the rules of a
// delete (CASCADE, SET NULL) and of a key of a table that points at its own rows, and the condition Rust writes for a
// linked row: it finds exactly that row for a quote, a backslash, a letter of Turkish, a line break and bytes.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

mod common;

use common::{open, run_safely, safety_table, SAFETY_DATABASE};
use ozden_db_core::{CellValue, Driver, ForeignKey, PageRequest};

fn names_of(keys: &[ForeignKey]) -> Vec<String> {
    keys.iter().map(|key| key.name.clone()).collect()
}

#[tokio::test]
async fn the_links_of_the_sample_tables() {
    let driver = open().await;
    let orders = driver.table_info("shop", "orders").await.unwrap();
    assert_eq!(orders.foreign_keys.len(), 1);
    let key = &orders.foreign_keys[0];
    assert_eq!(key.name, "orders_customer");
    assert_eq!(
        (key.database.as_str(), key.table.as_str()),
        ("shop", "orders")
    );
    assert_eq!(key.columns, vec!["customer_id"]);
    assert_eq!(
        (
            key.referenced_database.as_str(),
            key.referenced_table.as_str()
        ),
        ("shop", "customers")
    );
    assert_eq!(key.referenced_columns, vec!["id"]);
    // WHY two: a key written without ON DELETE is NO ACTION in MySQL 8, RESTRICT in MariaDB (both refuse the delete)
    assert!(
        ["RESTRICT", "NO ACTION"].contains(&key.on_delete.as_str()),
        "{}",
        key.on_delete
    );
    assert_eq!(names_of(&orders.referenced_by), vec!["items_order"]);

    let customers = driver.table_info("shop", "customers").await.unwrap();
    assert!(customers.foreign_keys.is_empty());
    assert_eq!(names_of(&customers.referenced_by), vec!["orders_customer"]);
    let items = driver.table_info("shop", "order_items").await.unwrap();
    assert_eq!(
        names_of(&items.foreign_keys),
        vec!["items_order", "items_product"]
    );
    let view = driver.table_info("shop", "recent_orders").await.unwrap();
    assert!(view.foreign_keys.is_empty() && view.referenced_by.is_empty());
    driver.close().await;
}

#[tokio::test]
async fn the_keys_of_a_database_and_the_select_of_a_page() {
    let driver = open().await;
    let keys = driver.database_foreign_keys("shop").await.unwrap();
    // WHY sorted here: the server orders them by the collation of its information_schema (MariaDB puts orders before
    // order_items), and the order is no part of what the page needs
    let mut names = names_of(&keys);
    names.sort();
    assert_eq!(
        names,
        vec!["items_order", "items_product", "orders_customer"]
    );
    let key = keys
        .iter()
        .find(|key| key.name == "orders_customer")
        .unwrap();
    assert_eq!(
        (key.table.as_str(), key.referenced_table.as_str()),
        ("orders", "customers")
    );
    assert_eq!(
        (key.columns.clone(), key.referenced_columns.clone()),
        (vec!["customer_id".to_string()], vec!["id".to_string()])
    );
    assert!(driver
        .database_foreign_keys("no_such_database")
        .await
        .unwrap()
        .is_empty());

    let mut request = PageRequest {
        database: "shop".to_string(),
        table: "customers".to_string(),
        filter: "city = 'İzmir' -- the city".to_string(),
        order_by: "name".to_string(),
        descending: true,
        offset: 500,
        limit: 500,
        known_total: Some(1284),
        cancel_key: String::new(),
        skip_count: false,
        listed_for: None,
    };
    assert_eq!(
        driver.page_sql(&request).await.unwrap(),
        "SELECT *\nFROM `shop`.`customers`\nWHERE city = 'İzmir' -- the city\nORDER BY `name` DESC, `id` DESC\nLIMIT 500 OFFSET 500;"
    );
    request.filter = String::new();
    request.order_by = String::new();
    request.descending = false;
    request.offset = 0;
    assert_eq!(
        driver.page_sql(&request).await.unwrap(),
        "SELECT *\nFROM `shop`.`customers`\nORDER BY `id` ASC\nLIMIT 500;"
    );
    request.filter = "1; DROP TABLE customers".to_string();
    assert!(driver.page_sql(&request).await.is_err());
    driver.close().await;
}

/// The count of the rows of a table of the safety tests the condition finds
async fn count_of(driver: &dyn Driver, table: &str, filter: &str) -> u64 {
    let request = PageRequest {
        database: SAFETY_DATABASE.to_string(),
        table: table.to_string(),
        filter: filter.to_string(),
        order_by: String::new(),
        descending: false,
        offset: 0,
        limit: 10,
        known_total: None,
        cancel_key: String::new(),
        skip_count: false,
        listed_for: None,
    };
    let page = driver.table_page(&request).await.unwrap();
    page.total
}

async fn all_values(driver: &dyn Driver, table: &str, column: &str) -> Vec<CellValue> {
    let sql = format!("SELECT `{column}` FROM `{table}`");
    let run = run_safely(driver, &sql).await;
    run.results[0]
        .rows
        .iter()
        .map(|row| row[0].clone())
        .collect()
}

#[tokio::test]
async fn a_link_finds_its_row_and_says_what_a_delete_does() {
    let opened = open().await;
    let driver = opened.as_ref();
    // WHY safety_table: it makes the database of the tests when it is not there yet
    safety_table(driver, "links_holder", "InnoDB").await;
    let made = run_safely(
        driver,
        "DROP TABLE IF EXISTS link_child, link_parent, link_bytes; \
         CREATE TABLE link_parent (code VARCHAR(20) PRIMARY KEY); \
         INSERT INTO link_parent VALUES ('plain'), ('it''s'), ('a\\\\b'), ('İzmir'), (CONCAT('two', CHAR(10), 'lines')), ('a;b'); \
         CREATE TABLE link_child (id INT PRIMARY KEY, code VARCHAR(20) NULL, parent_id INT NULL, \
         CONSTRAINT child_code FOREIGN KEY (code) REFERENCES link_parent (code) ON DELETE CASCADE ON UPDATE CASCADE, \
         CONSTRAINT child_parent FOREIGN KEY (parent_id) REFERENCES link_child (id) ON DELETE SET NULL); \
         INSERT INTO link_child SELECT ROW_NUMBER() OVER (), code, NULL FROM link_parent; \
         CREATE TABLE link_bytes (b VARBINARY(4) PRIMARY KEY); \
         INSERT INTO link_bytes VALUES (X'00FF'), (X'27'), (X'5C00'), (X'')",
    )
    .await;
    assert_eq!(made.error, None);

    let codes = all_values(driver, "link_parent", "code").await;
    assert_eq!(codes.len(), 6);
    let code = vec!["code".to_string()];
    for value in &codes {
        let filter = driver
            .row_filter(&code, std::slice::from_ref(value))
            .unwrap();
        assert_eq!(
            count_of(driver, "link_parent", &filter).await,
            1,
            "{filter}"
        );
        assert_eq!(count_of(driver, "link_child", &filter).await, 1, "{filter}");
    }
    let bytes = all_values(driver, "link_bytes", "b").await;
    assert_eq!(bytes.len(), 4);
    for value in &bytes {
        assert!(matches!(value, CellValue::Binary { .. }), "{value:?}");
        let filter = driver
            .row_filter(&["b".to_string()], std::slice::from_ref(value))
            .unwrap();
        assert_eq!(count_of(driver, "link_bytes", &filter).await, 1, "{filter}");
    }

    let child = driver
        .table_info(SAFETY_DATABASE, "link_child")
        .await
        .unwrap();
    assert_eq!(
        names_of(&child.foreign_keys),
        vec!["child_code", "child_parent"]
    );
    assert_eq!(child.foreign_keys[0].on_delete, "CASCADE");
    assert_eq!(child.foreign_keys[0].on_update, "CASCADE");
    // WHY in both lists: a key of the table that points at its own rows
    assert_eq!(names_of(&child.referenced_by), vec!["child_parent"]);
    assert_eq!(child.referenced_by[0].on_delete, "SET NULL");
    let parent = driver
        .table_info(SAFETY_DATABASE, "link_parent")
        .await
        .unwrap();
    assert!(parent.foreign_keys.is_empty());
    assert_eq!(names_of(&parent.referenced_by), vec!["child_code"]);

    run_safely(
        driver,
        "DROP TABLE link_child, link_parent, link_bytes, links_holder",
    )
    .await;
    opened.close().await;
}
