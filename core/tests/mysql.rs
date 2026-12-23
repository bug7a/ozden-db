// Bismillah
//
// mysql.rs - Ozden DB v0.3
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

mod common;
#[path = "common/conditions.rs"]
mod conditions;
#[path = "common/offered.rs"]
mod offered;

use common::{n_of, open, run_safely, safety_table, SAFETY_DATABASE};
use ozden_db_core::{
    BytesStart, CellEdit, CellRequest, CellValue, Driver, ExportFormat, PageRequest, RowChange,
    TableEdits,
};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn page(table: &str, filter: &str, offset: u64, limit: u64) -> PageRequest {
    PageRequest {
        database: "shop".to_string(),
        table: table.to_string(),
        filter: filter.to_string(),
        order_by: String::new(),
        descending: false,
        offset,
        limit,
        known_total: None,
        cancel_key: String::new(),
        skip_count: false,
        listed_for: None,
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
        ..Default::default()
    }
}

fn name_change(id: &str, name: &str) -> RowChange {
    RowChange {
        key: vec![Some(id.to_string())],
        values: vec![CellEdit {
            column: "name".to_string(),
            value: Some(name.to_string()),
            ..Default::default()
        }],
        old: Vec::new(),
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

fn bytes_change(id: &str, value: CellEdit, old: CellEdit) -> TableEdits {
    updates(vec![RowChange {
        key: vec![Some(id.to_string())],
        values: vec![value],
        old: vec![old],
    }])
}

// WHY the row 7: each test changes its own rows; the value is put back at the end
#[tokio::test]
async fn a_file_is_written_into_a_cell_of_bytes_and_read_back_whole() {
    let driver = open().await;
    let found = driver
        .table_page(&page("customers", "id = 7", 0, 1))
        .await
        .unwrap();
    let place = found
        .info
        .columns
        .iter()
        .position(|column| column.name == "avatar")
        .unwrap();
    let original = match &found.rows[0][place] {
        CellValue::Null => None,
        CellValue::Binary { binary, hex } => {
            let start = BytesStart {
                binary: *binary as u64,
                hex: hex.clone(),
            };
            let cell = CellRequest {
                key: vec![Some("7".to_string())],
                column: "avatar".to_string(),
                bytes_start: start,
            };
            Some(driver.cell_bytes("shop", "customers", &cell).await.unwrap())
        }
        other => panic!("{other:?}"),
    };
    // WHY 48: the column is VARBINARY(64)
    let file: Vec<u8> = (0..48).collect();
    let written = bytes_change(
        "7",
        file_edit("avatar", &file),
        read_bytes("avatar", original.as_deref()),
    );
    assert_eq!(
        driver.save_changes("shop", "customers", &written).await,
        Ok(1)
    );
    assert_eq!(
        driver
            .cell_bytes("shop", "customers", &cell_of("7", "avatar", &file))
            .await,
        Ok(file.clone())
    );
    // a value read before: another size, or the same size with other first bytes, is not written over
    let mut same_size = file.clone();
    same_size[3] = 200;
    for stale in [vec![1u8; 5], same_size] {
        let edits = bytes_change(
            "7",
            file_edit("avatar", &[9]),
            read_bytes("avatar", Some(&stale)),
        );
        let error = driver
            .save_changes("shop", "customers", &edits)
            .await
            .unwrap_err();
        assert!(
            error.starts_with("Another session changed avatar of the row id = 7"),
            "{error}"
        );
        let error = driver
            .cell_bytes("shop", "customers", &cell_of("7", "avatar", &stale))
            .await
            .unwrap_err();
        assert!(
            error.starts_with("Another session changed avatar"),
            "{error}"
        );
    }
    let again = bytes_change(
        "7",
        file_edit("avatar", &file),
        read_bytes("avatar", Some(&file)),
    );
    let sql = driver.save_sql("shop", "customers", &again).await.unwrap();
    assert!(
        sql.contains(&format!("`avatar` = X'{}", shown_start(&file))),
        "{sql}"
    );
    assert!(sql.contains("LENGTH(`avatar`) = "), "{sql}");
    // a text into bytes, bytes into a text, a file the app keeps no more
    let text_into_bytes = bytes_change("7", edit("avatar", "x"), read_bytes("avatar", None));
    assert!(driver
        .save_changes("shop", "customers", &text_into_bytes)
        .await
        .is_err());
    let bytes_into_text = bytes_change("7", file_edit("name", &file), edit("name", "x"));
    let error = driver
        .save_changes("shop", "customers", &bytes_into_text)
        .await
        .unwrap_err();
    assert!(error.contains("does not hold bytes"), "{error}");
    let mut gone = file_edit("avatar", &file);
    gone.bytes = None;
    let error = driver
        .save_changes(
            "shop",
            "customers",
            &bytes_change("7", gone, read_bytes("avatar", Some(&file))),
        )
        .await
        .unwrap_err();
    assert!(
        error.starts_with("A file chosen for a cell is no longer kept"),
        "{error}"
    );
    let back = match &original {
        Some(bytes) => file_edit("avatar", bytes),
        None => CellEdit {
            column: "avatar".to_string(),
            ..Default::default()
        },
    };
    let put_back = bytes_change("7", back, read_bytes("avatar", Some(&file)));
    assert_eq!(
        driver.save_changes("shop", "customers", &put_back).await,
        Ok(1)
    );
    driver.close().await;
}

#[tokio::test]
async fn it_connects_and_lists_the_databases_and_tables() {
    let driver = open().await;
    // WHY MariaDB too: the servers job of CI runs these tests on MariaDB 10.11 and 11.4 (its version reads 11.4.x-MariaDB)
    let version = driver.server_version();
    assert!(
        version.starts_with('8') || version.to_lowercase().contains("mariadb"),
        "{version}"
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
async fn the_list_of_a_foreign_key_finds_a_part_of_a_key_or_a_name() {
    let driver = open().await;
    let columns = vec!["id".to_string(), "name".to_string()];
    let mut search = page("customers", "", 0, 5);
    search.skip_count = true;
    search.limit = 5;
    // The case is not counted; a % of the text is a letter (no name or id has one)
    search.filter = driver.search_filter(&columns, "zEyNeP").unwrap();
    let page = driver.table_page(&search).await.unwrap();
    let names: Vec<String> = page.rows.iter().map(|row| text(&row[1])).collect();
    assert!(
        !names.is_empty() && names.iter().all(|name| name.contains("Zeynep")),
        "{names:?}"
    );
    assert_eq!(page.total, page.rows.len() as u64, "skip_count: no COUNT");
    search.filter = driver.search_filter(&columns, "100%").unwrap();
    assert!(driver.table_page(&search).await.unwrap().rows.is_empty());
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
    // An ENUM column says its values, in their order (the list of a cell); other columns none
    let orders = driver.table_info("shop", "orders").await.unwrap();
    let status = orders
        .columns
        .iter()
        .find(|column| column.name == "status")
        .unwrap();
    assert_eq!(status.choices, vec!["new", "paid", "sent", "cancelled"]);
    assert!(customers
        .columns
        .iter()
        .all(|column| column.choices.is_empty()));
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
    (count.rows, String::from_utf8(out).unwrap())
}

async fn export_query(driver: &dyn Driver, sql: &str) -> Result<(u64, String), String> {
    let mut out: Vec<u8> = Vec::new();
    let count = driver
        .export_query("", "shop", sql, ExportFormat::Sql, &mut out)
        .await?;
    Ok((count.rows, String::from_utf8(out).unwrap()))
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
    assert!(sql.contains("X'89504E4700000006');\n"));
    assert!(sql
        .trim_end()
        .ends_with("SET SESSION time_zone = @OZDEN_DB_TIME_ZONE;"));
    driver.close().await;
}

/// A JSON whose column would keep another number (a DOUBLE) is not saved; a whole number of 64 bits and a number in a
/// text are kept. MariaDB keeps a JSON as its text: there all of them are saved
#[tokio::test]
async fn a_json_whose_number_would_change_is_not_saved() {
    let opened = open().await;
    let driver = opened.as_ref();
    let is_mariadb = driver.server_version().to_lowercase().contains("mariadb");
    safety_table(driver, "json_numbers", "InnoDB").await;
    let made = run_safely(
        driver,
        "DROP TABLE json_numbers; CREATE TABLE json_numbers (id INT PRIMARY KEY, doc JSON); \
         INSERT INTO json_numbers VALUES (1, '{}')",
    )
    .await;
    assert_eq!(made.error, None);
    let save = async |doc: &str| {
        let edits = updates(vec![RowChange {
            key: vec![Some("1".to_string())],
            values: vec![edit("doc", doc)],
            old: Vec::new(),
        }]);
        driver
            .save_changes(SAFETY_DATABASE, "json_numbers", &edits)
            .await
    };
    let changed = save(r#"{"n": 123456789.123456789}"#).await;
    if is_mariadb {
        assert_eq!(changed, Ok(1));
    } else {
        let error = changed.unwrap_err();
        assert!(
            error.contains("keeps the number 123456789.123456789 as 123456789.12345679"),
            "{error}"
        );
    }
    let inserts = TableEdits {
        inserts: vec![vec![
            edit("id", "2"),
            edit("doc", "[0.1, 1.000000000000000000001]"),
        ]],
        ..TableEdits::default()
    };
    let inserted = driver
        .save_changes(SAFETY_DATABASE, "json_numbers", &inserts)
        .await;
    assert_eq!(inserted.is_ok(), is_mariadb, "{inserted:?}");
    for kept in [
        r#"{"n": 9007199254740993, "s": "123456789.123456789", "m": -9223372036854775808}"#,
        r#"{"n": 0.1, "e": 1.5e300}"#,
    ] {
        assert_eq!(save(kept).await, Ok(1), "{kept}");
    }
    run_safely(driver, "DROP TABLE json_numbers").await;
    opened.close().await;
}

/// A value the server would take for another one is not saved: a JSON with a key written twice (one of its values would
/// be lost), a number an ENUM or a SET takes for a place in its list. A number that is a value of the list is written
#[tokio::test]
async fn a_value_its_column_would_change_is_not_saved() {
    let opened = open().await;
    let driver = opened.as_ref();
    let is_mariadb = driver.server_version().to_lowercase().contains("mariadb");
    safety_table(driver, "kept_values", "InnoDB").await;
    let made = run_safely(
        driver,
        "DROP TABLE kept_values; CREATE TABLE kept_values (id INT PRIMARY KEY, doc JSON, \
         state ENUM('new','done'), size ENUM('2','1'), flags SET('a','b','c')); \
         INSERT INTO kept_values VALUES (1, '{}', 'new', '2', 'c')",
    )
    .await;
    assert_eq!(made.error, None);
    let save = async |column: &str, value: &str| {
        let edits = updates(vec![RowChange {
            key: vec![Some("1".to_string())],
            values: vec![edit(column, value)],
            old: Vec::new(),
        }]);
        driver
            .save_changes(SAFETY_DATABASE, "kept_values", &edits)
            .await
    };
    for (column, value, reason) in [
        ("state", "2", "none of its values (new, done)"),
        ("state", "0", "none of its values"),
        ("state", "NEW", "none of its values"),
        ("flags", "a,a", "keeps a once"),
        ("flags", "3", "3 is none of its values (a, b, c)"),
    ] {
        let error = save(column, value).await.unwrap_err();
        assert!(error.contains(reason), "{error}");
    }
    let twice = save("doc", r#"{"status": "pending", "status": "shipped"}"#).await;
    if is_mariadb {
        assert_eq!(twice, Ok(1));
    } else {
        let error = twice.unwrap_err();
        assert!(error.contains("the key \"status\""), "{error}");
    }
    for (column, value) in [
        ("state", "done"),
        ("size", "1"),
        ("flags", "a,b"),
        ("doc", r#"[{"a": 1}, {"a": 2}]"#),
    ] {
        assert_eq!(save(column, value).await, Ok(1), "{column} {value}");
    }
    let kept = run_safely(
        driver,
        "SELECT CONCAT_WS(' ', state, size, flags) FROM kept_values",
    )
    .await;
    assert_eq!(text(&kept.results[0].rows[0][0]), "done 1 a,b");
    run_safely(driver, "DROP TABLE kept_values").await;
    opened.close().await;
}

/// A 0 typed as the id of a new row is written as 0, not as the next number (the row would get another id than the
/// one given); a row with no id gets the next number, and Show SQL writes the mode that keeps the 0
#[tokio::test]
async fn a_zero_given_as_the_id_of_a_new_row_is_kept() {
    let opened = open().await;
    let driver = opened.as_ref();
    safety_table(driver, "zero_ids", "InnoDB").await;
    let made = run_safely(
        driver,
        "DROP TABLE zero_ids; CREATE TABLE zero_ids (id INT AUTO_INCREMENT PRIMARY KEY, v VARCHAR(9)); \
         INSERT INTO zero_ids VALUES (17, 'last')",
    )
    .await;
    assert_eq!(made.error, None);
    let added = |row: Vec<CellEdit>| TableEdits {
        inserts: vec![row],
        ..TableEdits::default()
    };
    let with_zero = added(vec![edit("id", "0"), edit("v", "zero")]);
    let without_id = added(vec![edit("v", "next")]);
    for edits in [&with_zero, &without_id] {
        let saved = driver
            .save_changes(SAFETY_DATABASE, "zero_ids", edits)
            .await;
        assert_eq!(saved, Ok(1));
    }
    let ids = run_safely(
        driver,
        "SELECT GROUP_CONCAT(id, '=', v ORDER BY id) FROM zero_ids",
    )
    .await;
    assert_eq!(text(&ids.results[0].rows[0][0]), "0=zero,17=last,18=next");
    let mut shows_mode = Vec::new();
    for edits in [&with_zero, &without_id] {
        let sql = driver
            .save_sql(SAFETY_DATABASE, "zero_ids", edits)
            .await
            .unwrap();
        shows_mode.push(sql.contains("NO_AUTO_VALUE_ON_ZERO"));
    }
    assert_eq!(shows_mode, [true, false]);
    run_safely(driver, "DROP TABLE zero_ids").await;
    opened.close().await;
}

/// A FLOAT shows, exports and comes back with all its digits (the text protocol writes 6: 16777217 as 16777200)
#[tokio::test]
async fn a_float_keeps_its_digits_in_the_grid_and_the_file() {
    let opened = open().await;
    let driver = opened.as_ref();
    safety_table(driver, "floats", "InnoDB").await;
    let made = run_safely(
        driver,
        "DROP TABLE floats; CREATE TABLE floats (id INT PRIMARY KEY, f FLOAT, g FLOAT(7,4)); \
         INSERT INTO floats VALUES (1, 1.23456789, 1.23456789), (2, 16777217, 0.5), (3, 1e-7, NULL), (4, 3.4e38, 2)",
    )
    .await;
    assert_eq!(made.error, None);
    let mut request = page("floats", "", 0, 10);
    request.database = SAFETY_DATABASE.to_string();
    let found = driver.table_page(&request).await.unwrap();
    let shown: Vec<String> = found.rows.iter().map(|row| text(&row[1])).collect();
    assert_eq!(shown, ["1.2345679", "16777216", "0.0000001", "3.4e38"]);
    assert_eq!(text(&found.rows[0][2]), "1.2346");
    let read =
        "SELECT GROUP_CONCAT(id, ':', f * 1E0, ':', IFNULL(g * 1E0, '-') ORDER BY id) FROM floats";
    let before = run_safely(driver, read).await;
    for format in [ExportFormat::Sql, ExportFormat::Csv] {
        let mut out: Vec<u8> = Vec::new();
        driver
            .export_table(&request, format, &mut out)
            .await
            .unwrap();
        let file = String::from_utf8(out).unwrap();
        assert!(
            file.contains("16777216") && !file.contains("16777200"),
            "{file}"
        );
        if format != ExportFormat::Sql {
            continue;
        }
        let deleted = driver
            .run_query(SAFETY_DATABASE, "DELETE FROM floats", true)
            .await
            .unwrap();
        assert_eq!(deleted.error, None);
        let run = run_safely(driver, &file).await;
        assert_eq!(run.error, None, "{file}");
        assert_eq!(
            run_safely(driver, read).await.results[0].rows,
            before.results[0].rows
        );
    }
    run_safely(driver, "DROP TABLE floats").await;
    opened.close().await;
}

/// An SQL file puts the same moments in a TIMESTAMP when it runs in another time zone (a SET of a tab, another
/// server), and the same text in a DATETIME; the tab that exported keeps its zone
#[tokio::test]
async fn an_sql_file_keeps_its_moments_in_another_time_zone() {
    let opened = open().await;
    let driver = opened.as_ref();
    safety_table(driver, "moments", "InnoDB").await;
    let made = run_safely(
        driver,
        "DROP TABLE moments; CREATE TABLE moments (id INT PRIMARY KEY, at TIMESTAMP(6) NULL, seen DATETIME(6)); \
         SET time_zone = '+03:00'; \
         INSERT INTO moments VALUES (1, '2026-12-11 12:34:56.654321', '2026-12-11 12:34:56.654321'), (2, NULL, NULL)",
    )
    .await;
    assert_eq!(made.error, None);
    let read = "SELECT GROUP_CONCAT(id, ':', IFNULL(UNIX_TIMESTAMP(at), '-'), ':', IFNULL(seen, '-') ORDER BY id) \
                FROM moments";
    let before = run_safely(driver, read).await;
    let in_tab = async |session: &str, sql: &str| {
        let run = driver
            .run_in_session(session, SAFETY_DATABASE, sql, false)
            .await
            .unwrap();
        assert_eq!(run.error, None, "{sql}");
        run
    };
    in_tab("east", "SET time_zone = '+03:00'").await;
    in_tab("west", "SET time_zone = '-05:00'").await;
    let mut from_query: Vec<u8> = Vec::new();
    driver
        .export_query(
            "east",
            SAFETY_DATABASE,
            "SELECT * FROM moments",
            ExportFormat::Sql,
            &mut from_query,
        )
        .await
        .unwrap();
    let mut request = page("moments", "", 0, 10);
    request.database = SAFETY_DATABASE.to_string();
    let mut from_table: Vec<u8> = Vec::new();
    driver
        .export_table(&request, ExportFormat::Sql, &mut from_table)
        .await
        .unwrap();
    for out in [from_query, from_table] {
        let file = String::from_utf8(out).unwrap();
        let deleted = driver
            .run_query(SAFETY_DATABASE, "DELETE FROM moments", true)
            .await
            .unwrap();
        assert_eq!(deleted.error, None);
        in_tab("west", &file).await;
        assert_eq!(
            run_safely(driver, read).await.results[0].rows,
            before.results[0].rows,
            "{file}"
        );
    }
    // The rows of a condition on a moment: the ones the grid shows, whose days are the ones of its session (a server
    // in UTC shows no difference)
    let more = "INSERT INTO moments VALUES (3, '2026-12-11 01:15:00', NULL), (4, '2026-12-11 23:30:00.5', NULL), \
                (5, '2026-12-12 01:15:00', NULL)";
    assert_eq!(run_safely(driver, more).await.error, None);
    let mut of_day = page("moments", "at >= '2026-12-11' AND at < '2026-12-12'", 0, 10);
    of_day.database = SAFETY_DATABASE.to_string();
    let shown = driver.table_page(&of_day).await.unwrap().rows;
    assert_eq!(shown.len(), 3);
    let mut day: Vec<u8> = Vec::new();
    driver
        .export_table(&of_day, ExportFormat::Sql, &mut day)
        .await
        .unwrap();
    let day = String::from_utf8(day).unwrap();
    let moments = "SELECT id, UNIX_TIMESTAMP(at) FROM moments WHERE id IN (1, 3, 4) ORDER BY id";
    let before = run_safely(driver, moments).await.results[0].rows.clone();
    driver
        .run_query(SAFETY_DATABASE, "DELETE FROM moments", true)
        .await
        .unwrap();
    in_tab("west", &day).await;
    let all = run_safely(driver, "SELECT COUNT(*) FROM moments").await;
    assert_eq!(all.results[0].rows[0][0], CellValue::Text("3".to_string()));
    let after = run_safely(driver, moments).await.results[0].rows.clone();
    assert_eq!(after, before, "{day}");
    // A query of a tab: the rows its result shows, in the zone of the tab; a zero date, and the hour a summer time ends
    // with (it comes twice: two moments of one text)
    let odd = "SET SESSION sql_mode = ''; SET time_zone = '+00:00'; DELETE FROM moments WHERE id > 0; \
               INSERT INTO moments VALUES (1, '2026-12-10 20:59:59', NULL), (2, '2026-12-10 21:00:00', NULL), \
               (3, '2026-12-11 20:59:59.25', NULL), (4, '2026-12-11 21:00:00', NULL), (5, 0, NULL), \
               (6, '2026-10-25 00:30:00', NULL), (7, '2026-10-25 01:30:00', NULL), (8, NULL, NULL)";
    assert_eq!(run_safely(driver, odd).await.error, None);
    let moments = "SELECT id, UNIX_TIMESTAMP(at) FROM moments ORDER BY id";
    for (query, ids) in [
        (
            "SELECT * FROM moments WHERE DATE(at) = '2026-12-11' -- the day",
            "2 3",
        ),
        (
            "(SELECT id, at, seen FROM moments WHERE id > 4) ORDER BY id",
            "5 6 7 8",
        ),
    ] {
        let run = in_tab("east", query).await;
        let shown: Vec<String> = run.results[0]
            .rows
            .iter()
            .map(|row| text(&row[0]).to_string())
            .collect();
        assert_eq!(shown.join(" "), ids, "{query}");
        let all = run_safely(driver, moments).await.results[0].rows.clone();
        let mut out: Vec<u8> = Vec::new();
        driver
            .export_query("east", SAFETY_DATABASE, query, ExportFormat::Sql, &mut out)
            .await
            .unwrap();
        let file = String::from_utf8(out).unwrap();
        let copy = "DROP TABLE IF EXISTS moments_copy; CREATE TABLE moments_copy LIKE moments";
        assert_eq!(run_safely(driver, copy).await.error, None);
        in_tab("west", &file.replace("`moments`", "`moments_copy`")).await;
        let copied = run_safely(
            driver,
            "SELECT id, UNIX_TIMESTAMP(at) FROM moments_copy ORDER BY id",
        )
        .await;
        let expected: Vec<_> = all
            .into_iter()
            .filter(|row| ids.split(' ').any(|id| id == text(&row[0])))
            .collect();
        assert_eq!(copied.results[0].rows, expected, "{file}");
    }
    let zones = in_tab("east", "SELECT @@SESSION.time_zone").await;
    assert_eq!(
        zones.results[0].rows[0][0],
        CellValue::Text("+03:00".to_string())
    );
    let zones = in_tab("west", "SELECT @@SESSION.time_zone").await;
    assert_eq!(
        zones.results[0].rows[0][0],
        CellValue::Text("-05:00".to_string())
    );
    driver.close_session("east").await;
    driver.close_session("west").await;
    run_safely(driver, "DROP TABLE moments, moments_copy").await;
    opened.close().await;
}

/// A statement run again after a change of its table: the library keeps a statement with the types its columns had
#[tokio::test]
async fn an_sql_file_of_a_query_has_the_columns_of_now() {
    let opened = open().await;
    let driver = opened.as_ref();
    let made = "DROP TABLE IF EXISTS moved_columns, moved_copy; \
                CREATE TABLE moved_columns (id INT PRIMARY KEY, buy INT, sell INT, seen DATETIME(6), made TIMESTAMP NULL); \
                SET time_zone = '+03:00'; \
                INSERT INTO moved_columns VALUES (1, 12, 23, '2026-12-13 03:30:00.123456', '2026-12-13 04:00:00')";
    assert_eq!(run_safely(driver, made).await.error, None);
    let query = "SELECT * FROM moved_columns";
    let in_tab = async |sql: &str| {
        let run = driver
            .run_in_session("moved", SAFETY_DATABASE, sql, true)
            .await
            .unwrap();
        assert_eq!(run.error, None, "{sql}");
        run
    };
    in_tab("SET time_zone = '+03:00'").await;
    let export = async |query: &str| {
        let mut out: Vec<u8> = Vec::new();
        driver
            .export_query("moved", SAFETY_DATABASE, query, ExportFormat::Sql, &mut out)
            .await
            .map(|_| String::from_utf8(out).unwrap())
    };
    in_tab(query).await;
    export(query).await.unwrap();
    for change in ["MODIFY buy INT AFTER sell", "MODIFY seen TIMESTAMP(6) NULL"] {
        in_tab(&format!("ALTER TABLE moved_columns {change}")).await;
        in_tab(query).await;
        let file = export(query).await.unwrap();
        in_tab("DROP TABLE IF EXISTS moved_copy; CREATE TABLE moved_copy LIKE moved_columns").await;
        in_tab(&file.replace("`moved_columns`", "`moved_copy`")).await;
        let read = |table: &str| {
            format!(
                "SELECT buy, sell, seen, UNIX_TIMESTAMP(seen), UNIX_TIMESTAMP(made) FROM {table}"
            )
        };
        let copied = in_tab(&read("moved_copy")).await.results[0].rows.clone();
        let there = in_tab(&read("moved_columns")).await.results[0].rows.clone();
        assert_eq!(copied, there, "{change}: {file}");
    }
    // What can not be turned into UTC is refused, not written as it is shown
    let error = export("SHOW TABLE STATUS LIKE 'moved_columns'").await;
    let is_moment = in_tab("SHOW TABLE STATUS LIKE 'moved_columns'")
        .await
        .results[0]
        .columns
        .iter()
        .any(|column| column.type_name.to_lowercase().starts_with("timestamp"));
    assert_eq!(error.is_err(), is_moment, "{error:?}");
    driver.close_session("moved").await;
    run_safely(driver, "DROP TABLE moved_columns, moved_copy").await;
    opened.close().await;
}

/// The hour the summer time ends with comes twice. A table gives the moments of both; a query does not tell them apart,
/// so its SQL file is refused
#[tokio::test]
async fn an_hour_that_comes_twice_is_not_written_as_one() {
    let opened = open().await;
    let driver = opened.as_ref();
    let made = "DROP TABLE IF EXISTS twice, twice_copy; CREATE TABLE twice (id INT PRIMARY KEY, at TIMESTAMP(6) NULL); \
                SET time_zone = '+00:00'; \
                INSERT INTO twice VALUES (1, '2015-11-08 00:30:00.123456'), (2, '2015-11-08 01:30:00.123456'), \
                                         (3, '2015-11-08 05:00:00'), (4, NULL)";
    assert_eq!(run_safely(driver, made).await.error, None);
    // (a server knows the zones by their names only when they are loaded into it; the zone of the author's computer is one)
    let mut zone = "";
    for name in ["Europe/Istanbul", "SYSTEM"] {
        let sql =
            format!("SET time_zone = '{name}'; SELECT COUNT(DISTINCT CAST(at AS CHAR)) FROM twice");
        let run = driver.run_query(SAFETY_DATABASE, &sql, true).await.unwrap();
        let count = run.results.last().map(|result| result.rows.clone());
        if run.error.is_none() && count == Some(vec![vec![CellValue::Text("2".to_string())]]) {
            zone = name;
            break;
        }
    }
    if zone.is_empty() {
        eprintln!("SKIPPED: the server knows no zone with a summer time");
        run_safely(driver, "DROP TABLE twice").await;
        opened.close().await;
        return;
    }
    let in_tab = async |sql: &str| {
        let run = driver
            .run_in_session("twice", SAFETY_DATABASE, sql, true)
            .await
            .unwrap();
        assert_eq!(run.error, None, "{sql}");
    };
    in_tab(&format!("SET time_zone = '{zone}'")).await;
    let export = async |query: &str, format: ExportFormat| {
        let mut out: Vec<u8> = Vec::new();
        driver
            .export_query("twice", SAFETY_DATABASE, query, format, &mut out)
            .await
            .map(|_| String::from_utf8(out).unwrap())
    };
    let error = export("SELECT * FROM twice ORDER BY at", ExportFormat::Sql)
        .await
        .unwrap_err();
    assert!(
        error.contains("2015-11-08 03:30:00.123456 twice"),
        "{error}"
    );
    let csv = export("SELECT * FROM twice", ExportFormat::Csv).await;
    assert_eq!(csv.unwrap().matches("03:30:00.123456").count(), 2);
    let rest = export("SELECT * FROM twice WHERE id > 2", ExportFormat::Sql).await;
    assert!(rest.unwrap().contains("(3, '2015-11-08 05:00:00.000000'"));
    let mut request = page("twice", "", 0, 10);
    request.database = SAFETY_DATABASE.to_string();
    let mut out: Vec<u8> = Vec::new();
    driver
        .export_table(&request, ExportFormat::Sql, &mut out)
        .await
        .unwrap();
    let file = String::from_utf8(out).unwrap();
    for moment in ["00:30:00.123456", "01:30:00.123456"] {
        assert!(file.contains(moment), "{file}");
    }
    driver.close_session("twice").await;
    run_safely(driver, "DROP TABLE twice").await;
    opened.close().await;
}

/// An SQL file run in a session of NO_BACKSLASH_ESCAPES gives the same texts back (its escapes are read as escapes),
/// keeps a 0 of an AUTO_INCREMENT column, and leaves the session its own sql_mode
#[tokio::test]
async fn an_sql_file_reads_the_same_in_any_sql_mode() {
    let opened = open().await;
    let driver = opened.as_ref();
    safety_table(driver, "sql_file", "InnoDB").await;
    let made = run_safely(
        driver,
        "DROP TABLE sql_file; \
         CREATE TABLE sql_file (id INT PRIMARY KEY AUTO_INCREMENT, note TEXT); \
         INSERT INTO sql_file VALUES (5, CONCAT('a', CHAR(13), CHAR(10), 'b', CHAR(92), 'c''d', CHAR(9), 'e')); \
         SET SESSION sql_mode = CONCAT(@@SESSION.sql_mode, ',NO_AUTO_VALUE_ON_ZERO'); \
         INSERT INTO sql_file VALUES (0, 'zero')",
    )
    .await;
    assert_eq!(made.error, None);
    let read = "SELECT GROUP_CONCAT(id, ':', HEX(note) ORDER BY id) FROM sql_file";
    let before = run_safely(driver, read).await;
    let mut request = page("sql_file", "", 0, 1);
    request.database = SAFETY_DATABASE.to_string();
    let mut out: Vec<u8> = Vec::new();
    driver
        .export_table(&request, ExportFormat::Sql, &mut out)
        .await
        .unwrap();
    let file = String::from_utf8(out).unwrap();
    let deleted = driver
        .run_query(SAFETY_DATABASE, "DELETE FROM sql_file", true)
        .await
        .unwrap();
    assert_eq!(deleted.error, None);
    let session = "sql-file";
    let strange = "SET SESSION sql_mode = CONCAT(@@SESSION.sql_mode, ',NO_BACKSLASH_ESCAPES')";
    let run = driver
        .run_in_session(session, SAFETY_DATABASE, strange, false)
        .await
        .unwrap();
    assert_eq!(run.error, None);
    let run = driver
        .run_in_session(session, SAFETY_DATABASE, &file, false)
        .await
        .unwrap();
    assert_eq!(run.error, None, "{file}");
    assert_eq!(
        run_safely(driver, read).await.results[0].rows,
        before.results[0].rows
    );
    let mode = driver
        .run_in_session(
            session,
            SAFETY_DATABASE,
            "SELECT @@SESSION.sql_mode LIKE '%NO_BACKSLASH_ESCAPES%'",
            false,
        )
        .await
        .unwrap();
    assert_eq!(mode.results[0].rows[0][0], CellValue::Text("1".to_string()));
    driver.close_session(session).await;
    run_safely(driver, "DROP TABLE sql_file").await;
    opened.close().await;
}

#[tokio::test]
async fn an_export_with_its_structure_starts_with_its_create_table() {
    let driver = open().await;
    let mut out: Vec<u8> = Vec::new();
    let count = driver
        .export_table(
            &page("orders", "id < 3", 0, 1),
            ExportFormat::SqlWithStructure,
            &mut out,
        )
        .await
        .unwrap();
    assert_eq!(count.rows, 2);
    let sql = String::from_utf8(out).unwrap();
    let create = sql
        .find("CREATE TABLE `orders` (")
        .expect("the CREATE TABLE");
    assert!(sql.find("SET NAMES").unwrap() < create);
    assert!(create < sql.find("INSERT INTO `orders`").unwrap(), "{sql}");
    assert!(
        sql.contains(
            "-- Its foreign keys point at customers: make those tables first.\nCREATE TABLE"
        ),
        "{sql}"
    );
    assert!(!sql.contains("DROP TABLE"));
    // a view has no table to make
    let mut out: Vec<u8> = Vec::new();
    let error = driver
        .export_table(
            &page("recent_orders", "", 0, 1),
            ExportFormat::SqlWithStructure,
            &mut out,
        )
        .await
        .unwrap_err();
    assert!(
        error.starts_with("A view has no rows of its own"),
        "{error}"
    );
    driver.close().await;
}

#[tokio::test]
async fn a_page_reads_only_the_start_of_its_files() {
    let driver = open().await;
    safety_table(driver.as_ref(), "photo_holder", "InnoDB").await;
    // 120 files of 2 MB: 240 MB when a page reads them whole
    let made = run_safely(
        driver.as_ref(),
        "DROP TABLE IF EXISTS photos; \
         CREATE TABLE photos (id INT PRIMARY KEY AUTO_INCREMENT, code BINARY(3), photo LONGBLOB, flags BIT(8)); \
         INSERT INTO photos (code, photo, flags) SELECT X'00FF41', REPEAT(X'89504E47', 524288), b'101' \
             FROM information_schema.COLUMNS LIMIT 120; \
         UPDATE photos SET photo = NULL, code = NULL WHERE id = 2; UPDATE photos SET photo = '' WHERE id = 3",
    )
    .await;
    assert_eq!(made.error, None);
    let mut request = page("photos", "", 0, 120);
    request.database = SAFETY_DATABASE.to_string();
    let sent = async || {
        let run = run_safely(driver.as_ref(), "SHOW GLOBAL STATUS LIKE 'Bytes_sent'").await;
        text(&run.results[0].rows[0][1]).parse::<u64>().unwrap()
    };
    let before = sent().await;
    let shown = driver.table_page(&request).await.unwrap();
    let after = sent().await;
    let bytes = |binary: usize, hex: &str| CellValue::Binary {
        binary,
        hex: hex.to_string(),
    };
    assert_eq!(shown.rows.len(), 120);
    assert_eq!(shown.rows[0][1], bytes(3, "00FF41"));
    assert_eq!(shown.rows[0][2], bytes(2 << 20, &"89504E47".repeat(4)));
    assert_eq!(shown.rows[0][3], bytes(1, "05"));
    assert_eq!(shown.rows[1][1..3], [CellValue::Null, CellValue::Null]);
    assert_eq!(shown.rows[2][2], bytes(0, ""));
    let sent = after - before;
    assert!(sent < 100 << 20, "the server sent {sent} bytes");
    // a column of bytes is still sorted by its value
    request.order_by = "code".to_string();
    request.descending = true;
    let last = driver.table_page(&request).await.unwrap();
    assert_eq!(last.rows[119][1], CellValue::Null);
    assert_eq!(last.rows[0][0], CellValue::Text("120".to_string()));
    run_safely(driver.as_ref(), "DROP TABLE photos, photo_holder").await;
    driver.close().await;
}

#[tokio::test]
async fn a_name_with_a_new_line_stays_in_the_comment_of_an_sql_file() {
    let driver = open().await;
    safety_table(driver.as_ref(), "comment_holder", "InnoDB").await;
    // the name of a table ends the line of the comment and goes on with a statement
    let parent = "`parent\nDROP TABLE comment_kept; -- x`";
    let child = "`child\nDROP TABLE comment_kept; -- x`";
    let made = run_safely(
        driver.as_ref(),
        &format!(
            "DROP TABLE IF EXISTS {child}, {parent}, comment_kept; CREATE TABLE comment_kept (id INT); \
             CREATE TABLE {parent} (id INT PRIMARY KEY); INSERT INTO {parent} VALUES (1); \
             CREATE TABLE {child} (id INT PRIMARY KEY, FOREIGN KEY (id) REFERENCES {parent} (id)); \
             INSERT INTO {child} VALUES (1)"
        ),
    )
    .await;
    assert_eq!(made.error, None);
    let mut request = page("child\nDROP TABLE comment_kept; -- x", "", 0, 10);
    request.database = SAFETY_DATABASE.to_string();
    let mut out: Vec<u8> = Vec::new();
    driver
        .export_table(&request, ExportFormat::SqlWithStructure, &mut out)
        .await
        .unwrap();
    let sql = String::from_utf8(out).unwrap();
    let back = run_safely(driver.as_ref(), &format!("DROP TABLE {child}; {sql}")).await;
    assert_eq!(back.error, None, "{sql}");
    let kept = run_safely(driver.as_ref(), "SELECT COUNT(*) FROM comment_kept").await;
    assert_eq!(kept.error, None, "the file dropped a table: {sql}");
    run_safely(
        driver.as_ref(),
        &format!("DROP TABLE {child}, {parent}, comment_kept, comment_holder"),
    )
    .await;
    driver.close().await;
}

#[tokio::test]
async fn an_sql_file_leaves_the_generated_columns_to_the_server() {
    let driver = open().await;
    safety_table(driver.as_ref(), "generated_holder", "InnoDB").await;
    let made = run_safely(
        driver.as_ref(),
        "DROP TABLE IF EXISTS areas; CREATE TABLE areas (id INT PRIMARY KEY, x INT, \
         y INT GENERATED ALWAYS AS (x * 2) STORED, z INT AS (x * 3), made DATETIME DEFAULT CURRENT_TIMESTAMP); \
         INSERT INTO areas (id, x, made) VALUES (1, 5, '2026-01-02 03:04:05'), (2, 7, NULL)",
    )
    .await;
    assert_eq!(made.error, None);
    let mut request = page("areas", "", 0, 10);
    request.database = SAFETY_DATABASE.to_string();
    let mut out: Vec<u8> = Vec::new();
    driver
        .export_table(&request, ExportFormat::SqlWithStructure, &mut out)
        .await
        .unwrap();
    let sql = String::from_utf8(out).unwrap();
    assert!(
        sql.contains(
            "INSERT INTO `areas` (`id`, `x`, `made`) VALUES\n(1, 5, '2026-01-02 03:04:05'),"
        ),
        "{sql}"
    );
    let before = driver.table_page(&request).await.unwrap().rows;
    let back = run_safely(driver.as_ref(), &format!("DROP TABLE areas; {sql}")).await;
    assert_eq!(back.error, None, "{sql}");
    let after = driver.table_page(&request).await.unwrap().rows;
    assert_eq!(after, before);
    assert_eq!(text(&after[1][2]), "14");
    run_safely(
        driver.as_ref(),
        "DROP TABLE areas; DROP TABLE generated_holder",
    )
    .await;
    driver.close().await;
}

#[tokio::test]
async fn show_sql_writes_the_values_of_a_save_in_its_statements() {
    let driver = open().await;
    let edits = TableEdits {
        updates: vec![RowChange {
            key: vec![Some("1".to_string())],
            values: vec![
                CellEdit {
                    column: "title".to_string(),
                    value: Some("it's ? a\nbook".to_string()),
                    ..Default::default()
                },
                CellEdit {
                    column: "description".to_string(),
                    value: Some("a \\ b".to_string()),
                    ..Default::default()
                },
            ],
            old: vec![],
        }],
        deletes: vec![vec![Some("2".to_string())]],
        inserts: vec![vec![
            CellEdit {
                column: "sku".to_string(),
                value: Some("S-000001".to_string()),
                ..Default::default()
            },
            CellEdit {
                column: "price".to_string(),
                value: Some("9.50".to_string()),
                ..Default::default()
            },
        ]],
        ..TableEdits::default()
    };
    let sql = driver.save_sql("shop", "products", &edits).await.unwrap();
    assert!(sql.starts_with("-- What Save runs."), "{sql}");
    assert!(sql.contains("\nSTART TRANSACTION;\n"), "{sql}");
    // a quote and a new line read as they are; a backslash (an escape only out of NO_BACKSLASH_ESCAPES) in hex
    assert!(sql.contains("UPDATE `shop`.`products` SET `title` = 'it''s ? a\nbook', `description` = _utf8mb4 X'61205C2062' WHERE `id` = '1' LIMIT 1;"), "{sql}");
    assert!(
        sql.contains("\nDELETE FROM `shop`.`products` WHERE `id` = '2' LIMIT 1;\n"),
        "{sql}"
    );
    assert!(
        sql.contains(
            "\nINSERT INTO `shop`.`products` (`sku`, `price`) VALUES ('S-000001', '9.50');\n"
        ),
        "{sql}"
    );
    assert!(sql.trim_end().ends_with("COMMIT;"), "{sql}");
    // the checks of Save come first: a NULL its column can not take is said here too
    let not_null = TableEdits {
        inserts: vec![vec![CellEdit {
            column: "sku".to_string(),
            value: None,
            ..Default::default()
        }]],
        ..TableEdits::default()
    };
    assert_eq!(
        driver.save_sql("shop", "products", &not_null).await,
        Err("\"sku\" can not be NULL.".to_string())
    );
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
            false,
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
        .run_query("shop", "SELECT 1; SELECT emial FROM customers", false)
        .await
        .unwrap();
    assert_eq!(failed.results.len(), 1);
    assert!(failed.error.unwrap().starts_with("Error 1054 (42S22)"));
    let many = driver
        .run_query("shop", "SELECT * FROM order_items", false)
        .await
        .unwrap();
    assert_eq!(many.results[0].rows.len(), 1000);
    assert_eq!(many.results[0].row_count, 6000);
    driver.close().await;
}

#[tokio::test]
async fn the_names_the_editor_offers_run_as_they_are_offered() {
    let driver = open().await;
    safety_table(&*driver, "offered_first", "InnoDB").await;
    // (MariaDB has no column RESERVED: all its words)
    let keywords = "SELECT DISTINCT LOWER(WORD) FROM information_schema.KEYWORDS ORDER BY 1";
    let run = run_safely(&*driver, keywords).await;
    assert_eq!(run.error, None);
    let words: Vec<String> = run.results[0]
        .rows
        .iter()
        .map(|row| text(&row[0]))
        .filter(|word| {
            word.chars()
                .all(|letter| letter.is_ascii_alphanumeric() || letter == '_')
        })
        .collect();
    assert!(
        words.len() > 200,
        "the words of the server: {}",
        words.len()
    );
    let quote = |name: &str| format!("`{}`", name.replace('`', "``"));
    offered::check(&*driver, SAFETY_DATABASE, quote, &words).await;
    driver.close().await;
}

#[tokio::test]
async fn a_running_query_is_stopped() {
    let driver: std::sync::Arc<dyn Driver> = std::sync::Arc::from(open().await);
    let running = driver.clone();
    let started = Instant::now();
    let query = tokio::spawn(async move {
        running
            .run_query("shop", "SELECT SLEEP(5) FROM products LIMIT 2", false)
            .await
    });
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(
        driver.cancel_query("").await.unwrap(),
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
        !driver.cancel_query("").await.unwrap(),
        "after it, no query runs"
    );
    driver.close().await;
}

/// A Stop may come at any moment of a run: between two statements of the app (the plan, the mode of the session) nothing
/// runs on the server, and a cancel that comes there is lost
#[tokio::test]
async fn a_stop_at_any_moment_ends_the_query() {
    let driver: Arc<dyn Driver> = Arc::from(open().await);
    for step in 0..40u64 {
        let running = driver.clone();
        let query = tokio::spawn(async move {
            let sql = "SELECT SLEEP(3) FROM products LIMIT 2";
            running.run_in_session("early", "shop", sql, false).await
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
async fn a_stop_does_not_run_the_statements_after_it() {
    let driver: Arc<dyn Driver> = Arc::from(open().await);
    safety_table(driver.as_ref(), "stop_after", "InnoDB").await;
    let running = driver.clone();
    let query = tokio::spawn(async move {
        let sql = "SELECT SLEEP(5); UPDATE stop_after SET n = 11 WHERE id = 1; SELECT 2";
        run_safely(running.as_ref(), sql).await
    });
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(driver.cancel_query("").await.unwrap(), "the SLEEP runs");
    let run = query.await.unwrap();
    // MySQL ends the SLEEP with no error (the run itself stops there), MariaDB with the error of the server
    let error = run.error.unwrap_or_default();
    assert!(
        error == "The query was stopped: the statements after it were not run."
            || error.contains("1317"),
        "{error}"
    );
    assert!(run.results.len() <= 1, "nothing after the SLEEP ran");
    assert_eq!(
        n_of(driver.as_ref(), "stop_after", 1).await,
        "10",
        "the UPDATE did not run"
    );
    run_safely(driver.as_ref(), "DROP TABLE stop_after").await;
    driver.close().await;
}

#[tokio::test]
async fn a_routine_is_made_with_delimiter_or_without_it() {
    let driver = open().await;
    let made = driver
        .run_query(
            "",
            &format!("CREATE DATABASE IF NOT EXISTS {SAFETY_DATABASE}"),
            false,
        )
        .await
        .unwrap();
    assert_eq!(made.error, None);
    let with_delimiter = "DROP PROCEDURE IF EXISTS two_rows;\n-- the procedure\nDELIMITER //\n\
        CREATE PROCEDURE two_rows()\nBEGIN\n  SELECT 1 AS one;\n  SELECT 2 AS two;\nEND//\nDELIMITER ;\nCALL two_rows();";
    let without =
        "DROP PROCEDURE IF EXISTS two_rows; CREATE PROCEDURE two_rows() BEGIN SELECT 1 AS one; \
        IF 1 THEN SELECT 2 AS two; END IF; END; CALL two_rows();";
    for sql in [with_delimiter, without] {
        let run = run_safely(driver.as_ref(), sql).await;
        assert_eq!(run.error, None, "{sql}");
        let shown: Vec<&str> = run
            .results
            .iter()
            .filter(|result| result.has_rows)
            .map(|result| result.columns[0].name.as_str())
            .collect();
        assert_eq!(shown, ["one", "two"], "{sql}");
    }
    run_safely(driver.as_ref(), "DROP PROCEDURE two_rows").await;
    driver.close().await;
}

#[tokio::test]
async fn a_backslash_is_read_in_the_mode_the_session_has_then() {
    let driver = open().await;
    let sql = "SET @kept = @@SESSION.sql_mode; SET SESSION sql_mode = 'NO_BACKSLASH_ESCAPES'; \
        SELECT 'a\\' AS a; SET SESSION sql_mode = @kept; SELECT 'b\\'c' AS b";
    let run = driver.run_query("", sql, false).await.unwrap();
    assert_eq!(run.error, None);
    assert_eq!(run.results.len(), 5);
    assert_eq!(text(&run.results[2].rows[0][0]), "a\\");
    assert_eq!(text(&run.results[4].rows[0][0]), "b'c");
    driver.close().await;
}

#[tokio::test]
async fn the_conditions_of_the_window_find_their_rows() {
    let driver = open().await;
    let sql = format!(
        "DROP TABLE IF EXISTS asked, codes; {}",
        conditions::make_sql("DATETIME")
    );
    let made = run_safely(driver.as_ref(), &sql).await;
    assert_eq!(made.error, None);
    conditions::check(driver.as_ref(), SAFETY_DATABASE).await;
    driver.close().await;
}

#[tokio::test]
async fn stop_ends_a_long_page() {
    let driver: std::sync::Arc<dyn Driver> = std::sync::Arc::from(open().await);
    let reading = driver.clone();
    let started = Instant::now();
    // a condition that waits 5 s a row
    let page = tokio::spawn(async move {
        let request = PageRequest {
            cancel_key: "page-1".to_string(),
            ..page("products", "SLEEP(5) = 0", 0, 10)
        };
        reading.table_page(&request).await
    });
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(
        driver.cancel_query("page-1").await.unwrap(),
        "the page is found to stop"
    );
    let page = page.await.unwrap();
    assert!(
        started.elapsed() < Duration::from_secs(4),
        "it ran {:?}",
        started.elapsed()
    );
    assert!(page.is_err() || page.unwrap().rows.is_empty());
    assert!(!driver.cancel_query("page-1").await.unwrap());
    driver.close().await;
}

#[tokio::test]
async fn an_update_of_every_row_is_asked_first() {
    let driver = open().await;
    safety_table(driver.as_ref(), "every_row", "InnoDB").await;
    let stopped = run_safely(driver.as_ref(), "UPDATE every_row SET n = n + 1").await;
    assert!(stopped.every_row, "{:?}", stopped.error);
    assert!(stopped.results.is_empty());
    assert!(stopped
        .error
        .unwrap()
        .starts_with("Error 1175 (HY000): This UPDATE"));
    assert_eq!(n_of(driver.as_ref(), "every_row", 1).await, "10");
    let allowed = driver
        .run_query(SAFETY_DATABASE, "UPDATE every_row SET n = n + 1", true)
        .await
        .unwrap();
    assert!(!allowed.every_row && allowed.error.is_none());
    assert_eq!(allowed.results[0].affected_rows, 2);
    assert_eq!(n_of(driver.as_ref(), "every_row", 1).await, "11");
    let later = run_safely(driver.as_ref(), "SELECT 1; DELETE FROM every_row").await;
    assert!(
        !later.every_row,
        "a statement after another is not asked about"
    );
    assert_eq!(later.results.len(), 1);
    assert!(later
        .error
        .unwrap()
        .ends_with("run it alone to be asked about it."));
    // a comment after its ";" is no statement of its own: it is asked, and runs after the yes
    let commented = "DELETE FROM every_row; -- all of them";
    for sql in [";;DELETE FROM every_row;", commented] {
        let asked = run_safely(driver.as_ref(), sql).await;
        assert!(asked.every_row, "{sql}: {:?}", asked.error);
    }
    let allowed = driver
        .run_query(SAFETY_DATABASE, commented, true)
        .await
        .unwrap();
    assert_eq!(allowed.error, None);
    assert_eq!(allowed.results[0].affected_rows, 2);
    run_safely(driver.as_ref(), "DROP TABLE every_row").await;
    driver.close().await;
}

#[tokio::test]
async fn a_transaction_left_open_is_taken_back_and_said() {
    let driver = open().await;
    safety_table(driver.as_ref(), "left_open", "InnoDB").await;
    let started = run_safely(
        driver.as_ref(),
        "START TRANSACTION; UPDATE left_open SET n = 99 WHERE id = 1",
    )
    .await;
    assert_eq!(started.error, None);
    assert!(started.notice.unwrap().contains("took it back"));
    assert_eq!(n_of(driver.as_ref(), "left_open", 1).await, "10");
    let no_commit = run_safely(
        driver.as_ref(),
        "SET autocommit = 0; UPDATE left_open SET n = 98 WHERE id = 1",
    )
    .await;
    assert!(no_commit.notice.is_some());
    assert_eq!(n_of(driver.as_ref(), "left_open", 1).await, "10");
    let committed = run_safely(
        driver.as_ref(),
        "START TRANSACTION; UPDATE left_open SET n = 97 WHERE id = 1; COMMIT",
    )
    .await;
    assert_eq!(committed.notice, None);
    assert_eq!(n_of(driver.as_ref(), "left_open", 1).await, "97");
    run_safely(driver.as_ref(), "DROP TABLE left_open").await;
    driver.close().await;
}

#[tokio::test]
async fn the_warnings_of_a_statement_are_given() {
    let driver = open().await;
    // WHY the default database: this test makes no table, and ozden_safety may not be made yet
    let run = driver
        .run_query("", "SELECT CAST('7x' AS SIGNED) AS n", false)
        .await
        .unwrap();
    assert_eq!(run.results[0].warnings, 1);
    assert!(
        run.warnings[0].starts_with("Warning 1292: "),
        "{:?}",
        run.warnings
    );
    let clean = driver.run_query("", "SELECT 1", false).await.unwrap();
    assert_eq!(clean.results[0].warnings, 0);
    assert!(clean.warnings.is_empty());
    driver.close().await;
}

#[tokio::test]
async fn a_save_on_a_myisam_table_says_what_stays_written() {
    let driver = open().await;
    safety_table(driver.as_ref(), "myisam_save", "MyISAM").await;
    let info = driver
        .table_info(SAFETY_DATABASE, "myisam_save")
        .await
        .unwrap();
    assert_eq!(info.engine, "MyISAM");
    assert!(!info.is_transactional);
    let innodb = driver.table_info("shop", "customers").await.unwrap();
    assert!(innodb.is_transactional && innodb.engine == "InnoDB");
    let edits = TableEdits {
        updates: vec![
            RowChange {
                key: vec![Some("1".to_string())],
                values: vec![edit("n", "11")],
                old: Vec::new(),
            },
            RowChange {
                key: vec![Some("3".to_string())],
                values: vec![edit("n", "33")],
                old: Vec::new(),
            },
        ],
        ..TableEdits::default()
    };
    let error = driver
        .save_changes(SAFETY_DATABASE, "myisam_save", &edits)
        .await
        .unwrap_err();
    assert!(
        error.ends_with("The table is MyISAM: it can not take changes back, so the 1 change before this one stay written."),
        "{error}"
    );
    assert_eq!(n_of(driver.as_ref(), "myisam_save", 1).await, "11");
    run_safely(driver.as_ref(), "DROP TABLE myisam_save").await;
    driver.close().await;
}

#[tokio::test]
async fn the_pages_of_a_sorted_column_show_each_row_once() {
    // city: a few values for 1284 rows, so most rows tie; the key after it gives them an order across the pages
    let driver = open().await;
    let mut seen = std::collections::HashSet::new();
    for offset in (0..1284).step_by(100) {
        let found = driver
            .table_page(&PageRequest {
                order_by: "city".to_string(),
                ..page("customers", "", offset, 100)
            })
            .await
            .unwrap();
        for row in &found.rows {
            assert!(
                seen.insert(text(&row[0])),
                "id {} on two pages",
                text(&row[0])
            );
        }
    }
    assert_eq!(seen.len(), 1284);
    driver.close().await;
}

/// A table with no key: the rows with the same value of the chosen column have one order on all the pages, so each row
/// is shown exactly once (also the ones that differ only in a long text or in the case of a letter)
#[tokio::test]
async fn the_pages_of_a_table_without_a_key_show_each_row_once() {
    let opened = open().await;
    let driver = opened.as_ref();
    safety_table(driver, "no_key", "InnoDB").await;
    let made = run_safely(
        driver,
        "DROP TABLE no_key; \
         CREATE TABLE no_key (code VARCHAR(20), state VARCHAR(9), note TEXT, doc JSON, photo BLOB, n INT, INDEX (n)); \
         INSERT INTO no_key WITH digits AS (SELECT 0 AS d UNION ALL SELECT 1 UNION ALL SELECT 2 UNION ALL SELECT 3 \
             UNION ALL SELECT 4 UNION ALL SELECT 5 UNION ALL SELECT 6 UNION ALL SELECT 7 UNION ALL SELECT 8 \
             UNION ALL SELECT 9), \
         numbers AS (SELECT a.d + 10 * b.d + 100 * c.d + 1000 * e.d + 1 AS i \
             FROM digits a, digits b, digits c, digits e) \
         SELECT CONCAT('row ', i), IF(i % 5, 'new', 'old'), CONCAT(REPEAT('x', 1200), i), '{}', X'00FF', \
             IF(i > 2, 7, i) FROM numbers WHERE i <= 5001",
    )
    .await;
    assert_eq!(made.error, None);
    for (filter, order_by) in [("", "state"), ("", ""), ("n > 0", ""), ("n > 0", "n")] {
        let mut seen = std::collections::HashSet::new();
        for offset in (0..5001).step_by(500) {
            let mut request = page("no_key", filter, offset, 500);
            request.database = SAFETY_DATABASE.to_string();
            request.order_by = order_by.to_string();
            let found = driver.table_page(&request).await.unwrap();
            assert_eq!(found.total, 5001);
            for row in &found.rows {
                let code = text(&row[0]);
                assert!(
                    seen.insert(code.clone()),
                    "{code} on two pages ({filter}, {order_by})"
                );
            }
        }
        assert_eq!(seen.len(), 5001);
    }
    run_safely(driver, "DROP TABLE no_key").await;
    opened.close().await;
}
