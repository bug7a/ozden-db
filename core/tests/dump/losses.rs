// Bismillah
//
// dump/losses.rs - Ozden DB v0.4
// WHAT A FILE OF A WHOLE DATABASE MUST NOT DO, on the three kinds: take a row of a table that is there away, change a value
// or a rule of the copy without a word, or touch a file or a table it is not about. Each test is a way it did one of them.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::cable::{Cable, CutAt};
use crate::common;
use crate::restore::{end_sqlite, import, import_to_file, refusal, rows_of, stop_in_the_middle};
use crate::samples::*;
use ozden_db_core::{
    connect, create_sqlite_file, ConnectionSettings, DatabaseChange, DatabaseExported, Driver,
    DumpContent, Secrets, SshTrust,
};
use std::path::PathBuf;
use std::sync::Arc;

// *** SQLITE

/// A table whose own rule takes a row away for a new one (ON CONFLICT REPLACE): the import stops, as a Save does
#[tokio::test]
async fn the_rows_of_sqlite_replace_no_row_that_is_there() {
    let structure = "CREATE TABLE people (id INTEGER PRIMARY KEY, name TEXT UNIQUE ON CONFLICT REPLACE);
        CREATE TABLE orders (id INTEGER PRIMARY KEY, person INTEGER REFERENCES people (id) ON DELETE CASCADE);";
    let (source, from) = make_sqlite(&format!(
        "{structure} INSERT INTO people VALUES (7, 'Bob'), (8, 'Ada')"
    ))
    .await;
    let (into, to) = make_sqlite(&format!(
        "{structure} INSERT INTO people VALUES (2, 'Ada'); INSERT INTO orders VALUES (45, 2)"
    ))
    .await;
    let (file, _) = export(from.as_ref(), "main", DumpContent::Rows).await;
    let error = refusal(to.as_ref(), "main", &file).await;
    assert!(
        error.contains("UNIQUE") && error.contains("Nothing is imported."),
        "{error}"
    );
    assert_eq!(
        rows_of(to.as_ref(), "main", "SELECT * FROM people").await,
        ["2 Ada"]
    );
    assert_eq!(
        rows_of(to.as_ref(), "main", "SELECT * FROM orders").await,
        ["45 2"]
    );
    end_sqlite(from, source).await;
    end_sqlite(to, into).await;
}

fn beside(file: &std::path::Path, ending: &str) -> PathBuf {
    let mut name = file.as_os_str().to_owned();
    name.push(ending);
    PathBuf::from(name)
}

/// The log of a database that is gone (its program ended in the middle of a write) would be read into the new file
#[tokio::test]
async fn a_new_file_of_sqlite_is_not_made_beside_an_old_log() {
    let (source, driver) = make_sqlite("CREATE TABLE t (n INT); INSERT INTO t VALUES (1)").await;
    let (file, _) = export(driver.as_ref(), "main", DumpContent::All).await;
    for ending in ["-wal", "-journal"] {
        let new = new_file();
        let log = beside(&new, ending);
        std::fs::write(&log, "the writes of another database").unwrap();
        for error in [
            import_to_file(&file, &new).unwrap_err(),
            create_sqlite_file(&new.display().to_string()).unwrap_err(),
        ] {
            assert!(
                error.contains(ending) && error.contains("another name"),
                "{error}"
            );
        }
        assert!(!new.exists());
        assert_eq!(
            std::fs::read(&log).unwrap(),
            b"the writes of another database"
        );
        std::fs::remove_file(log).unwrap();
    }
    end_sqlite(driver, source).await;
}

#[tokio::test]
async fn an_import_into_a_new_file_leaves_the_files_beside_it() {
    let (source, driver) = make_sqlite("CREATE TABLE t (n INT); INSERT INTO t VALUES (1)").await;
    let (file, _) = export(driver.as_ref(), "main", DumpContent::All).await;
    let new = new_file();
    let download = beside(&new, ".part");
    std::fs::write(&download, "a download of the browser").unwrap();
    import_to_file(&file, &new).unwrap();
    assert_eq!(
        std::fs::read(&download).unwrap(),
        b"a download of the browser"
    );
    std::fs::remove_file(new).unwrap();
    std::fs::remove_file(download).unwrap();
    end_sqlite(driver, source).await;
}

/// ANY keeps a text as it is only in a STRICT table: in another one '00123' becomes 123
#[tokio::test]
async fn the_rows_of_a_strict_table_go_only_into_a_strict_one() {
    let rows = "INSERT INTO codes VALUES (1, '00123'), (2, '12345678901234567890'), (3, 7)";
    let (source, from) = make_sqlite(&format!(
        "CREATE TABLE codes (id INTEGER PRIMARY KEY, code ANY) STRICT; {rows}"
    ))
    .await;
    let (file, _) = export(from.as_ref(), "main", DumpContent::Rows).await;
    let (into, loose) = make_sqlite("CREATE TABLE codes (id INTEGER PRIMARY KEY, code ANY)").await;
    let error = refusal(loose.as_ref(), "main", &file).await;
    assert!(
        error.contains("code of codes") && error.contains("STRICT"),
        "{error}"
    );
    assert!(rows_of(loose.as_ref(), "main", "SELECT * FROM codes")
        .await
        .is_empty());
    let (same, strict) =
        make_sqlite("CREATE TABLE codes (id INTEGER PRIMARY KEY, code ANY) STRICT").await;
    import(strict.as_ref(), "main", &file).await.unwrap();
    let kept = rows_of(
        strict.as_ref(),
        "main",
        "SELECT id, typeof(code), code FROM codes",
    )
    .await;
    assert_eq!(
        kept,
        ["1 text 00123", "2 text 12345678901234567890", "3 integer 7"]
    );
    end_sqlite(from, source).await;
    end_sqlite(loose, into).await;
    end_sqlite(strict, same).await;
}

// *** MYSQL

async fn drop_mysql(driver: &dyn Driver, names: &[&str]) {
    for name in names {
        run(driver, "", &format!("DROP DATABASE IF EXISTS `{name}`")).await;
    }
}

fn notes_about<'a>(exported: &'a DatabaseExported, text: &str) -> Vec<&'a String> {
    let notes = exported.notes.iter();
    notes.filter(|note| note.contains(text)).collect()
}

fn rows_in(exported: &DatabaseExported, table: &str) -> u64 {
    let mut tables = exported.tables.iter();
    tables.find(|found| found.name == table).unwrap().rows
}

/// A stored column computed from a TIMESTAMP has the day of the zone its row was written in; the copy computes it in UTC
#[tokio::test]
async fn a_file_of_mysql_says_which_stored_values_will_be_others() {
    const NAME: &str = "ozden_safety_loss_days";
    let driver = common::open().await;
    let driver = driver.as_ref();
    new_mysql(driver, NAME).await;
    let columns = "id INT PRIMARY KEY, placed TIMESTAMP NOT NULL DEFAULT '2026-01-01 12:00:00', \
                   kind VARCHAR(20) GENERATED ALWAYS AS (CONCAT('it''s \\\\ ', id)) STORED, \
                   day DATE GENERATED ALWAYS AS (CAST(placed AS DATE)) STORED";
    run(
        driver,
        NAME,
        &format!(
            "SET time_zone = '+03:00'; CREATE TABLE late ({columns}); CREATE TABLE noon ({columns}); \
             INSERT INTO late (id, placed) VALUES (1, '2026-12-12 00:15:00'), (2, '2026-12-12 12:00:00'); \
             INSERT INTO noon (id, placed) VALUES (1, '2026-12-12 12:00:00')"
        ),
    )
    .await;
    for content in [DumpContent::All, DumpContent::Rows] {
        let (_, exported) = export(driver, NAME, content).await;
        let notes = notes_about(&exported, "time zone");
        assert_eq!(notes.len(), 1, "{:?}", exported.notes);
        assert!(
            notes[0].contains("day of late") && notes[0].contains("1 row"),
            "{}",
            notes[0]
        );
    }
    let (_, exported) = export(driver, NAME, DumpContent::Structure).await;
    assert!(notes_about(&exported, "time zone").is_empty());
    drop_mysql(driver, &[NAME]).await;
    driver.close().await;
}

/// The text of a JSON has no exact decimal and no date: read again they are a DOUBLE and a text. (MariaDB keeps the text)
#[tokio::test]
async fn a_file_of_mysql_says_which_documents_lose_a_type() {
    const NAME: &str = "ozden_safety_loss_json";
    let driver = common::open().await;
    let driver = driver.as_ref();
    let version = rows_of(driver, "", "SELECT VERSION()").await;
    if version[0].to_lowercase().contains("mariadb") {
        driver.close().await;
        return;
    }
    new_mysql(driver, NAME).await;
    run(
        driver,
        NAME,
        "CREATE TABLE bills (id INT PRIMARY KEY, doc JSON, plain JSON); \
         INSERT INTO bills VALUES \
             (1, JSON_OBJECT('total', CAST('123.456789012345678' AS DECIMAL(30,15))), '{\"a\": 0.1}'), \
             (2, JSON_OBJECT('day', CAST('2026-12-12' AS DATE)), '{\"a\": 18446744073709551615}'), \
             (3, JSON_OBJECT('total', 5), '[1e300, \"2026-12-12\"]'), (4, NULL, NULL)",
    )
    .await;
    let (_, exported) = export(driver, NAME, DumpContent::All).await;
    let notes = notes_about(&exported, "JSON");
    assert_eq!(notes.len(), 1, "{:?}", exported.notes);
    assert!(
        notes[0].contains("doc of bills") && notes[0].contains("2 rows"),
        "{}",
        notes[0]
    );
    drop_mysql(driver, &[NAME]).await;
    driver.close().await;
}

/// The server shows the default of a FLOAT with 6 digits: the copy would give a new row another number
#[tokio::test]
async fn a_default_of_mysql_is_the_same_in_the_copy() {
    const NAME: &str = "ozden_safety_loss_rate";
    const COPY: &str = "ozden_safety_loss_rate_copy";
    let driver = common::open().await;
    let driver = driver.as_ref();
    drop_mysql(driver, &[COPY]).await;
    new_mysql(driver, NAME).await;
    run(
        driver,
        NAME,
        "CREATE TABLE rates (id INT PRIMARY KEY, rate FLOAT DEFAULT 1.23456789, big FLOAT NOT NULL DEFAULT 16777217, \
                             short FLOAT DEFAULT 0.1, exact DOUBLE DEFAULT 1.23456789012345); \
         CREATE TABLE empty_one (id INT PRIMARY KEY, big FLOAT NOT NULL DEFAULT 16777217); \
         INSERT INTO rates (id) VALUES (1)",
    )
    .await;
    let (file, exported) = export(driver, NAME, DumpContent::All).await;
    import(driver, COPY, &file).await.unwrap();
    let sql = "SELECT rate + 0e0, big + 0e0, short + 0e0, exact FROM rates WHERE id = 2";
    for name in [NAME, COPY] {
        run(driver, name, "INSERT INTO rates (id) VALUES (2)").await;
    }
    assert_eq!(
        rows_of(driver, COPY, sql).await,
        rows_of(driver, NAME, sql).await
    );
    // (no row and no NULL: the server tells the number to nobody)
    let notes = notes_about(&exported, "6 digits");
    assert_eq!(notes.len(), 1, "{:?}", exported.notes);
    assert!(notes[0].contains("big of empty_one"), "{}", notes[0]);
    drop_mysql(driver, &[NAME, COPY]).await;
    driver.close().await;
}

/// MariaDB writes a default of bytes into its CREATE TABLE as the bytes themselves, and they are no text
#[tokio::test]
async fn a_default_of_bytes_of_mysql_is_the_same_in_the_copy() {
    const NAME: &str = "ozden_safety_loss_bytes";
    const COPY: &str = "ozden_safety_loss_bytes_copy";
    let driver = common::open().await;
    let driver = driver.as_ref();
    drop_mysql(driver, &[COPY]).await;
    new_mysql(driver, NAME).await;
    run(
        driver,
        NAME,
        "CREATE TABLE marks (id INT PRIMARY KEY, mark BINARY(6) DEFAULT X'00FF275C0A41', word VARCHAR(20) DEFAULT 'it''s Zoë \\\\'); \
         INSERT INTO marks (id) VALUES (1)",
    )
    .await;
    let structure = driver.table_structure(NAME, "marks").await.unwrap();
    assert!(structure.create_sql.contains("Zoë"), "{structure:?}");
    let (file, _) = export(driver, NAME, DumpContent::All).await;
    import(driver, COPY, &file).await.unwrap();
    run(driver, COPY, "INSERT INTO marks (id) VALUES (2)").await;
    assert_eq!(
        rows_of(driver, COPY, "SELECT HEX(mark), word FROM marks").await,
        ["00FF275C0A41 it's Zoë \\"; 2]
    );
    drop_mysql(driver, &[NAME, COPY]).await;
    driver.close().await;
}

/// A name of an ENUM is found without its case, and the one of the table is written
#[tokio::test]
async fn the_rows_of_mysql_keep_the_case_of_a_choice() {
    const NAME: &str = "ozden_safety_loss_case";
    const OTHER: &str = "ozden_safety_loss_case_into";
    let driver = common::open().await;
    let driver = driver.as_ref();
    let names = [
        (NAME, "'ok', 'a''b(c)'", "'x', 'y'"),
        (OTHER, "'OK', 'a''b(c)'", "'x', 'y'"),
    ];
    for (name, states, marks) in names {
        new_mysql(driver, name).await;
        run(
            driver,
            name,
            &format!(
                "CREATE TABLE t (id INT PRIMARY KEY, state ENUM({states}), marks SET({marks}))"
            ),
        )
        .await;
    }
    run(driver, NAME, "INSERT INTO t VALUES (1, 'ok', 'x,y')").await;
    let (file, _) = export(driver, NAME, DumpContent::Rows).await;
    let error = refusal(driver, OTHER, &file).await;
    assert!(error.contains("state of t"), "{error}");
    assert!(rows_of(driver, OTHER, "SELECT * FROM t").await.is_empty());
    for change in [
        "ALTER TABLE t MODIFY state ENUM('ok', 'a''b(c)')",
        "ALTER TABLE t MODIFY marks SET('X', 'Y')",
    ] {
        run(driver, OTHER, change).await;
    }
    let error = refusal(driver, OTHER, &file).await;
    assert!(error.contains("marks of t"), "{error}");
    run(driver, OTHER, "ALTER TABLE t MODIFY marks SET('x', 'y')").await;
    import(driver, OTHER, &file).await.unwrap();
    assert_eq!(
        rows_of(driver, OTHER, "SELECT * FROM t").await,
        ["1 ok x,y"]
    );
    drop_mysql(driver, &[NAME, OTHER]).await;
    driver.close().await;
}

/// The keys of a table that points at itself are checked after its rows; a trigger would write into another table
/// meanwhile, and nothing would check that one
#[tokio::test]
async fn a_trigger_of_mysql_writes_no_row_without_its_parent() {
    const NAME: &str = "ozden_safety_loss_trigger";
    const OTHER: &str = "ozden_safety_loss_trigger_into";
    let staff = "CREATE TABLE staff (id INT PRIMARY KEY, boss INT, FOREIGN KEY (boss) REFERENCES staff (id))";
    let driver = common::open().await;
    let driver = driver.as_ref();
    for name in [NAME, OTHER] {
        new_mysql(driver, name).await;
        run(driver, name, staff).await;
    }
    run(
        driver,
        OTHER,
        "CREATE TABLE clients (id INT PRIMARY KEY); \
         CREATE TABLE log_lines (client INT, FOREIGN KEY (client) REFERENCES clients (id)); \
         CREATE TRIGGER logs AFTER INSERT ON staff FOR EACH ROW INSERT INTO log_lines VALUES (NEW.id); \
         INSERT INTO clients VALUES (1)",
    )
    .await;
    run(driver, NAME, "INSERT INTO staff VALUES (1, NULL), (2, 1)").await;
    let (file, _) = export(driver, NAME, DumpContent::Rows).await;
    let error = refusal(driver, OTHER, &file).await;
    assert!(
        error.contains("foreign key") && error.contains("Nothing is imported."),
        "{error}"
    );
    let counts = "SELECT (SELECT count(*) FROM staff), (SELECT count(*) FROM log_lines)";
    assert_eq!(rows_of(driver, OTHER, counts).await, ["0 0"]);
    run(driver, OTHER, "INSERT INTO clients VALUES (2)").await;
    import(driver, OTHER, &file).await.unwrap();
    assert_eq!(rows_of(driver, OTHER, counts).await, ["2 2"]);

    // A row that points at one after it: refused, and the reason is said
    run(
        driver,
        NAME,
        "UPDATE staff SET boss = NULL; UPDATE staff SET boss = 2 WHERE id = 1",
    )
    .await;
    run(
        driver,
        OTHER,
        "DELETE FROM log_lines; UPDATE staff SET boss = NULL; DELETE FROM staff",
    )
    .await;
    let (file, _) = export(driver, NAME, DumpContent::Rows).await;
    let error = refusal(driver, OTHER, &file).await;
    assert!(error.contains("comes after it in the file"), "{error}");
    assert_eq!(rows_of(driver, OTHER, counts).await, ["0 0"]);
    drop_mysql(driver, &[NAME, OTHER]).await;
    driver.close().await;
}

/// A table without transactions keeps what a trigger wrote into it, also after a Stop
#[tokio::test(flavor = "multi_thread")]
async fn a_stopped_import_of_mysql_says_what_stays() {
    const NAME: &str = "ozden_safety_loss_stop";
    const OTHER: &str = "ozden_safety_loss_stop_into";
    let driver: Arc<dyn Driver> = common::open().await.into();
    for name in [NAME, OTHER] {
        new_mysql(driver.as_ref(), name).await;
    }
    let rows: Vec<String> = (1..=30_000).map(|n| format!("({n}, 'row {n}')")).collect();
    let table = "CREATE TABLE many (id INT PRIMARY KEY, t VARCHAR(40))";
    run(
        driver.as_ref(),
        NAME,
        &format!("{table}; INSERT INTO many VALUES {}", rows.join(", ")),
    )
    .await;
    run(
        driver.as_ref(),
        OTHER,
        &format!(
            "{table}; CREATE TABLE seen (n INT) ENGINE = MyISAM; \
             CREATE TRIGGER sees AFTER INSERT ON many FOR EACH ROW INSERT INTO seen VALUES (NEW.id)"
        ),
    )
    .await;
    let (file, _) = export(driver.as_ref(), NAME, DumpContent::Rows).await;
    let error = stop_in_the_middle(driver.clone(), OTHER, &file).await;
    assert!(
        error.starts_with("It was stopped.") && error.contains("seen (MyISAM)"),
        "{error}"
    );
    let counts = rows_of(
        driver.as_ref(),
        OTHER,
        "SELECT (SELECT count(*) FROM many), (SELECT count(*) > 0 FROM seen)",
    )
    .await;
    assert_eq!(counts, ["0 1"]);
    drop_mysql(driver.as_ref(), &[NAME, OTHER]).await;
}

// *** POSTGRESQL

async fn drop_postgres(driver: &dyn Driver, schemas: &[&str]) {
    for schema in schemas {
        run(
            driver,
            "public",
            &format!("DROP SCHEMA IF EXISTS {schema} CASCADE"),
        )
        .await;
    }
}

/// The rows of a partition are rows of its table, wherever that one is: its schema is not empty, and it does not go
#[tokio::test]
async fn a_schema_with_partitions_of_another_one_is_not_dropped() {
    const NAME: &str = "ozden_loss_parts";
    const ARCHIVE: &str = "ozden_loss_parts_old";
    let driver = open_postgres().await;
    let driver = driver.as_ref();
    new_postgres(driver, NAME, &[ARCHIVE]).await;
    new_postgres(driver, ARCHIVE, &[]).await;
    run(
        driver,
        NAME,
        &format!(
            "CREATE TABLE log (id int, day date, PRIMARY KEY (id, day)) PARTITION BY RANGE (day); \
             CREATE TABLE {ARCHIVE}.log_2025 PARTITION OF log FOR VALUES FROM ('2025-01-01') TO ('2026-01-01'); \
             INSERT INTO log VALUES (1, '2025-05-01'), (2, '2025-06-01')"
        ),
    )
    .await;
    let content = driver.database_content(ARCHIVE).await.unwrap();
    assert_eq!((content.tables, content.rows), (1, 2));
    assert!(
        content.locked_reason.contains("log_2025"),
        "{}",
        content.locked_reason
    );
    let shown = driver.children(&[ARCHIVE.to_string()]).await.unwrap();
    assert_eq!(shown.len(), 1, "the tree shows it");
    let error = driver
        .change_database(ARCHIVE, DatabaseChange::Drop)
        .await
        .unwrap_err();
    assert!(
        error.contains("log_2025") && error.contains("Nothing is dropped"),
        "{error}"
    );
    assert_eq!(
        rows_of(driver, NAME, "SELECT count(*) FROM log").await,
        ["2"]
    );
    // Its own partitions go with their table
    let content = driver.database_content(NAME).await.unwrap();
    assert_eq!((content.tables, content.rows), (1, 2));
    run(
        driver,
        NAME,
        &format!("ALTER TABLE log DETACH PARTITION {ARCHIVE}.log_2025"),
    )
    .await;
    driver
        .change_database(ARCHIVE, DatabaseChange::Drop)
        .await
        .unwrap();
    drop_postgres(driver, &[NAME]).await;
    driver.close().await;
}

/// A partition in another schema comes with its table: its rows are read with it
#[tokio::test]
async fn the_partitions_of_other_schemas_are_in_the_file_of_their_table() {
    const NAME: &str = "ozden_loss_home";
    const ARCHIVE: &str = "ozden_loss_home_old";
    const COPY: &str = "ozden_loss_home_copy";
    let driver = open_postgres().await;
    let driver = driver.as_ref();
    new_postgres(driver, NAME, &[COPY]).await;
    new_postgres(driver, ARCHIVE, &[]).await;
    run(
        driver,
        NAME,
        &format!(
            "CREATE TABLE log (id int, day date, t text) PARTITION BY RANGE (day); \
             CREATE TABLE log_2026 PARTITION OF log FOR VALUES FROM ('2026-01-01') TO ('2027-01-01'); \
             CREATE TABLE {ARCHIVE}.log_2025 PARTITION OF log FOR VALUES FROM ('2025-01-01') TO ('2026-01-01'); \
             CREATE INDEX own_index ON {ARCHIVE}.log_2025 (t); \
             ALTER TABLE {ARCHIVE}.log_2025 ADD CONSTRAINT own_check CHECK (id > 0); \
             CREATE STATISTICS {ARCHIVE}.own_statistics ON id, t FROM {ARCHIVE}.log_2025; \
             CREATE FUNCTION keep() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RETURN NEW; END $$; \
             CREATE TRIGGER own_trigger BEFORE INSERT ON {ARCHIVE}.log_2025 FOR EACH ROW EXECUTE FUNCTION keep(); \
             CREATE RULE own_rule AS ON DELETE TO {ARCHIVE}.log_2025 DO INSTEAD NOTHING; \
             INSERT INTO log VALUES (1, '2025-05-01', 'old'), (2, '2026-05-01', 'new')"
        ),
    )
    .await;
    let (file, exported) = export(driver, NAME, DumpContent::All).await;
    assert!(has_note(&exported, "log_2025"), "{:?}", exported.notes);
    import(driver, COPY, &file).await.unwrap();
    assert_eq!(
        rows_of(
            driver,
            COPY,
            "SELECT tableoid::regclass::text, id, t FROM log ORDER BY id"
        )
        .await,
        ["log_2025 1 old", "log_2026 2 new"]
    );
    let own = "SELECT (SELECT count(*) FROM pg_indexes WHERE schemaname = current_schema() AND indexname = 'own_index'), \
                      (SELECT count(*) FROM pg_constraint WHERE conname = 'own_check' \
                              AND connamespace = current_schema()::regnamespace), \
                      (SELECT count(*) FROM pg_statistic_ext WHERE stxrelid = 'log_2025'::regclass), \
                      (SELECT count(*) FROM pg_trigger WHERE tgrelid = 'log_2025'::regclass AND tgname = 'own_trigger'), \
                      (SELECT count(*) FROM pg_rewrite WHERE ev_class = 'log_2025'::regclass)";
    assert_eq!(rows_of(driver, COPY, own).await, ["1 1 1 1 1"]);
    for schema in [NAME, COPY] {
        let (file, _) = export(driver, schema, DumpContent::All).await;
        assert!(!file.contains(&format!("{ARCHIVE}.")), "{file}");
    }

    // The name is taken in the schema: the partition and its rows are left out, and it is said
    run(driver, NAME, "CREATE TABLE log_2025 (n int)").await;
    drop_postgres(driver, &[COPY]).await;
    let (file, exported) = export(driver, NAME, DumpContent::All).await;
    let notes = notes_about(&exported, "log_2025");
    assert!(
        notes.len() == 1 && notes[0].starts_with("Not in the file") && notes[0].contains("rows"),
        "{notes:?}"
    );
    import(driver, COPY, &file).await.unwrap();
    assert_eq!(rows_of(driver, COPY, "SELECT id FROM log").await, ["2"]);
    drop_postgres(driver, &[COPY, NAME, ARCHIVE]).await;
    driver.close().await;
}

/// A partition may work a column out in another way than its table, and have a default and a NOT NULL of its own
#[tokio::test]
async fn a_partition_keeps_the_rules_of_its_own_columns() {
    const NAME: &str = "ozden_loss_rules";
    const COPY: &str = "ozden_loss_rules_copy";
    let driver = open_postgres().await;
    let driver = driver.as_ref();
    new_postgres(driver, NAME, &[COPY]).await;
    run(
        driver,
        NAME,
        "CREATE TABLE bills (id int NOT NULL, year int NOT NULL, charge numeric(12,2) CHECK (charge >= 0), code text, \
                             total numeric(12,2) GENERATED ALWAYS AS (charge * 1.20) STORED, PRIMARY KEY (id, year)) \
             PARTITION BY LIST (year); \
         CREATE TABLE bills_2025 (total numeric(12,2) GENERATED ALWAYS AS (charge * 1.10) STORED, id int NOT NULL, \
                             year int NOT NULL, charge numeric(12,2) CHECK (charge >= 0), code text NOT NULL DEFAULT 'old'); \
         ALTER TABLE bills_2025 RENAME CONSTRAINT bills_2025_charge_check TO bills_charge_check; \
         CREATE TABLE bills_2026 PARTITION OF bills FOR VALUES IN (2026)",
    )
    .await;
    let attach = "ALTER TABLE bills ATTACH PARTITION bills_2025 FOR VALUES IN (2025)";
    let made = driver.run_query(NAME, attach, true).await.unwrap();
    let keeps_total = made.error.is_none();
    if !keeps_total {
        // (a server that takes no other expression in a partition)
        run(
            driver,
            NAME,
            &format!(
                "ALTER TABLE bills_2025 DROP COLUMN total; \
                 ALTER TABLE bills_2025 ADD total numeric(12,2) GENERATED ALWAYS AS (charge * 1.20) STORED; {attach}"
            ),
        )
        .await;
    }
    run(
        driver,
        NAME,
        "INSERT INTO bills (id, year, charge, code) VALUES (1, 2025, 100, 'a'), (2, 2026, 100, NULL)",
    )
    .await;
    let totals = "SELECT id, total, code FROM bills ORDER BY id";
    let before = rows_of(driver, NAME, totals).await;
    if keeps_total {
        assert_eq!(before, ["1 110.00 a", "2 120.00 NULL"]);
    }
    let (file, _) = export(driver, NAME, DumpContent::All).await;
    import(driver, COPY, &file).await.unwrap();
    assert_eq!(rows_of(driver, COPY, totals).await, before);
    for schema in [NAME, COPY] {
        let refused = "INSERT INTO bills (id, year, charge, code) VALUES (3, 2025, 1, NULL)";
        let run_there = driver.run_query(schema, refused, true).await.unwrap();
        assert!(run_there.error.is_some(), "{schema}");
        let new = "INSERT INTO bills_2025 (id, year, charge) VALUES (4, 2025, 10) RETURNING code";
        assert_eq!(rows_of(driver, schema, new).await, ["old"], "{schema}");
    }
    run(driver, NAME, "DELETE FROM bills WHERE id = 4").await;
    run(driver, COPY, "DELETE FROM bills WHERE id = 4").await;
    let (again, _) = export(driver, COPY, DumpContent::All).await;
    assert_same_files(&file, &again.replace(COPY, NAME));
    drop_postgres(driver, &[COPY, NAME]).await;
    driver.close().await;
}

/// The rows of a table that inherits from another schema's are its own, not the ones of both
#[tokio::test]
async fn a_row_of_an_inheriting_table_is_written_once() {
    const NAME: &str = "ozden_loss_pay";
    const ARCHIVE: &str = "ozden_loss_pay_old";
    let driver = open_postgres().await;
    let driver = driver.as_ref();
    new_postgres(driver, NAME, &[]).await;
    new_postgres(driver, ARCHIVE, &[]).await;
    run(
        driver,
        NAME,
        &format!(
            "CREATE TABLE pay (id int, day date); \
             CREATE TABLE {ARCHIVE}.pay_2025 (note text) INHERITS (pay); \
             INSERT INTO pay VALUES (2, '2026-01-01'); INSERT INTO {ARCHIVE}.pay_2025 VALUES (1, '2025-01-01', 'old')"
        ),
    )
    .await;
    for content in [DumpContent::All, DumpContent::Rows] {
        let (file, exported) = export(driver, NAME, content).await;
        assert_eq!(rows_in(&exported, "pay"), 1, "{file}");
        assert!(has_note(&exported, "pay_2025"), "{:?}", exported.notes);
    }
    let (_, exported) = export(driver, ARCHIVE, DumpContent::All).await;
    assert_eq!(rows_in(&exported, "pay_2025"), 1);
    assert!(
        has_note(&exported, "a table of its own"),
        "{:?}",
        exported.notes
    );
    drop_postgres(driver, &[ARCHIVE, NAME]).await;
    driver.close().await;
}

/// A rule that sends the new rows to another place: as it was (switched off), and never for the rows of a file
#[tokio::test]
async fn a_rule_of_postgresql_takes_no_row_of_a_file() {
    const NAME: &str = "ozden_loss_rule";
    const COPY: &str = "ozden_loss_rule_copy";
    let driver = open_postgres().await;
    let driver = driver.as_ref();
    new_postgres(driver, NAME, &[COPY]).await;
    run(
        driver,
        NAME,
        "CREATE TABLE orders (id int PRIMARY KEY, total numeric(12,2)); CREATE TABLE seen (id int); \
         CREATE RULE away AS ON INSERT TO orders DO INSTEAD INSERT INTO seen VALUES (NEW.id); \
         ALTER TABLE orders DISABLE RULE away; INSERT INTO orders VALUES (1, 123.45)",
    )
    .await;
    let (structure, _) = export(driver, NAME, DumpContent::Structure).await;
    let (rows, _) = export(driver, NAME, DumpContent::Rows).await;
    import(driver, COPY, &structure).await.unwrap();
    let state = "SELECT ev_enabled FROM pg_rewrite WHERE rulename = 'away' AND ev_class = 'orders'::regclass";
    assert_eq!(rows_of(driver, COPY, state).await, ["D"]);
    import(driver, COPY, &rows).await.unwrap();
    let held = "SELECT (SELECT string_agg(id || ' ' || total, ',') FROM orders), (SELECT count(*) FROM seen)";
    assert_eq!(rows_of(driver, COPY, held).await, ["1 123.45 0"]);

    run(
        driver,
        COPY,
        "TRUNCATE orders; ALTER TABLE orders ENABLE RULE away",
    )
    .await;
    let error = refusal(driver, COPY, &rows).await;
    assert!(
        error.contains("the rule away") && error.contains("Nothing is imported."),
        "{error}"
    );
    assert_eq!(rows_of(driver, COPY, held).await, ["NULL 0"]);
    drop_postgres(driver, &[COPY, NAME]).await;
    driver.close().await;
}

/// A sequence does not go back with the transaction: it is moved when nothing can fail any more
#[tokio::test]
async fn a_failed_import_moves_no_number() {
    const NAME: &str = "ozden_loss_number";
    const OTHER: &str = "ozden_loss_number_into";
    let driver = open_postgres().await;
    let driver = driver.as_ref();
    let structure = "CREATE TABLE people (id int PRIMARY KEY); \
                     CREATE TABLE bills (id serial PRIMARY KEY, person int REFERENCES people DEFERRABLE INITIALLY DEFERRED)";
    for name in [NAME, OTHER] {
        new_postgres(driver, name, &[]).await;
        run(driver, name, structure).await;
    }
    run(
        driver,
        NAME,
        "INSERT INTO people VALUES (1); INSERT INTO bills VALUES (900, 1)",
    )
    .await;
    let (file, _) = try_export(driver, NAME, DumpContent::Rows, Some(&["bills"]))
        .await
        .unwrap();
    let error = refusal(driver, OTHER, &file).await;
    assert!(error.contains("foreign key"), "{error}");
    let next = "SELECT last_value, is_called FROM bills_id_seq";
    assert_eq!(rows_of(driver, OTHER, next).await, ["1 f"]);
    run(driver, OTHER, "INSERT INTO people VALUES (1)").await;
    import(driver, OTHER, &file).await.unwrap();
    assert_eq!(rows_of(driver, OTHER, next).await, ["900 t"]);
    drop_postgres(driver, &[OTHER, NAME]).await;
    driver.close().await;
}

/// A default may take its numbers from a sequence that belongs to no column
#[tokio::test]
async fn the_sequence_of_a_default_comes_after_the_new_rows() {
    const NAME: &str = "ozden_loss_next";
    const COPY: &str = "ozden_loss_next_copy";
    let driver = open_postgres().await;
    let driver = driver.as_ref();
    new_postgres(driver, NAME, &[COPY]).await;
    run(
        driver,
        NAME,
        "CREATE SEQUENCE order_no START 100; CREATE SEQUENCE far START 5000; CREATE SEQUENCE marks; \
         CREATE TABLE orders (id bigint PRIMARY KEY DEFAULT nextval('order_no'), n int DEFAULT nextval('far'), \
                              mark text DEFAULT 'M' || nextval('marks')); \
         INSERT INTO orders (n) VALUES (1), (2)",
    )
    .await;
    let (structure, _) = export(driver, NAME, DumpContent::Structure).await;
    let (rows, _) = export(driver, NAME, DumpContent::Rows).await;
    import(driver, COPY, &structure).await.unwrap();
    let imported = import(driver, COPY, &rows).await.unwrap();
    assert!(
        imported.notes.iter().any(|note| note.contains("marks")),
        "{:?}",
        imported.notes
    );
    let new = "INSERT INTO orders (mark) VALUES ('x') RETURNING id, n";
    assert_eq!(rows_of(driver, COPY, new).await, ["102 5000"]);
    drop_postgres(driver, &[COPY, NAME]).await;
    driver.close().await;
}

/// The rows of a materialized view are worked out again, and its tables may have changed since
#[tokio::test]
async fn a_file_of_postgresql_says_a_kept_report_is_made_again() {
    const NAME: &str = "ozden_loss_report";
    let driver = open_postgres().await;
    let driver = driver.as_ref();
    new_postgres(driver, NAME, &[]).await;
    run(
        driver,
        NAME,
        "CREATE TABLE sales (n int); INSERT INTO sales VALUES (55); \
         CREATE MATERIALIZED VIEW report AS SELECT sum(n) AS total FROM sales; DELETE FROM sales",
    )
    .await;
    let (_, exported) = export(driver, NAME, DumpContent::All).await;
    let notes = notes_about(&exported, "report");
    assert!(
        notes.len() == 1 && notes[0].contains("REFRESH"),
        "{:?}",
        exported.notes
    );
    drop_postgres(driver, &[NAME]).await;
    driver.close().await;
}

/// A type of the schema has the same name here and there, and another content
#[tokio::test]
async fn the_rows_of_postgresql_go_only_into_the_same_types() {
    const NAME: &str = "ozden_loss_types";
    const OTHER: &str = "ozden_loss_types_into";
    let driver = open_postgres().await;
    let driver = driver.as_ref();
    let structure = |size: &str, part: &str| {
        format!(
            "CREATE DOMAIN amount AS numeric({size}); CREATE TYPE pair AS (a numeric({part}), b text); \
             CREATE TABLE bills (id int PRIMARY KEY, total amount, totals amount[], p pair)"
        )
    };
    new_postgres(driver, NAME, &[]).await;
    run(driver, NAME, &structure("12,4", "12,4")).await;
    run(
        driver,
        NAME,
        "INSERT INTO bills VALUES (1, 12.3456, '{1.2345}', ROW(7.1234, 'x'))",
    )
    .await;
    let (file, _) = export(driver, NAME, DumpContent::Rows).await;
    for (size, part, column) in [
        ("12,2", "12,4", "total of bills"),
        ("12,4", "12,2", "p of bills"),
    ] {
        new_postgres(driver, OTHER, &[]).await;
        run(driver, OTHER, &structure(size, part)).await;
        let error = refusal(driver, OTHER, &file).await;
        assert!(
            error.contains(column) && error.contains("numeric(12,2)"),
            "{error}"
        );
        assert!(rows_of(driver, OTHER, "SELECT id FROM bills")
            .await
            .is_empty());
    }
    new_postgres(driver, OTHER, &[]).await;
    run(driver, OTHER, &structure("12,4", "12,4")).await;
    import(driver, OTHER, &file).await.unwrap();
    let kept = "SELECT total, totals::text, p::text FROM bills";
    assert_eq!(
        rows_of(driver, OTHER, kept).await,
        ["12.3456 {1.2345} (7.1234,x)"]
    );
    drop_postgres(driver, &[OTHER, NAME]).await;
    driver.close().await;
}

// *** A NETWORK THAT IS CUT

const COMMIT_TRIES: usize = 50;
const COMMIT_WAIT: std::time::Duration = std::time::Duration::from_millis(100);

/// An import whose COMMIT has no answer may be written: it is not called a failure that left nothing
async fn check_lost_answer(driver: &dyn Driver, settings: ConnectionSettings, place: &str) {
    run(
        driver,
        place,
        "CREATE TABLE t (n int); INSERT INTO t VALUES (1), (2)",
    )
    .await;
    let (file, _) = export(driver, place, DumpContent::Rows).await;
    for (at, held) in [(CutAt::BeforeCommit, "0"), (CutAt::AfterCommit, "2")] {
        run(driver, place, "DELETE FROM t").await;
        let cable = Cable::to(format!("{}:{}", settings.host, settings.port)).await;
        let by_cable = ConnectionSettings {
            host: "127.0.0.1".to_string(),
            port: cable.port,
            ..settings.clone()
        };
        let far = connect(&by_cable, &Secrets::default(), &SshTrust::default())
            .await
            .unwrap();
        cable.cut_at_commit(at, false);
        let error = refusal(far.as_ref(), place, &file).await;
        assert!(
            error.contains("may be in the table or not") && !error.contains("Nothing is imported"),
            "{error}"
        );
        // WHY not at once: the server may still be writing what the cut network brought it
        let mut found = rows_of(driver, place, "SELECT count(*) FROM t").await;
        for _ in 0..COMMIT_TRIES {
            if found == [held] {
                break;
            }
            tokio::time::sleep(COMMIT_WAIT).await;
            found = rows_of(driver, place, "SELECT count(*) FROM t").await;
        }
        assert_eq!(found, [held]);
        far.close().await;
    }
}

/// The database and the schema of the two tests below
const LOST_ANSWER: &str = "ozden_safety_loss_answer";

#[tokio::test]
async fn an_import_of_mysql_without_an_answer_is_in_doubt() {
    let mysql = common::open().await;
    new_mysql(mysql.as_ref(), LOST_ANSWER).await;
    check_lost_answer(mysql.as_ref(), common::settings(), LOST_ANSWER).await;
    drop_mysql(mysql.as_ref(), &[LOST_ANSWER]).await;
    mysql.close().await;
}

#[tokio::test]
async fn an_import_of_postgresql_without_an_answer_is_in_doubt() {
    let postgres = open_postgres().await;
    new_postgres(postgres.as_ref(), LOST_ANSWER, &[]).await;
    let settings = ConnectionSettings {
        database: "ozden_test".to_string(),
        ..postgres_settings()
    };
    check_lost_answer(postgres.as_ref(), settings, LOST_ANSWER).await;
    drop_postgres(postgres.as_ref(), &[LOST_ANSWER]).await;
    postgres.close().await;
}
