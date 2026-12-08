// Bismillah
//
// schema.rs - Ozden DB v0.3
// THE CHANGES OF THE STRUCTURE on the test server of the project, in tables of their own (ozden_safety): a table made,
// its columns and indexes added, changed and dropped, renamed, dropped. The first test is the one that keeps the data
// safe: a column written again as the dialog reads it changes nothing, on every column of the sample tables and on a
// table of hard columns (a collation of its own, a quote and a backslash in a default and in a comment...).
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

mod common;

use common::{n_of, open, run_safely, safety_table, SAFETY_DATABASE};
use ozden_db_core::{CellValue, ColumnDefault, ColumnDefinition, Driver, SchemaChange};

const SAMPLE_TABLES: &[&str] = &[
    "customers",
    "products",
    "orders",
    "order_items",
    "log_lines",
    "odd `name",
];

/// A table with the columns that are hard to write again exactly
const HARD_TABLE: &str = "CREATE TABLE `hard columns` (
    id INT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY,
    code VARCHAR(20) CHARACTER SET utf8mb4 COLLATE utf8mb4_bin NOT NULL DEFAULT 'it''s a \\\\ b',
    latin TEXT CHARACTER SET latin1 COLLATE latin1_swedish_ci NULL COMMENT 'a ''quote'' and a \\\\',
    size ENUM('small', 'it''s big', 'x,y') NOT NULL DEFAULT 'small',
    tags SET('a', 'b') NULL,
    changed_at DATETIME(3) NULL DEFAULT CURRENT_TIMESTAMP(3) ON UPDATE CURRENT_TIMESTAMP(3),
    stamp TIMESTAMP NULL DEFAULT NULL,
    price DECIMAL(12, 2) UNSIGNED NOT NULL DEFAULT 0.50,
    ratio DOUBLE NULL,
    born YEAR NULL,
    clock TIME(2) NOT NULL DEFAULT '12:00:00.00',
    flag TINYINT(1) NOT NULL DEFAULT 1,
    note JSON NULL,
    ascii_code CHAR(3) CHARACTER SET ascii COLLATE ascii_bin NOT NULL DEFAULT ''
)";

fn is_mariadb(driver: &dyn Driver) -> bool {
    driver.server_version().to_lowercase().contains("mariadb")
}

async fn create_sql(driver: &dyn Driver, table: &str) -> String {
    driver
        .table_structure(SAFETY_DATABASE, table)
        .await
        .unwrap()
        .create_sql
}

/// Writes every column of a table again as the dialog reads it; the table must stay exactly as it was
async fn change_nothing(driver: &dyn Driver, table: &str) -> usize {
    let before = create_sql(driver, table).await;
    let structure = driver
        .table_structure(SAFETY_DATABASE, table)
        .await
        .unwrap();
    let mut written = 0;
    for column in structure.columns {
        let Some(definition) = column.definition else {
            // WHY on MariaDB: a default with a backslash is locked there on purpose (default_of of mysql_schema.rs)
            let default_value = column.default_value.as_deref().unwrap_or("");
            if is_mariadb(driver) && default_value.contains('\\') {
                continue;
            }
            panic!(
                "{table}.{} is locked: {}",
                column.name, column.locked_reason
            );
        };
        let change = SchemaChange::ChangeColumn {
            name: column.name.clone(),
            column: definition,
        };
        let result = driver.change_schema(SAFETY_DATABASE, table, &change).await;
        assert_eq!(result, Ok(()), "{table}.{}", column.name);
        assert_eq!(
            create_sql(driver, table).await,
            before,
            "{table}.{} was changed by writing it again",
            column.name
        );
        written += 1;
    }
    written
}

#[tokio::test]
async fn a_column_written_again_changes_nothing() {
    let driver = open().await;
    safety_table(driver.as_ref(), "same_columns", "InnoDB").await;
    for table in SAMPLE_TABLES {
        let copy = format!("copy of {table}");
        let sql = format!(
            "DROP TABLE IF EXISTS `{}`; CREATE TABLE `{}` LIKE shop.`{}`",
            copy.replace('`', "``"),
            copy.replace('`', "``"),
            table.replace('`', "``")
        );
        let made = run_safely(driver.as_ref(), &sql).await;
        assert_eq!(made.error, None, "{table}");
        assert!(change_nothing(driver.as_ref(), &copy).await > 0, "{table}");
        let dropped = run_safely(
            driver.as_ref(),
            &format!("DROP TABLE `{}`", copy.replace('`', "``")),
        )
        .await;
        assert_eq!(dropped.error, None);
    }
    let sql = format!("DROP TABLE IF EXISTS `hard columns`; {HARD_TABLE}");
    let made = run_safely(driver.as_ref(), &sql).await;
    assert_eq!(made.error, None, "the hard table");
    let written = if is_mariadb(driver.as_ref()) { 13 } else { 14 };
    assert_eq!(
        change_nothing(driver.as_ref(), "hard columns").await,
        written
    );
    run_safely(
        driver.as_ref(),
        "DROP TABLE `hard columns`; DROP TABLE same_columns",
    )
    .await;
    driver.close().await;
}

/// MariaDB keeps the CHECK of a column on the column (MODIFY COLUMN without it would drop it): such a column is locked.
/// Its JSON is a LONGTEXT with CHECK (json_valid(...)): read as json (a_column_written_again_changes_nothing writes the
/// JSON of customers again).
#[tokio::test]
async fn a_column_with_a_check_of_its_own_is_locked_on_mariadb() {
    let driver = open().await;
    if !is_mariadb(driver.as_ref()) {
        driver.close().await;
        return;
    }
    safety_table(driver.as_ref(), "checked_columns", "InnoDB").await;
    let made = run_safely(
        driver.as_ref(),
        "ALTER TABLE checked_columns ADD amount INT NOT NULL DEFAULT 1 CHECK (amount > 0), ADD data JSON NULL",
    )
    .await;
    assert_eq!(made.error, None);
    let structure = driver
        .table_structure(SAFETY_DATABASE, "checked_columns")
        .await
        .unwrap();
    let amount = &structure.columns[2];
    assert!(amount.definition.is_none(), "amount is not locked");
    assert!(
        amount.locked_reason.contains("CHECK"),
        "{}",
        amount.locked_reason
    );
    assert_eq!(structure.columns[3].type_name, "json");
    let info = driver
        .table_info(SAFETY_DATABASE, "checked_columns")
        .await
        .unwrap();
    assert_eq!(info.columns[3].kind, "json");
    run_safely(driver.as_ref(), "DROP TABLE checked_columns").await;
    driver.close().await;
}

fn column(name: &str, type_name: &str) -> ColumnDefinition {
    ColumnDefinition {
        name: name.to_string(),
        type_name: type_name.to_string(),
        is_nullable: true,
        default: ColumnDefault::Null,
        is_auto: false,
        on_update: String::new(),
        comment: String::new(),
        charset: String::new(),
        collation: String::new(),
    }
}

async fn names_of_columns(driver: &dyn Driver, table: &str) -> Vec<String> {
    let structure = driver
        .table_structure(SAFETY_DATABASE, table)
        .await
        .unwrap();
    structure
        .columns
        .into_iter()
        .map(|column| column.name)
        .collect()
}

#[tokio::test]
async fn a_table_is_made_changed_and_dropped() {
    let opened = open().await;
    let driver = opened.as_ref();
    // WHY safety_table: it makes the database of the tests when it is not there yet
    safety_table(driver, "steps_holder", "InnoDB").await;
    run_safely(driver, "DROP TABLE IF EXISTS steps, `steps renamed`").await;
    let change = |change: SchemaChange| async move {
        driver
            .change_schema(SAFETY_DATABASE, "steps", &change)
            .await
    };

    let create = SchemaChange::CreateTable {
        columns: Vec::new(),
    };
    assert_eq!(
        driver.schema_sql(SAFETY_DATABASE, "steps", &create).await,
        Ok("CREATE TABLE `ozden_safety`.`steps` (`id` INT UNSIGNED NOT NULL AUTO_INCREMENT, PRIMARY KEY (`id`))".to_string())
    );
    change(create).await.unwrap();
    let info = driver.table_info(SAFETY_DATABASE, "steps").await.unwrap();
    assert_eq!(info.key, vec!["id"]);
    assert!(info.can_edit);

    let mut title = column("title", "varchar(40)");
    title.is_nullable = false;
    title.default = ColumnDefault::Text("none".to_string());
    change(SchemaChange::AddColumn {
        column: title,
        after: None,
    })
    .await
    .unwrap();
    change(SchemaChange::AddColumn {
        column: column("first", "int"),
        after: Some(String::new()),
    })
    .await
    .unwrap();
    change(SchemaChange::AddColumn {
        column: column("middle", "int"),
        after: Some("id".to_string()),
    })
    .await
    .unwrap();
    assert_eq!(
        names_of_columns(driver, "steps").await,
        vec!["first", "id", "middle", "title"]
    );
    run_safely(driver, "INSERT INTO steps (first) VALUES (5), (6)").await;
    assert_eq!(
        run_safely(driver, "SELECT COUNT(*) FROM steps WHERE title = 'none'")
            .await
            .results[0]
            .rows[0][0],
        CellValue::Text("2".to_string())
    );

    let mut renamed = column("rank", "bigint unsigned");
    renamed.default = ColumnDefault::Null;
    change(SchemaChange::ChangeColumn {
        name: "first".to_string(),
        column: renamed,
    })
    .await
    .unwrap();
    assert_eq!(
        run_safely(driver, "SELECT SUM(`rank`) FROM steps")
            .await
            .results[0]
            .rows[0][0],
        CellValue::Text("11".to_string()),
        "a renamed column keeps its values"
    );

    change(SchemaChange::AddIndex {
        name: "by_title".to_string(),
        columns: vec!["title(10)".to_string(), "rank".to_string()],
        is_unique: true,
    })
    .await
    .unwrap();
    let structure = driver
        .table_structure(SAFETY_DATABASE, "steps")
        .await
        .unwrap();
    assert_eq!(structure.indexes.len(), 2);
    assert_eq!(structure.indexes[0].name, "PRIMARY");
    assert_eq!(structure.indexes[1].columns, vec!["title(10)", "rank"]);
    assert!(structure.indexes[1].is_unique);
    assert!(change(SchemaChange::DropIndex {
        name: "PRIMARY".to_string()
    })
    .await
    .is_err());
    change(SchemaChange::DropIndex {
        name: "by_title".to_string(),
    })
    .await
    .unwrap();
    change(SchemaChange::DropColumn {
        name: "middle".to_string(),
    })
    .await
    .unwrap();
    assert_eq!(
        names_of_columns(driver, "steps").await,
        vec!["rank", "id", "title"]
    );

    change(SchemaChange::RenameTable {
        new_name: "steps renamed".to_string(),
    })
    .await
    .unwrap();
    assert!(driver.table_info(SAFETY_DATABASE, "steps").await.is_err());
    driver
        .change_schema(SAFETY_DATABASE, "steps renamed", &SchemaChange::DropTable)
        .await
        .unwrap();
    assert!(driver
        .table_info(SAFETY_DATABASE, "steps renamed")
        .await
        .is_err());
    run_safely(driver, "DROP TABLE steps_holder").await;
    opened.close().await;
}

#[tokio::test]
async fn a_change_that_would_cut_a_value_fails_and_keeps_it() {
    let driver = open().await;
    safety_table(driver.as_ref(), "cut_values", "InnoDB").await;
    let mut tiny = column("n", "tinyint");
    tiny.is_nullable = false;
    tiny.default = ColumnDefault::None;
    let change = SchemaChange::ChangeColumn {
        name: "n".to_string(),
        column: tiny,
    };
    run_safely(
        driver.as_ref(),
        "UPDATE cut_values SET n = 300 WHERE id = 2",
    )
    .await;
    let error = driver
        .change_schema(SAFETY_DATABASE, "cut_values", &change)
        .await
        .unwrap_err();
    assert!(error.starts_with("Error 1264 "), "{error}");
    assert_eq!(n_of(driver.as_ref(), "cut_values", 2).await, "300");
    run_safely(driver.as_ref(), "DROP TABLE cut_values").await;
    driver.close().await;
}
