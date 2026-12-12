// Bismillah
//
// common/conditions.rs - Ozden DB v0.4
// What the window of the WHERE must do on every kind of database: the rows its conditions find, the same conditions
// read back from their text, and the values of a column its list offers.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use ozden_db_core::{
    CellValue, Driver, FilterAsk, FilterColumn, FilterRow, PageRequest, ValuesRequest,
};

const TABLE: &str = "asked";

/// The table of the test. moment: the type of a day with its hours in this kind
pub fn make_sql(moment: &str) -> String {
    format!(
        "CREATE TABLE {TABLE} (id INT PRIMARY KEY, name VARCHAR(40), n INT, made {moment}); \
         INSERT INTO {TABLE} VALUES \
         (1, 'Ada', 10, '2026-11-29 23:59:59'), \
         (2, 'bo%b', 20, '2026-11-30 00:00:00'), \
         (3, NULL, 30, '2026-11-30 23:59:59'), \
         (4, 'a_da', NULL, '2026-12-01 00:00:00'), \
         (5, '', 50, NULL);"
    )
}

/// driver: its database has the table of make_sql()
pub async fn check(driver: &dyn Driver, database: &str) {
    check_rows(driver, database).await;
    check_values(driver, database).await;
}

async fn check_rows(driver: &dyn Driver, database: &str) {
    use FilterAsk::*;
    let first = driver.table_page(&request(database, "")).await.unwrap();
    let columns: Vec<FilterColumn> = first
        .info
        .columns
        .iter()
        .map(|column| FilterColumn {
            name: column.name.clone(),
            kind: column.kind.clone(),
            type_name: column.type_name.clone(),
        })
        .collect();
    let cases: Vec<(Vec<FilterRow>, &str)> = vec![
        (vec![], "1 2 3 4 5"),
        (vec![row("n", Equals, &["20"])], "2"),
        // the last day is whole, the next one begins after it
        (
            vec![row("made", Between, &["2026-11-30", "2026-11-30"])],
            "2 3",
        ),
        (
            vec![row(
                "made",
                Between,
                &["2026-11-29 23:59:59", "2026-11-30 00:00:00"],
            )],
            "1 2",
        ),
        (vec![row("n", Between, &["10", "20"])], "1 2"),
        // NULL is not equal and not different to any value
        (vec![row("name", NotEquals, &["Ada"])], "2 4 5"),
        (vec![with_null(row("name", NotEquals, &["Ada"]))], "2 3 4 5"),
        (vec![row("name", IsNull, &[])], "3"),
        (vec![row("name", IsNotNull, &[])], "1 2 4 5"),
        (vec![row("name", Equals, &[""])], "5"),
        // a wildcard of LIKE in the text is a letter, and the case is not counted
        (vec![row("name", Contains, &["%"])], "2"),
        (vec![row("name", Contains, &["_"])], "4"),
        (vec![row("name", Contains, &["ADA"])], "1"),
        (vec![row("name", StartsWith, &["a"])], "1 4"),
        (vec![row("name", EndsWith, &["DA"])], "1 4"),
        (vec![row("n", InList, &["10", "50"])], "1 5"),
        (vec![with_null(row("n", InList, &["10", "50"]))], "1 4 5"),
        (vec![row("n", NotInList, &["10", "20"])], "3 5"),
        (vec![with_null(row("n", NotInList, &["10", "20"]))], "3 4 5"),
        // a frame of ANDs beside an OR
        (
            vec![
                row("n", Equals, &["10"]),
                or(row("n", GreaterOrEqual, &["20"])),
                row("name", IsNotNull, &[]),
            ],
            "1 2 5",
        ),
        (
            vec![
                row("n", GreaterOrEqual, &["20"]),
                row("n", LessOrEqual, &["30"]),
                or(row("name", Equals, &[""])),
            ],
            "2 3 5",
        ),
        // the OR of a condition written by hand stays in it
        (
            vec![
                row("n", Greater, &["10"]),
                row("", Sql, &["id = 2 OR id = 1"]),
            ],
            "2",
        ),
        (vec![row("", Sql, &["id = 2 OR id = 1"])], "1 2"),
    ];
    for (rows, expected) in cases {
        let written = driver.filter_text(&columns, &rows);
        assert!(
            written.errors.iter().all(String::is_empty),
            "{rows:?}: {:?}",
            written.errors
        );
        let page = driver
            .table_page(&request(database, &written.filter))
            .await
            .unwrap_or_else(|error| panic!("{}: {error}", written.filter));
        let ids: Vec<&str> = page.rows.iter().map(|row| text_of(&row[0])).collect();
        assert_eq!(ids.join(" "), expected, "{}", written.filter);
        let is_by_hand_alone = rows.len() == 1 && rows[0].ask == Sql;
        if !is_by_hand_alone {
            let read = driver.filter_rows(&columns, &written.filter);
            assert_eq!(read, rows, "{}", written.filter);
        }
    }
}

async fn check_values(driver: &dyn Driver, database: &str) {
    for (column, search, limit, expected, has_more) in [
        ("n", "", 10, vec!["10", "20", "30", "50"], false),
        ("n", "", 4, vec!["10", "20", "30", "50"], false),
        ("n", "", 2, vec!["10", "20"], true),
        ("name", "B", 10, vec!["bo%b"], false),
        ("name", "%", 10, vec!["bo%b"], false),
        ("name", "nobody", 10, vec![], false),
    ] {
        let request = ValuesRequest {
            database: database.to_string(),
            table: TABLE.to_string(),
            column: column.to_string(),
            search: search.to_string(),
            limit,
            cancel_key: "values-1".to_string(),
        };
        let found = driver.column_values(&request).await.unwrap();
        assert_eq!(
            (found.values, found.has_more),
            (
                expected.iter().map(|text| text.to_string()).collect(),
                has_more
            ),
            "{column} {search} {limit}"
        );
    }
    let unknown = ValuesRequest {
        database: database.to_string(),
        table: TABLE.to_string(),
        column: "nobody".to_string(),
        search: String::new(),
        limit: 10,
        cancel_key: String::new(),
    };
    let error = driver.column_values(&unknown).await.unwrap_err();
    assert_eq!(error, "The table has no column \"nobody\".");
}

fn request(database: &str, filter: &str) -> PageRequest {
    PageRequest {
        database: database.to_string(),
        table: TABLE.to_string(),
        filter: filter.to_string(),
        order_by: "id".to_string(),
        descending: false,
        offset: 0,
        limit: 10,
        skip_count: false,
        known_total: None,
        cancel_key: String::new(),
    }
}

fn text_of(cell: &CellValue) -> &str {
    match cell {
        CellValue::Text(text) => text,
        other => panic!("{other:?}"),
    }
}

fn row(column: &str, ask: FilterAsk, values: &[&str]) -> FilterRow {
    FilterRow {
        column: column.to_string(),
        ask,
        values: values.iter().map(|value| value.to_string()).collect(),
        ..Default::default()
    }
}

fn or(row: FilterRow) -> FilterRow {
    FilterRow { is_or: true, ..row }
}

fn with_null(row: FilterRow) -> FilterRow {
    FilterRow {
        with_null: true,
        ..row
    }
}
