// Bismillah
//
// common/conditions.rs - Ozden DB v0.4
// What the window of the WHERE must do on every kind of database: the rows its conditions find, the same conditions
// read back from their text, and the values of a column its list offers. A condition written by hand finds the same rows
// after the window was opened and closed with Apply.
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
/// The table of the conditions written by hand: texts that read as numbers, numbers, a day with its hours
const CODES: &str = "codes";

/// The table of the test. moment: the type of a day with its hours in this kind
pub fn make_sql(moment: &str) -> String {
    format!(
        "CREATE TABLE {TABLE} (id INT PRIMARY KEY, name VARCHAR(40), n INT, made {moment}); \
         INSERT INTO {TABLE} VALUES \
         (1, 'Ada', 10, '2026-11-29 23:59:59'), \
         (2, 'bo%b', 20, '2026-11-30 00:00:00'), \
         (3, NULL, 30, '2026-11-30 23:59:59'), \
         (4, 'a_da', NULL, '2026-12-01 00:00:00'), \
         (5, '', 50, NULL); \
         CREATE TABLE {CODES} (id INT PRIMARY KEY, code VARCHAR(10), n INT, price DECIMAL(8,2), made {moment}); \
         INSERT INTO {CODES} VALUES \
         (1, '0012', 12, 9.50, '2026-11-29 23:59:59'), \
         (2, '12', -3, 10.00, '2026-11-30 00:00:00'), \
         (3, '12X', 0, 100.00, '2026-11-30 14:00:00'), \
         (4, '0012', 5, NULL, '2026-12-01 00:00:00'), \
         (5, '-3', NULL, -1.00, NULL), \
         (6, '', 10, 1.50, '2026-12-01 00:00:01'), \
         (7, NULL, 1, 12.00, '2026-12-31 00:00:00');"
    )
}

/// driver: its database has the table of make_sql()
pub async fn check(driver: &dyn Driver, database: &str) {
    check_rows(driver, database).await;
    check_values(driver, database).await;
    check_by_hand(driver, database).await;
}

async fn check_rows(driver: &dyn Driver, database: &str) {
    use FilterAsk::*;
    let columns = columns_of(driver, database, TABLE).await;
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
    // a space around a day or a number (a paste) changes nothing
    for (column, from, to, expected) in [
        ("made", "2026-11-30", "2026-11-30 ", "2 3"),
        ("made", " 2026-11-30\t", "2026-11-30", "2 3"),
        ("n", "10 ", " 20", "1 2"),
    ] {
        let written = driver.filter_text(&columns, &[row(column, Between, &[from, to])]);
        let page = driver
            .table_page(&request(database, &written.filter))
            .await
            .unwrap_or_else(|error| panic!("{}: {error}", written.filter));
        let ids: Vec<&str> = page.rows.iter().map(|row| text_of(&row[0])).collect();
        assert_eq!(
            ids.join(" "),
            expected,
            "{from:?} {to:?}: {}",
            written.filter
        );
    }
}

/// The columns of a table as the page gives them to the window
async fn columns_of(driver: &dyn Driver, database: &str, table: &str) -> Vec<FilterColumn> {
    let mut asked = request(database, "");
    asked.table = table.to_string();
    let page = driver.table_page(&asked).await.unwrap();
    page.info
        .columns
        .iter()
        .map(|column| FilterColumn {
            name: column.name.clone(),
            kind: column.kind.clone(),
            type_name: column.type_name.clone(),
            base_type: column.base_type.clone(),
        })
        .collect()
}

/// The window opened on a condition of the person, and Apply pressed with nothing changed
async fn check_by_hand(driver: &dyn Driver, database: &str) {
    const SIGNS: &[&str] = &["=", "<>", "!=", "<", "<=", ">", ">=", "LIKE", "NOT LIKE"];
    const VALUES: &[&str] = &[
        "12",
        "0012",
        "-3",
        "10.0",
        "1e1",
        "'12'",
        "'0012'",
        "'-3'",
        "'10.00'",
        "' 12'",
        "'12X'",
        "''",
        "'2026-11-30'",
        "'2026-11-30 '",
        "'2026-12-01 00:00:00'",
        "20261130",
    ];
    let columns = columns_of(driver, database, CODES).await;
    let mut conditions = Vec::new();
    for column in ["code", "n", "price", "made"] {
        for value in VALUES {
            for sign in SIGNS {
                conditions.push(format!("{column} {sign} {value}"));
            }
            conditions.push(format!("{column} IN ({value}, 5)"));
            conditions.push(format!("{column} NOT IN ({value})"));
            conditions.push(format!("{column} BETWEEN {value} AND 12"));
            conditions.push(format!("({column} = {value} OR {column} IS NULL)"));
            conditions.push(format!("{column} >= {value} AND {column} < '2026-12-01'"));
            // (limits that take a NULL: one range of days would lose the rows of NULL)
            let or_null = format!(" OR {column} IS NULL");
            for (first, last) in [(&*or_null, ""), ("", &*or_null), (&*or_null, &*or_null)] {
                conditions.push(format!(
                    "({column} >= {value}{first}) AND ({column} < '2026-12-01'{last})"
                ));
            }
        }
    }
    let mut found_by = 0;
    let mut wrong = Vec::new();
    for condition in &conditions {
        // (an error of the server: PostgreSQL compares no text with a number)
        let Some(before) = ids_of(driver, database, condition).await else {
            continue;
        };
        found_by += 1;
        let written = driver.filter_text(&columns, &driver.filter_rows(&columns, condition));
        if written.filter == *condition {
            continue;
        }
        let after = ids_of(driver, database, &written.filter).await;
        if after.as_ref() != Some(&before) {
            let text = &written.filter;
            wrong.push(format!("{condition}: {before}; {text}: {after:?}"));
        }
    }
    assert!(found_by > 100, "{found_by}");
    assert!(wrong.is_empty(), "{}\n{}", wrong.len(), wrong.join("\n"));
}

async fn ids_of(driver: &dyn Driver, database: &str, condition: &str) -> Option<String> {
    let sql = format!("SELECT id FROM {CODES} WHERE {condition} ORDER BY id");
    let run = driver.run_query(database, &sql, false).await.unwrap();
    if run.error.is_some() {
        return None;
    }
    let ids: Vec<&str> = run.results[0]
        .rows
        .iter()
        .map(|row| text_of(&row[0]))
        .collect();
    Some(ids.join(" "))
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
        listed_for: None,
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
