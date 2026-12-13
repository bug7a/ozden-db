// Bismillah
//
// common/locked.rs - Ozden DB v0.4
// What a read-only connection must do on every kind of database: it reads, and whatever tries to write through it is
// refused and writes nothing. The table of the test is kept (id, the key, and n) with the rows (1, 10) and (2, 20).
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use ozden_db_core::{
    CellEdit, CellValue, CsvImport, CsvOptions, DatabaseChange, DatabaseExport, DatabaseImport,
    Driver, DumpContent, ExportFormat, PageRequest, Progress, RowChange, SchemaChange, TableEdits,
};

const TABLE: &str = "kept";
const SESSION: &str = "tab-1";
const ROWS_SQL: &str = "SELECT id, n FROM kept ORDER BY id";

/// free: a connection that may write (it made the table), to see what is in it. writes: the statements of the kind
/// that write, beside the ones every kind has
pub async fn check(free: &dyn Driver, locked: &dyn Driver, database: &str, writes: &[&str]) {
    let common = [
        "DELETE FROM kept",
        "DELETE FROM kept WHERE id = 1",
        "UPDATE kept SET n = 0 WHERE id = 1",
        "INSERT INTO kept VALUES (3, 30)",
        "CREATE TABLE kept_not (id INT)",
        "DROP TABLE kept",
        "ALTER TABLE kept ADD COLUMN more INT",
        "SELECT 1; DELETE FROM kept WHERE id = 1",
        "BEGIN; DELETE FROM kept WHERE id = 1; COMMIT",
    ];
    for sql in common.iter().chain(writes) {
        for session in ["", SESSION] {
            let run = match session {
                "" => locked.run_query(database, sql, true).await,
                _ => locked.run_in_session(session, database, sql, true).await,
            };
            assert!(run.unwrap().error.is_some(), "it ran: {sql}");
            assert_eq!(
                rows_of(free, database).await,
                ["1 10", "2 20"],
                "after {sql}"
            );
        }
        // WHY: a BEGIN before the refused statement leaves its transaction open in the session
        locked.close_session(SESSION).await;
    }
    check_what_reads(locked, database).await;
    check_whole_database(locked, database).await;
    check_the_writers(locked, database).await;
    assert_eq!(rows_of(free, database).await, ["1 10", "2 20"]);
}

async fn check_what_reads(locked: &dyn Driver, database: &str) {
    let page = locked.table_page(&request(database)).await.unwrap();
    assert_eq!(page.rows.len(), 2);
    assert!(!page.info.can_edit);
    assert_eq!(page.info.read_only_reason, "This connection is read only.");
    assert!(!locked.table_info(database, TABLE).await.unwrap().can_edit);
    assert_eq!(rows_of(locked, database).await, ["1 10", "2 20"]);

    // A transaction that reads, over three runs of a tab
    for (sql, is_open) in [("BEGIN", true), (ROWS_SQL, true), ("COMMIT", false)] {
        let run = locked
            .run_in_session(SESSION, database, sql, false)
            .await
            .unwrap();
        assert_eq!(run.error, None, "{sql}");
        assert_eq!(run.in_transaction, is_open, "{sql}");
    }

    let mut file: Vec<u8> = Vec::new();
    let exported = locked
        .export_query(SESSION, database, ROWS_SQL, ExportFormat::Csv, &mut file)
        .await
        .unwrap();
    assert_eq!(exported.rows, 2);
    let exported = locked
        .export_table(
            &request(database),
            ExportFormat::SqlWithStructure,
            &mut file,
        )
        .await
        .unwrap();
    assert_eq!(exported.rows, 2);
}

/// A file of the whole database only reads; a file read back writes
async fn check_whole_database(locked: &dyn Driver, database: &str) {
    let request = DatabaseExport {
        database: database.to_string(),
        content: DumpContent::All,
        tables: Some(vec![TABLE.to_string()]),
        cancel_key: String::new(),
    };
    let mut file: Vec<u8> = Vec::new();
    let exported = locked
        .export_database(&request, &Progress::default(), &mut file)
        .await
        .unwrap();
    assert_eq!((exported.tables.len(), exported.tables[0].rows), (1, 2));

    // WHY the file is a right one: only the lock refuses it
    let name = format!("ozden-db-test-locked-{}.sql", std::process::id());
    let path = std::env::temp_dir().join(name);
    std::fs::write(&path, &file).unwrap();
    for place in ["kept_not", database] {
        let request = DatabaseImport {
            database: place.to_string(),
            cancel_key: String::new(),
        };
        let imported = locked
            .import_database(&request, &path, &Progress::default())
            .await;
        let error = imported.unwrap_err();
        assert!(error.contains("This connection is read only"), "{error}");
    }
    std::fs::remove_file(path).unwrap();
}

async fn check_the_writers(locked: &dyn Driver, database: &str) {
    let cell = |value: &str| CellEdit {
        column: "n".to_string(),
        value: Some(value.to_string()),
        ..Default::default()
    };
    let edits = TableEdits {
        updates: vec![RowChange {
            key: vec![Some("1".to_string())],
            values: vec![cell("11")],
            old: vec![cell("10")],
        }],
        ..Default::default()
    };
    assert!(locked.save_changes(database, TABLE, &edits).await.is_err());
    assert!(locked.save_sql(database, TABLE, &edits).await.is_err());

    let drop = SchemaChange::DropTable;
    assert!(locked.schema_sql(database, TABLE, &drop).await.is_err());
    assert!(locked.change_schema(database, TABLE, &drop).await.is_err());

    for change in [DatabaseChange::Create, DatabaseChange::Drop] {
        assert!(locked.database_sql("kept_not", change).is_err());
        assert!(locked.change_database("kept_not", change).await.is_err());
        assert!(locked.change_database(database, change).await.is_err());
    }

    let import = CsvImport {
        database: database.to_string(),
        table: TABLE.to_string(),
        options: CsvOptions {
            delimiter: ",".to_string(),
            has_header: true,
        },
        columns: vec![Some("id".to_string()), Some("n".to_string())],
    };
    let mut input: &[u8] = b"id,n\n3,30\n";
    assert!(locked.import_csv(&import, &mut input).await.is_err());
}

fn request(database: &str) -> PageRequest {
    PageRequest {
        database: database.to_string(),
        table: TABLE.to_string(),
        filter: String::new(),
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

/// Ex: ["1 10", "2 20"]
async fn rows_of(driver: &dyn Driver, database: &str) -> Vec<String> {
    let run = driver.run_query(database, ROWS_SQL, false).await.unwrap();
    assert_eq!(run.error, None);
    let text = |cell: &CellValue| match cell {
        CellValue::Text(text) => text.clone(),
        other => panic!("not a text: {other:?}"),
    };
    run.results[0]
        .rows
        .iter()
        .map(|row| row.iter().map(text).collect::<Vec<_>>().join(" "))
        .collect()
}
