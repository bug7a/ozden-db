// Bismillah
//
// common/offered.rs - Ozden DB v0.4
// The names the SQL editor offers, on every kind of database: each one runs as it is offered (table_sql, name_sql of
// database_columns). The server is the judge: its own keywords are the names of the columns of a table.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use ozden_db_core::{CellValue, Driver, QueryRun};

const PLAIN_NAMES: [&str; 3] = ["offered_plain", "customer_id", "_x2"];
const ODD_NAMES: [&str; 8] = [
    "offered users",
    "OfferedAt",
    "offered-x",
    "1st",
    "2024",
    "a`b\"c'd",
    "ürün",
    "<b>x</b>",
];

/// database: where the tables are made (they are dropped first). quote: a name in the quotes of the kind. words: the
/// keywords of the server
pub async fn check(
    driver: &dyn Driver,
    database: &str,
    quote: fn(&str) -> String,
    words: &[String],
) {
    let names: Vec<&str> = PLAIN_NAMES
        .into_iter()
        .chain(ODD_NAMES)
        .chain(words.iter().map(String::as_str))
        .collect();
    make_table(driver, database, &quote("offered_words"), &names, quote).await;
    let tables = ["offered_order", "Offered Table", "OfferedTable", "order"];
    for table in tables {
        make_table(driver, database, &quote(table), &["id"], quote).await;
    }

    let columns = driver.database_columns(database).await.unwrap();
    let offered: Vec<_> = columns
        .iter()
        .filter(|column| column.table == "offered_words")
        .collect();
    let offered_names: Vec<&str> = offered.iter().map(|column| column.name.as_str()).collect();
    assert_eq!(offered_names, names);
    for column in &offered {
        let is_plain = PLAIN_NAMES.contains(&column.name.as_str());
        assert!(
            !is_plain || column.name_sql == column.name,
            "quotes for nothing: {}",
            column.name_sql
        );
    }
    let list: Vec<&str> = offered
        .iter()
        .map(|column| column.name_sql.as_str())
        .collect();
    let sql = format!("SELECT {} FROM offered_words", list.join(", "));
    let run = run(driver, database, &sql).await;
    // WHY the values too: a word the server reads as its own (CURRENT_USER) gives a column of that name
    for (place, value) in run.results[0].rows[0].iter().enumerate() {
        let CellValue::Text(text) = value else {
            panic!("{} is {value:?}", list[place]);
        };
        assert_eq!(text, &place.to_string(), "{}", list[place]);
    }

    for table in tables {
        let column = columns
            .iter()
            // (MySQL of Windows keeps the name of a table in small letters)
            .find(|column| column.table.eq_ignore_ascii_case(table))
            .unwrap_or_else(|| panic!("{table} is not offered"));
        let sql = format!("SELECT id FROM {}", column.table_sql);
        run_and_count(driver, database, &sql).await;
        run_drop(driver, database, &quote(table)).await;
    }
    run_drop(driver, database, "offered_words").await;
}

/// A table with one row: each column holds its own place (0, 1, 2...)
async fn make_table(
    driver: &dyn Driver,
    database: &str,
    table_sql: &str,
    names: &[&str],
    quote: fn(&str) -> String,
) {
    run_drop(driver, database, table_sql).await;
    let columns: Vec<String> = names
        .iter()
        .map(|name| format!("{} INT", quote(name)))
        .collect();
    let values: Vec<String> = (0..names.len()).map(|place| place.to_string()).collect();
    let made = format!("CREATE TABLE {table_sql} ({})", columns.join(", "));
    run(driver, database, &made).await;
    let filled = format!("INSERT INTO {table_sql} VALUES ({})", values.join(", "));
    run(driver, database, &filled).await;
}

async fn run_and_count(driver: &dyn Driver, database: &str, sql: &str) {
    let run = run(driver, database, sql).await;
    assert_eq!(run.results[0].rows.len(), 1, "{sql}");
}

async fn run_drop(driver: &dyn Driver, database: &str, table_sql: &str) {
    let sql = format!("DROP TABLE IF EXISTS {table_sql}");
    run(driver, database, &sql).await;
}

async fn run(driver: &dyn Driver, database: &str, sql: &str) -> QueryRun {
    let run = driver.run_query(database, sql, true).await.unwrap();
    assert_eq!(run.error, None, "{sql}");
    run
}
