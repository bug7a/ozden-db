// Bismillah
//
// import.rs - Ozden DB v0.3
// A CSV FILE INTO A TABLE, on the test server of the project, in tables of their own (ozden_safety): a table exported
// and imported again comes back the same (its checksum), a bad value or a key that is there already writes nothing
// and names its line, and a MyISAM table says how many rows stay written.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

mod common;

use common::{n_of, open, run_safely, safety_table, SAFETY_DATABASE};
use ozden_db_core::{CellValue, CsvFile, CsvImport, CsvOptions, Driver, ExportFormat, PageRequest};
use std::io::BufRead;

fn import_of(table: &str, columns: &[&str]) -> CsvImport {
    CsvImport {
        database: SAFETY_DATABASE.to_string(),
        table: table.to_string(),
        options: CsvOptions {
            delimiter: ",".to_string(),
            has_header: true,
        },
        columns: columns.iter().map(|name| Some(name.to_string())).collect(),
    }
}

async fn import_text(driver: &dyn Driver, import: &CsvImport, text: &str) -> Result<u64, String> {
    let mut input: &[u8] = text.as_bytes();
    driver.import_csv(import, &mut input).await
}

async fn count_of(driver: &dyn Driver, table: &str) -> String {
    let run = run_safely(driver, &format!("SELECT COUNT(*) FROM `{table}`")).await;
    match &run.results[0].rows[0][0] {
        CellValue::Text(text) => text.clone(),
        other => panic!("{other:?}"),
    }
}

async fn checksum(driver: &dyn Driver, table: &str) -> CellValue {
    let run = driver
        .run_query("", &format!("CHECKSUM TABLE {table}"), false)
        .await
        .unwrap();
    run.results[0].rows[0][1].clone()
}

#[tokio::test]
async fn an_exported_table_comes_back_the_same() {
    let driver = open().await;
    safety_table(driver.as_ref(), "import_holder", "InnoDB").await;
    for table in ["customers", "products", "odd `name"] {
        let quoted = table.replace('`', "``");
        let copy = format!("import {quoted}");
        let made = run_safely(
            driver.as_ref(),
            &format!("DROP TABLE IF EXISTS `{copy}`; CREATE TABLE `{copy}` LIKE shop.`{quoted}`"),
        )
        .await;
        assert_eq!(made.error, None, "{table}");
        let request = PageRequest {
            database: "shop".to_string(),
            table: table.to_string(),
            filter: String::new(),
            order_by: String::new(),
            descending: false,
            offset: 0,
            limit: 0,
            known_total: None,
            cancel_key: String::new(),
            skip_count: false,
            listed_for: None,
        };
        let mut file: Vec<u8> = Vec::new();
        let exported = driver
            .export_table(&request, ExportFormat::Csv, &mut file)
            .await
            .unwrap();
        let info = driver.table_info("shop", table).await.unwrap();
        let names: Vec<&str> = info
            .columns
            .iter()
            .map(|column| column.name.as_str())
            .collect();
        let import = import_of(&copy.replace("``", "`"), &names);
        let mut input: &[u8] = &file;
        let imported = driver.import_csv(&import, &mut input).await.unwrap();
        assert_eq!(imported, exported.rows, "{table}");
        assert_eq!(
            checksum(driver.as_ref(), &format!("shop.`{quoted}`")).await,
            checksum(driver.as_ref(), &format!("{SAFETY_DATABASE}.`{copy}`")).await,
            "{table} came back the same"
        );
        run_safely(driver.as_ref(), &format!("DROP TABLE `{copy}`")).await;
    }
    run_safely(driver.as_ref(), "DROP TABLE import_holder").await;
    driver.close().await;
}

/// Another program writes the file again, with its columns in another order, while its rows go into the table
#[tokio::test]
async fn a_file_written_again_during_its_import_writes_nothing() {
    let driver = open().await;
    let path = std::env::temp_dir().join("ozden-db-test-rewritten.csv");
    for (engine, stays) in [("InnoDB", false), ("MyISAM", true)] {
        safety_table(driver.as_ref(), "import_rewritten", engine).await;
        run_safely(driver.as_ref(), "TRUNCATE TABLE import_rewritten").await;
        let text_of = |swapped: bool| {
            let rows = (1..=20_000u32).map(|id| match swapped {
                true => format!("{:05},{id:05}\n", 70_000 + id),
                false => format!("{id:05},{:05}\n", 70_000 + id),
            });
            format!("id,n\n{}", rows.collect::<String>())
        };
        std::fs::write(&path, text_of(false)).unwrap();
        let mut file = CsvFile::open(path.to_str().unwrap()).unwrap();
        // (its first bytes are read before the change)
        file.input.fill_buf().unwrap();
        std::fs::write(&path, text_of(true)).unwrap();
        let import = import_of("import_rewritten", &["id", "n"]);
        let error = driver
            .import_csv(&import, &mut file.input)
            .await
            .unwrap_err();
        assert!(error.starts_with("CSV_CHANGED "), "{engine}: {error}");
        assert_eq!(error.contains("stay written"), stays, "{engine}: {error}");
        let count = count_of(driver.as_ref(), "import_rewritten").await;
        assert_eq!(count != "0", stays, "{engine}: {count} rows");
        let swapped = run_safely(
            driver.as_ref(),
            "SELECT COUNT(*) FROM import_rewritten WHERE id >= 70000",
        )
        .await;
        assert_eq!(
            swapped.results[0].rows[0][0],
            CellValue::Text("0".to_string())
        );
    }
    run_safely(driver.as_ref(), "DROP TABLE import_rewritten").await;
    std::fs::remove_file(&path).unwrap();
    driver.close().await;
}

#[tokio::test]
async fn a_bad_row_writes_nothing_and_names_its_line() {
    let driver = open().await;
    safety_table(driver.as_ref(), "import_bad", "InnoDB").await;
    let import = import_of("import_bad", &["id", "n"]);

    let error = import_text(driver.as_ref(), &import, "id,n\n3,30\n4,abc\n5,50\n")
        .await
        .unwrap_err();
    assert!(error.starts_with("Line 3: Error 1366 "), "{error}");
    assert!(error.ends_with("Nothing is imported."), "{error}");
    assert!(!error.contains(" at row "), "{error}");
    assert_eq!(count_of(driver.as_ref(), "import_bad").await, "2");

    let error = import_text(driver.as_ref(), &import, "id,n\n3,30\n1,99\n")
        .await
        .unwrap_err();
    assert!(
        error.starts_with("A row of the lines 2-3: Error 1062 "),
        "{error}"
    );
    assert_eq!(n_of(driver.as_ref(), "import_bad", 1).await, "10");
    assert_eq!(count_of(driver.as_ref(), "import_bad").await, "2");

    let error = import_text(driver.as_ref(), &import, "id,n\n3,30\n4,40,x\n")
        .await
        .unwrap_err();
    assert!(
        error.starts_with("Line 3: it has 3 values, the first row has 2."),
        "{error}"
    );

    let mut wrong_column = import_of("import_bad", &["id", "nope"]);
    assert!(import_text(driver.as_ref(), &wrong_column, "a,b\n")
        .await
        .is_err());
    wrong_column.columns = vec![None, None];
    assert!(import_text(driver.as_ref(), &wrong_column, "a,b\n")
        .await
        .is_err());

    let mut skipped = import_of("import_bad", &["id", "n"]);
    skipped.columns.push(None);
    let imported = import_text(
        driver.as_ref(),
        &skipped,
        "id,n,note\n3,30,not imported\n4,40,\n",
    )
    .await
    .unwrap();
    assert_eq!(imported, 2);
    assert_eq!(n_of(driver.as_ref(), "import_bad", 4).await, "40");
    run_safely(driver.as_ref(), "DROP TABLE import_bad").await;
    driver.close().await;
}

#[tokio::test]
async fn a_myisam_import_says_what_stays_written() {
    let driver = open().await;
    safety_table(driver.as_ref(), "import_myisam", "MyISAM").await;
    let import = import_of("import_myisam", &["id", "n"]);
    let error = import_text(driver.as_ref(), &import, "id,n\n3,30\n4,40\nx,50\n")
        .await
        .unwrap_err();
    assert!(error.starts_with("Line 4: Error 1366 "), "{error}");
    assert!(
        error.contains(
            "MyISAM: it can not take changes back, so the 2 rows before this line stay written."
        ),
        "{error}"
    );
    assert_eq!(count_of(driver.as_ref(), "import_myisam").await, "4");
    run_safely(driver.as_ref(), "DROP TABLE import_myisam").await;
    driver.close().await;
}

#[tokio::test]
async fn a_null_of_a_file_of_one_column_is_a_row() {
    let driver = open().await;
    safety_table(driver.as_ref(), "import_nulls", "InnoDB").await;
    let made = run_safely(
        driver.as_ref(),
        "DROP TABLE import_nulls; CREATE TABLE import_nulls (id INT AUTO_INCREMENT PRIMARY KEY, v VARCHAR(9))",
    )
    .await;
    assert_eq!(made.error, None);
    let import = import_of("import_nulls", &["v"]);
    let imported = import_text(driver.as_ref(), &import, "v\r\n\r\nx\r\n\r\n\"\"\r\n").await;
    assert_eq!(imported, Ok(4));
    let run = run_safely(
        driver.as_ref(),
        "SELECT GROUP_CONCAT(IFNULL(QUOTE(v), 'NULL') ORDER BY id SEPARATOR ' ') FROM import_nulls",
    )
    .await;
    assert_eq!(
        run.results[0].rows[0][0],
        CellValue::Text("NULL 'x' NULL ''".to_string())
    );
    run_safely(driver.as_ref(), "DROP TABLE import_nulls").await;
    driver.close().await;
}

/// A value its column would round with no error (a strict sql_mode too) stops the import, and no row of it stays
#[tokio::test]
async fn a_value_its_column_would_round_stops_the_import() {
    let driver = open().await;
    safety_table(driver.as_ref(), "import_round", "InnoDB").await;
    let made = run_safely(
        driver.as_ref(),
        "DROP TABLE import_round; \
         CREATE TABLE import_round (id INT PRIMARY KEY, amount DECIMAL(8,2), seen DATETIME)",
    )
    .await;
    assert_eq!(made.error, None);
    let import = import_of("import_round", &["id", "amount", "seen"]);
    for (file, rounded) in [
        ("id,amount,seen\n1,12.500,\n2,12.345,\n", "12.345"),
        ("id,amount,seen\n1,1,\n2.5,1,\n", "2.5"),
        (
            "id,amount,seen\n1,1,2026-01-01 10:00:00\n2,1,2026-01-01 10:00:00.6\n",
            "2026-01-01 10:00:00.6",
        ),
        // a time of digits only: MySQL takes it as 2026-12-11 12:34:57
        (
            "id,amount,seen\n1,1,20261211123456\n2,1,20261211123456.600\n",
            "20261211123456.600",
        ),
    ] {
        let error = import_text(driver.as_ref(), &import, file)
            .await
            .unwrap_err();
        assert!(
            error.starts_with("Line 3: ")
                && error.contains(&format!("would not keep {rounded} as it is")),
            "{error}"
        );
        assert!(error.ends_with("Nothing is imported."), "{error}");
        assert_eq!(count_of(driver.as_ref(), "import_round").await, "0");
    }
    let kept = import_text(
        driver.as_ref(),
        &import,
        "id,amount,seen\n1,12.500,2026-01-01 10:00:00.000\n2,1.2e1,\n",
    )
    .await;
    assert_eq!(kept, Ok(2));
    let run = run_safely(
        driver.as_ref(),
        "SELECT GROUP_CONCAT(amount ORDER BY id) FROM import_round",
    )
    .await;
    assert_eq!(
        run.results[0].rows[0][0],
        CellValue::Text("12.50,12.00".to_string())
    );
    run_safely(driver.as_ref(), "DROP TABLE import_round").await;
    driver.close().await;
}

/// A JSON whose column would keep another number (a DOUBLE) stops the import (MySQL; MariaDB keeps the text)
#[tokio::test]
async fn a_json_whose_number_would_change_stops_the_import() {
    let driver = open().await;
    let is_mariadb = driver.server_version().to_lowercase().contains("mariadb");
    safety_table(driver.as_ref(), "import_json", "InnoDB").await;
    let made = run_safely(
        driver.as_ref(),
        "DROP TABLE import_json; CREATE TABLE import_json (id INT PRIMARY KEY, doc JSON)",
    )
    .await;
    assert_eq!(made.error, None);
    let import = import_of("import_json", &["id", "doc"]);
    let file =
        "id,doc\n1,\"{\"\"n\"\": 9007199254740993}\"\n2,\"{\"\"n\"\": 123456789.123456789}\"\n";
    let imported = import_text(driver.as_ref(), &import, file).await;
    if is_mariadb {
        assert_eq!(imported, Ok(2));
    } else {
        let error = imported.unwrap_err();
        assert!(
            error.starts_with("Line 3: \"doc\" would not keep ")
                && error.contains("a JSON of MySQL keeps the number 123456789.123456789"),
            "{error}"
        );
        assert_eq!(count_of(driver.as_ref(), "import_json").await, "0");
    }
    run_safely(driver.as_ref(), "DROP TABLE import_json").await;
    driver.close().await;
}

/// A number a file gives an ENUM or a SET is a value of its list or stops the import: the server would take "2" for the
/// second value. A JSON with a key written twice stops it too (one of its values would be lost)
#[tokio::test]
async fn a_value_its_column_would_change_stops_the_import() {
    let driver = open().await;
    let is_mariadb = driver.server_version().to_lowercase().contains("mariadb");
    safety_table(driver.as_ref(), "import_states", "InnoDB").await;
    let made = run_safely(
        driver.as_ref(),
        "DROP TABLE import_states; CREATE TABLE import_states (id INT PRIMARY KEY, \
         state ENUM('new','done'), size ENUM('2','1'), flags SET('a','b'), doc JSON)",
    )
    .await;
    assert_eq!(made.error, None);
    for (column, value) in [("state", "2"), ("flags", "3")] {
        let import = import_of("import_states", &["id", column]);
        let file = format!("id,{column}\n1,\n2,{value}\n");
        let error = import_text(driver.as_ref(), &import, &file)
            .await
            .unwrap_err();
        assert!(
            error.starts_with(&format!(
                "Line 3: \"{column}\" would not keep {value} as it is"
            )) && error.contains("none of its values"),
            "{error}"
        );
        assert_eq!(count_of(driver.as_ref(), "import_states").await, "0");
    }
    let import = import_of("import_states", &["id", "state", "size"]);
    let file = "id,state,size\n1,done,1\n2,new,2\n";
    assert_eq!(import_text(driver.as_ref(), &import, file).await, Ok(2));
    let run = run_safely(
        driver.as_ref(),
        "SELECT GROUP_CONCAT(state, size ORDER BY id) FROM import_states",
    )
    .await;
    assert_eq!(
        run.results[0].rows[0][0],
        CellValue::Text("done1,new2".to_string())
    );
    let import = import_of("import_states", &["id", "doc"]);
    let file = "id,doc\n3,\"{\"\"a\"\": 1, \"\"a\"\": 2}\"\n";
    let imported = import_text(driver.as_ref(), &import, file).await;
    assert_eq!(imported.is_ok(), is_mariadb, "{imported:?}");
    run_safely(driver.as_ref(), "DROP TABLE import_states").await;
    driver.close().await;
}

/// A 0 of a file in an AUTO_INCREMENT column is kept (a table may hold a row 0, as a dump of mysqldump keeps it); an
/// empty value and a column the file does not give still get the next number
#[tokio::test]
async fn a_zero_of_an_auto_increment_column_is_kept() {
    let driver = open().await;
    safety_table(driver.as_ref(), "import_zero", "InnoDB").await;
    let made = run_safely(
        driver.as_ref(),
        "DROP TABLE import_zero; \
         CREATE TABLE import_zero (id INT AUTO_INCREMENT PRIMARY KEY, v VARCHAR(20))",
    )
    .await;
    assert_eq!(made.error, None);
    let both = import_of("import_zero", &["id", "v"]);
    let imported = import_text(driver.as_ref(), &both, "id,v\n0,original\n,empty id\n").await;
    assert_eq!(imported, Ok(2));
    let only_v = import_of("import_zero", &["v"]);
    let imported = import_text(driver.as_ref(), &only_v, "v\nno id\n").await;
    assert_eq!(imported, Ok(1));
    // WHY "a next number" and not 2: InnoDB may keep numbers for the rows of a statement, and leave some unused
    let run = run_safely(
        driver.as_ref(),
        "SELECT GROUP_CONCAT(IF(id > 1 AND v = 'no id', 'a next number', CONCAT(id, '=', v)) ORDER BY id \
         SEPARATOR ' ') FROM import_zero",
    )
    .await;
    assert_eq!(
        run.results[0].rows[0][0],
        CellValue::Text("0=original 1=empty id a next number".to_string())
    );
    run_safely(driver.as_ref(), "DROP TABLE import_zero").await;
    driver.close().await;
}

/// A trigger that writes into a MyISAM table: a failed import takes back the rows of the InnoDB table, not what the
/// trigger wrote there, and its error says so (no "Nothing is imported" alone)
#[tokio::test]
async fn a_failed_import_names_what_its_triggers_left_written() {
    let driver = open().await;
    safety_table(driver.as_ref(), "import_logged", "InnoDB").await;
    let made = run_safely(
        driver.as_ref(),
        "DROP TABLE IF EXISTS import_log; \
         CREATE TABLE import_log (n INT) ENGINE = MyISAM; \
         CREATE TRIGGER import_logged_write AFTER INSERT ON import_logged \
             FOR EACH ROW INSERT INTO import_log VALUES (NEW.n)",
    )
    .await;
    assert_eq!(made.error, None);
    let info = driver
        .table_info(SAFETY_DATABASE, "import_logged")
        .await
        .unwrap();
    assert!(info.is_transactional);
    assert_eq!(
        info.kept_by_triggers,
        vec!["import_log (MyISAM)".to_string()]
    );
    let import = import_of("import_logged", &["id", "n"]);
    let error = import_text(driver.as_ref(), &import, "id,n\n3,30\n4,40\n5,x\n")
        .await
        .unwrap_err();
    assert!(
        error.ends_with(
            "Nothing is imported into import_logged. What its triggers wrote into import_log (MyISAM) stays: \
             that table can not take changes back."
        ),
        "{error}"
    );
    assert_eq!(count_of(driver.as_ref(), "import_logged").await, "2");
    // a table with no trigger of its own says nothing
    let untouched = driver
        .table_info(SAFETY_DATABASE, "import_log")
        .await
        .unwrap();
    assert!(untouched.kept_by_triggers.is_empty());
    run_safely(driver.as_ref(), "DROP TABLE import_logged, import_log").await;
    driver.close().await;
}
