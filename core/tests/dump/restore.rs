// Bismillah
//
// dump/restore.rs - Ozden DB v0.4
// A FILE OF A WHOLE DATABASE READ BACK BY THE APP, on the three kinds: the new database gives the same file again; a
// database that is there is never written over; a file that is cut, changed, of another kind or with a statement an export
// does not write changes nothing; an error or a Stop in the middle leaves nothing; only the rows go into tables that are
// there, all of them or none.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::common;
use crate::samples::*;
use ozden_db_core::{
    import_to_new_sqlite_file, read_dump_file, CellValue, DatabaseImport, DatabaseImported,
    DbResult, Driver, DumpContent, DumpedTable, Progress,
};
use sha2::{Digest, Sha256};
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const STOPPED: &str = "It was stopped.";

/// A file of a test, deleted at its end
struct TextFile(PathBuf);

impl TextFile {
    fn new(text: &str) -> Self {
        let file = new_file();
        std::fs::write(&file, text).unwrap();
        Self(file)
    }
}

impl Drop for TextFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

pub async fn import(driver: &dyn Driver, database: &str, text: &str) -> DbResult<DatabaseImported> {
    let file = TextFile::new(text);
    let request = DatabaseImport {
        database: database.to_string(),
        cancel_key: String::new(),
    };
    let progress = Progress::default();
    let imported = driver.import_database(&request, &file.0, &progress).await?;
    let rows: u64 = imported.tables.iter().map(|table| table.rows).sum();
    let of_file = read_dump_file(&file.0).unwrap();
    assert_eq!(
        (imported.tables.len() as u64, rows),
        (of_file.tables, of_file.rows)
    );
    Ok(imported)
}

fn by_name(tables: &[DumpedTable]) -> Vec<(&str, u64)> {
    let mut list: Vec<_> = tables
        .iter()
        .map(|table| (table.name.as_str(), table.rows))
        .collect();
    list.sort();
    list
}

/// The error of an import that changes nothing
pub async fn refusal(driver: &dyn Driver, database: &str, text: &str) -> String {
    import(driver, database, text).await.unwrap_err()
}

/// The file with a part of it changed and its sum made again: as a file an export could have written. Both texts have the
/// same size, because the file counts the bytes of its statements
fn changed(file: &str, old: &str, new: &str) -> String {
    assert_eq!(
        (old.len(), file.matches(old).count()),
        (new.len(), 1),
        "{old}"
    );
    let text = file.replace(old, new);
    let end = text.rfind("-- End of the export: ").unwrap();
    let sum: String = Sha256::digest(&text.as_bytes()[..end])
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let (counts, _) = text[end..].rsplit_once(' ').unwrap();
    format!("{}{counts} {sum}\n", &text[..end])
}

/// The rows of a query as texts. Ex: ["1 10", "2 NULL"]
pub async fn rows_of(driver: &dyn Driver, database: &str, sql: &str) -> Vec<String> {
    let run = driver.run_query(database, sql, false).await.unwrap();
    assert_eq!(run.error, None, "{sql}");
    let text = |cell: &CellValue| match cell {
        CellValue::Text(text) => text.clone(),
        CellValue::Null => "NULL".to_string(),
        other => panic!("not a text: {other:?}"),
    };
    let rows = run.results.last().unwrap().rows.iter();
    rows.map(|row| row.iter().map(text).collect::<Vec<_>>().join(" "))
        .collect()
}

/// The files no import takes: each with what its error says. kind_file: one of another kind
async fn check_refused_files(driver: &dyn Driver, database: &str, file: &str, kind_file: &str) {
    let middle = file.len() / 2;
    let half = (middle..)
        .find(|place| file.is_char_boundary(*place))
        .unwrap();
    let cases = [
        (file.replacen("no_key", "no_kex", 1), "The file was changed"),
        (file[..half].to_string(), "The file is not whole"),
        ("CREATE TABLE t (id INT);".to_string(), "was not written by"),
        (kind_file.to_string(), "The file is of a"),
        (
            changed(file, "[table ", "[user_ "),
            "a statement an export of Ozden DB does not write",
        ),
    ];
    for (text, reason) in cases {
        let error = refusal(driver, database, &text).await;
        assert!(error.contains(reason), "{reason}: {error}");
    }
}

/// Stops an import when its first rows are in
pub async fn stop_in_the_middle(driver: Arc<dyn Driver>, database: &str, text: &str) -> String {
    let file = TextFile::new(text);
    let progress = Arc::new(Progress::default());
    let request = DatabaseImport {
        database: database.to_string(),
        cancel_key: "restore-1".to_string(),
    };
    let work = {
        let (driver, progress, path) = (driver.clone(), progress.clone(), file.0.clone());
        tokio::spawn(async move { driver.import_database(&request, &path, &progress).await })
    };
    while progress.read().rows == 0 && !work.is_finished() {
        tokio::time::sleep(std::time::Duration::from_millis(1)).await;
    }
    progress.stop();
    let _ = driver.cancel_query("restore-1").await;
    work.await.unwrap().unwrap_err()
}

/// A table of many rows, for a Stop
fn many_rows() -> String {
    let rows: Vec<String> = (1..=60_000)
        .map(|n| format!("({n}, 'a text of row {n}')"))
        .collect();
    format!(
        "CREATE TABLE many (id INT PRIMARY KEY, t VARCHAR(40)); INSERT INTO many VALUES {}",
        rows.join(", ")
    )
}

/// What the rows go into: two tables that point at each other and at themselves, one with a trigger, one without a key
/// (numbers: how the kind counts an id)
fn structure(numbers: &str) -> String {
    format!(
        "CREATE TABLE people (id {numbers}, name VARCHAR(40) NOT NULL, boss INT, best INT, \
             CONSTRAINT fk_boss FOREIGN KEY (boss) REFERENCES people (id)); \
         CREATE TABLE a_likes (id INT NOT NULL PRIMARY KEY, person INT NOT NULL, price DECIMAL(12,4), \
             CONSTRAINT fk_person FOREIGN KEY (person) REFERENCES people (id)); \
         CREATE TABLE no_key (n INT, t TEXT)"
    )
}

const ROWS: &str =
    "INSERT INTO people (id, name, boss) VALUES (5, 'one', NULL), (6, 'two', 7), (7, 'three', 5); \
                    INSERT INTO a_likes VALUES (1, 7, 12345678.1234), (2, 5, NULL); \
                    UPDATE people SET best = 2 WHERE id = 7; \
                    INSERT INTO no_key VALUES (1, 'a'), (1, 'a'), (NULL, NULL)";
/// The rows that are there before the others come
const OWN_ROWS: &str =
    "INSERT INTO people (id, name) VALUES (1, 'own'); INSERT INTO a_likes VALUES (9, 1, 1)";
const PEOPLE: &str = "SELECT id, name, boss, best FROM people ORDER BY id";
const ALL_PEOPLE: [&str; 4] = [
    "1 own NULL NULL",
    "5 one NULL NULL",
    "6 two 7 NULL",
    "7 three 5 2",
];
const COUNTS: &str = "SELECT (SELECT count(*) FROM people), (SELECT count(*) FROM a_likes), (SELECT count(*) FROM no_key)";

// *** MYSQL

#[tokio::test]
async fn a_file_of_mysql_is_a_new_database() {
    const NAME: &str = "ozden_safety_restore";
    const COPY: &str = "ozden_safety_restore `copy`";
    let driver = common::open().await;
    let driver = driver.as_ref();
    let drop_copy = format!("DROP DATABASE IF EXISTS `{}`", COPY.replace('`', "``"));
    run(driver, "", &drop_copy).await;
    fill_mysql(driver, NAME).await;
    let (file, exported) = export(driver, NAME, DumpContent::All).await;

    let imported = import(driver, COPY, &file).await.unwrap();
    assert_eq!(by_name(&imported.tables), by_name(&exported.tables));
    assert_eq!(imported.notes.len(), 1, "{:?}", imported.notes);
    assert!(imported.notes[0].contains("nightly"));
    let (again, _) = export(driver, COPY, DumpContent::All).await;
    assert_same_files(&file, &again);
    // (the events are off in the two files, and on only where they were made)
    let events = "SELECT status FROM information_schema.events WHERE event_schema = DATABASE()";
    assert_eq!(rows_of(driver, NAME, events).await, ["ENABLED"]);
    assert_eq!(rows_of(driver, COPY, events).await, ["DISABLED"]);

    let error = refusal(driver, COPY, &file).await;
    assert!(error.contains("already"), "{error}");
    refusal(driver, "mysql", &file).await;
    let (after, _) = export(driver, COPY, DumpContent::All).await;
    assert_same_files(&file, &after);
    run(driver, "", &drop_copy).await;

    let (source, sqlite) = make_sqlite("CREATE TABLE t (id INTEGER PRIMARY KEY)").await;
    let (of_sqlite, _) = export(sqlite.as_ref(), "main", DumpContent::All).await;
    end_sqlite(sqlite, source).await;
    let one_table = {
        let sql = "CREATE TABLE no_key (n INT); INSERT INTO no_key VALUES (1)";
        new_mysql(driver, NAME).await;
        run(driver, NAME, sql).await;
        export(driver, NAME, DumpContent::All).await.0
    };
    check_refused_files(driver, COPY, &one_table, &of_sqlite).await;
    for (old, new) in [
        ("CREATE TABLE `no_key`", "DROP   TABLE `no_key`"),
        ("INSERT INTO `no_key`", "INSERT INTO`a`.`key`"),
        ("(`n`) VALUES\n(1)", "SELECT 1; DO 1  "),
    ] {
        let error = refusal(driver, COPY, &changed(&one_table, old, new)).await;
        assert!(error.contains("does not write"), "{error}");
    }

    // A statement the server refuses after others ran: the database goes again
    let error = refusal(
        driver,
        COPY,
        &changed(&one_table, "VALUES\n(1)", "VALUES\n(a)"),
    )
    .await;
    assert!(
        error.contains("stopped at the rows of no_key") && error.contains("was removed again"),
        "{error}"
    );
    let copies = "SELECT count(*) FROM information_schema.schemata WHERE schema_name LIKE 'ozden_safety_restore `%'";
    assert_eq!(rows_of(driver, "", copies).await, ["0"]);
    run(driver, "", &format!("DROP DATABASE {NAME}")).await;
    driver.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stopped_import_of_mysql_leaves_nothing() {
    const NAME: &str = "ozden_safety_restore_stop";
    const COPY: &str = "ozden_safety_restore_stopped";
    let driver: Arc<dyn Driver> = common::open().await.into();
    new_mysql(driver.as_ref(), NAME).await;
    run(
        driver.as_ref(),
        "",
        &format!("DROP DATABASE IF EXISTS {COPY}"),
    )
    .await;
    run(driver.as_ref(), NAME, &many_rows()).await;
    let (file, _) = export(driver.as_ref(), NAME, DumpContent::All).await;
    assert_eq!(
        stop_in_the_middle(driver.clone(), COPY, &file).await,
        STOPPED
    );
    let databases =
        format!("SELECT count(*) FROM information_schema.schemata WHERE schema_name = '{COPY}'");
    assert_eq!(rows_of(driver.as_ref(), "", &databases).await, ["0"]);

    let (rows, _) = export(driver.as_ref(), NAME, DumpContent::Rows).await;
    run(driver.as_ref(), NAME, "DELETE FROM many").await;
    let error = stop_in_the_middle(driver.clone(), NAME, &rows).await;
    assert_eq!(error, STOPPED);
    assert_eq!(
        rows_of(driver.as_ref(), NAME, "SELECT count(*) FROM many").await,
        ["0"]
    );
    run(driver.as_ref(), "", &format!("DROP DATABASE {NAME}")).await;
}

#[tokio::test]
async fn the_rows_of_mysql_go_into_the_same_tables() {
    const NAME: &str = "ozden_safety_restore_rows";
    const OTHER: &str = "ozden_safety_restore_into";
    let driver = common::open().await;
    let driver = driver.as_ref();
    let best =
        "ALTER TABLE people ADD CONSTRAINT fk_best FOREIGN KEY (best) REFERENCES a_likes (id)";
    let structure = format!(
        "{}; {best}",
        structure("INT NOT NULL AUTO_INCREMENT PRIMARY KEY")
    );
    for name in [NAME, OTHER] {
        new_mysql(driver, name).await;
        run(driver, name, &structure).await;
    }
    run(driver, NAME, &format!("SET foreign_key_checks = 0; {ROWS}")).await;
    run(driver, OTHER, OWN_ROWS).await;
    run(
        driver,
        OTHER,
        "CREATE TABLE seen (n INT); CREATE TRIGGER sees AFTER INSERT ON people FOR EACH ROW INSERT INTO seen VALUES (NEW.id)",
    )
    .await;
    let (file, _) = export(driver, NAME, DumpContent::Rows).await;
    keep("mysql-rows.sql", &file);
    let imported = import(driver, OTHER, &file).await.unwrap();
    assert_eq!(rows_of(driver, OTHER, PEOPLE).await, ALL_PEOPLE);
    assert_eq!(rows_of(driver, OTHER, COUNTS).await, ["4 3 3"]);
    assert_eq!(imported.notes.len(), 1);
    assert!(imported.notes[0].contains("sees"), "{:?}", imported.notes);
    assert_eq!(
        rows_of(driver, OTHER, "SELECT count(*) FROM seen").await,
        ["3"]
    );

    // The same rows again: their keys are taken
    let error = refusal(driver, OTHER, &file).await;
    assert!(
        error.contains("Duplicate") && error.contains("Nothing is imported."),
        "{error}"
    );
    assert_eq!(rows_of(driver, OTHER, COUNTS).await, ["4 3 3"]);

    run(
        driver,
        OTHER,
        "DROP TRIGGER sees; SET foreign_key_checks = 0; DELETE FROM a_likes; DELETE FROM people",
    )
    .await;
    // A row that points at one that is not there, in a key the server checks and in one it does not
    for (old, new) in [("(2, 5, NULL)", "(2, 8, NULL)"), ("'two', 7,", "'two', 8,")] {
        let error = refusal(driver, OTHER, &changed(&file, old, new)).await;
        assert!(error.contains("foreign key"), "{error}");
        assert_eq!(rows_of(driver, OTHER, COUNTS).await, ["0 0 3"]);
    }
    for (change, reason) in [
        ("ALTER TABLE a_likes MODIFY price DECIMAL(8,2)", "decimal(8,2) here and decimal(12,4) in the file"),
        ("ALTER TABLE a_likes MODIFY price DECIMAL(12,4); ALTER TABLE no_key RENAME COLUMN t TO u", "no column t"),
        ("DROP TABLE no_key", "There is no table no_key"),
        ("CREATE TABLE no_key (n INT, t TEXT) ENGINE = MyISAM", "can not take changes back"),
    ] {
        run(driver, OTHER, change).await;
        let error = refusal(driver, OTHER, &file).await;
        assert!(error.contains(reason), "{reason}: {error}");
        assert_eq!(rows_of(driver, OTHER, "SELECT count(*) FROM people").await, ["0"]);
    }
    let none = refusal(driver, "ozden_safety_none", &file).await;
    assert!(none.contains("no table"), "{none}");
    run(
        driver,
        "",
        &format!("DROP DATABASE {NAME}; DROP DATABASE {OTHER}"),
    )
    .await;
    driver.close().await;
}

// *** POSTGRESQL

#[tokio::test]
async fn a_file_of_postgresql_is_a_new_schema() {
    const NAME: &str = "ozden_restore";
    const COPY: &str = "ozden restore \"copy\"";
    let quoted = COPY.replace('"', "\"\"");
    let driver = open_postgres().await;
    let driver = driver.as_ref();
    new_postgres(driver, NAME, &[&quoted]).await;
    run(driver, NAME, POSTGRES_SCHEMA).await;
    let (file, exported) = export(driver, NAME, DumpContent::All).await;

    let imported = import(driver, COPY, &file).await.unwrap();
    assert_eq!(by_name(&imported.tables), by_name(&exported.tables));
    assert_eq!(imported.notes.len(), 1, "{:?}", imported.notes);
    assert!(imported.notes[0].contains("search_path"));
    let (again, _) = export(driver, COPY, DumpContent::All).await;
    let same_name = again.replace(&format!("\"{quoted}\""), &format!("\"{NAME}\""));
    assert_same_files(&file, &same_name);

    let error = refusal(driver, COPY, &file).await;
    assert!(error.contains("already"), "{error}");
    let (after, _) = export(driver, COPY, DumpContent::All).await;
    assert_same_files(&again, &after);
    new_postgres(driver, NAME, &[&quoted]).await;

    run(
        driver,
        NAME,
        "CREATE TABLE no_key (n int); INSERT INTO no_key VALUES (1)",
    )
    .await;
    let (one_table, _) = export(driver, NAME, DumpContent::All).await;
    let (source, sqlite) = make_sqlite("CREATE TABLE t (id INTEGER PRIMARY KEY)").await;
    let (of_sqlite, _) = export(sqlite.as_ref(), "main", DumpContent::All).await;
    end_sqlite(sqlite, source).await;
    check_refused_files(driver, COPY, &one_table, &of_sqlite).await;
    for (old, new, reason) in [
        (
            "CREATE TABLE \"no_key\"",
            "DROP   TABLE \"no_key\"",
            "does not write",
        ),
        (
            "INSERT INTO \"no_key\"",
            "INSERT INTO\"a\".\"key\"",
            "does not write",
        ),
        ("(1)", "(a)", "stopped at the rows of no_key"),
        ("\n(1)", "1;;;", "stopped at the rows of no_key"),
    ] {
        let error = refusal(driver, COPY, &changed(&one_table, old, new)).await;
        assert!(error.contains(reason), "{reason}: {error}");
    }
    let schemas = "SELECT count(*) FROM pg_namespace WHERE nspname LIKE 'ozden restore %'";
    assert_eq!(rows_of(driver, "public", schemas).await, ["0"]);
    run(driver, "public", &format!("DROP SCHEMA {NAME} CASCADE")).await;
    driver.close().await;
}

/// The types of an extension are in a schema of their own, and the file needs the extension
#[tokio::test]
async fn a_file_of_postgresql_needs_its_extensions() {
    const NAME: &str = "ozden_restore_ext";
    const COPY: &str = "ozden_restore_ext_copy";
    const PLACE: &str = "ozden_restore_ext_types";
    let driver = open_postgres().await;
    let driver = driver.as_ref();
    new_postgres(driver, NAME, &[COPY, PLACE]).await;
    run(
        driver,
        NAME,
        &format!(
            "CREATE SCHEMA {PLACE}; CREATE EXTENSION citext SCHEMA {PLACE};
             CREATE TABLE people (name {PLACE}.citext PRIMARY KEY, others {PLACE}.citext[]);
             INSERT INTO people VALUES ('Ada', '{{a,B}}')"
        ),
    )
    .await;
    let (file, _) = export(driver, NAME, DumpContent::All).await;
    import(driver, COPY, &file).await.unwrap();
    let (rows, _) = export(driver, NAME, DumpContent::Rows).await;
    run(driver, COPY, "DELETE FROM people").await;
    import(driver, COPY, &rows).await.unwrap();
    let found = format!(
        "SET search_path TO {COPY}, {PLACE}; SELECT name, others FROM people WHERE name = 'aDA'"
    );
    assert_eq!(rows_of(driver, COPY, &found).await, ["Ada {a,B}"]);

    run(
        driver,
        "public",
        &format!("DROP SCHEMA {COPY} CASCADE; DROP EXTENSION citext CASCADE"),
    )
    .await;
    let error = refusal(driver, COPY, &file).await;
    assert!(error.contains("CREATE EXTENSION \"citext\";"), "{error}");
    run(
        driver,
        "public",
        &format!("DROP SCHEMA {NAME} CASCADE; DROP SCHEMA {PLACE} CASCADE"),
    )
    .await;
    driver.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stopped_import_of_postgresql_leaves_nothing() {
    const NAME: &str = "ozden_restore_stop";
    const COPY: &str = "ozden_restore_stopped";
    let driver: Arc<dyn Driver> = open_postgres().await.into();
    new_postgres(driver.as_ref(), NAME, &[COPY]).await;
    run(driver.as_ref(), NAME, &many_rows()).await;
    let (file, _) = export(driver.as_ref(), NAME, DumpContent::All).await;
    let error = stop_in_the_middle(driver.clone(), COPY, &file).await;
    assert_eq!(error, STOPPED);
    let schemas = format!("SELECT count(*) FROM pg_namespace WHERE nspname = '{COPY}'");
    assert_eq!(rows_of(driver.as_ref(), "public", &schemas).await, ["0"]);

    let (rows, _) = export(driver.as_ref(), NAME, DumpContent::Rows).await;
    run(driver.as_ref(), NAME, "DELETE FROM many").await;
    let error = stop_in_the_middle(driver.clone(), NAME, &rows).await;
    assert_eq!(error, STOPPED);
    assert_eq!(
        rows_of(driver.as_ref(), NAME, "SELECT count(*) FROM many").await,
        ["0"]
    );
    run(
        driver.as_ref(),
        "public",
        &format!("DROP SCHEMA {NAME} CASCADE"),
    )
    .await;
}

#[tokio::test]
async fn the_rows_of_postgresql_go_into_the_same_tables() {
    const NAME: &str = "ozden_restore_rows";
    const OTHER: &str = "ozden_restore_into";
    let driver = open_postgres().await;
    let driver = driver.as_ref();
    // (the key from people to a_likes waits for the end of the transaction: else no order of the rows is right)
    let more = "ALTER TABLE people ADD CONSTRAINT fk_best FOREIGN KEY (best) REFERENCES a_likes (id) DEFERRABLE INITIALLY DEFERRED;
                CREATE TYPE mood AS ENUM ('sad', 'ok');
                CREATE TABLE moods (id int GENERATED ALWAYS AS IDENTITY PRIMARY KEY, above int REFERENCES moods, m mood, ms mood[],
                                    twice int GENERATED ALWAYS AS (id * 2) STORED);
                CREATE TABLE ozden_db_rows (id int PRIMARY KEY, above int REFERENCES ozden_db_rows)";
    let structure = format!("{}; {more}", structure("serial PRIMARY KEY"));
    new_postgres(driver, NAME, &[]).await;
    new_postgres(driver, OTHER, &[]).await;
    for name in [NAME, OTHER] {
        run(driver, name, &structure).await;
    }
    run(driver, NAME, ROWS).await;
    run(
        driver,
        NAME,
        "INSERT INTO moods (m, ms) VALUES ('ok', '{sad,NULL}'), (NULL, NULL); UPDATE moods SET above = 2 WHERE id = 1;
         INSERT INTO ozden_db_rows VALUES (1, 2), (2, NULL)",
    )
    .await;
    run(driver, OTHER, OWN_ROWS).await;
    run(
        driver,
        OTHER,
        "CREATE TABLE seen (n int);
         CREATE FUNCTION see() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN INSERT INTO seen VALUES (NEW.id); RETURN NEW; END $$;
         CREATE TRIGGER sees AFTER INSERT ON people FOR EACH ROW EXECUTE FUNCTION see()",
    )
    .await;
    let (file, _) = export(driver, NAME, DumpContent::Rows).await;
    keep("postgres-rows.sql", &file);
    let imported = import(driver, OTHER, &file).await.unwrap();
    assert_eq!(rows_of(driver, OTHER, PEOPLE).await, ALL_PEOPLE);
    assert_eq!(rows_of(driver, OTHER, COUNTS).await, ["4 3 3"]);
    assert_eq!(
        rows_of(driver, OTHER, "SELECT * FROM moods ORDER BY id").await,
        ["1 2 ok {sad,NULL} 2", "2 NULL NULL NULL 4"]
    );
    assert_eq!(
        rows_of(driver, OTHER, "SELECT count(*) FROM ozden_db_rows").await,
        ["2"]
    );
    assert_eq!(imported.notes.len(), 1);
    assert!(imported.notes[0].contains("sees"), "{:?}", imported.notes);
    assert_eq!(
        rows_of(driver, OTHER, "SELECT count(*) FROM seen").await,
        ["3"]
    );
    // The next numbers come after the new rows
    let next = "INSERT INTO people (name) VALUES ('next') RETURNING id";
    assert_eq!(rows_of(driver, OTHER, next).await, ["8"]);
    let next = "INSERT INTO moods (m) VALUES ('ok') RETURNING id";
    assert_eq!(rows_of(driver, OTHER, next).await, ["3"]);

    let error = refusal(driver, OTHER, &file).await;
    assert!(
        error.contains("duplicate key") && error.contains("Nothing is imported."),
        "{error}"
    );
    assert_eq!(rows_of(driver, OTHER, COUNTS).await, ["5 3 3"]);

    run(
        driver,
        OTHER,
        "DROP TRIGGER sees ON people; TRUNCATE people, a_likes, moods, ozden_db_rows",
    )
    .await;
    for (old, new) in [
        ("(2, 5, NULL)", "(2, 8, NULL)"),
        ("'two', 7,", "'two', 8,"),
        ("'three', 5, 2", "'three', 5, 4"),
    ] {
        let error = refusal(driver, OTHER, &changed(&file, old, new)).await;
        assert!(error.contains("foreign key"), "{error}");
        assert_eq!(rows_of(driver, OTHER, COUNTS).await, ["0 0 3"]);
    }
    for (change, reason) in [
        (
            "ALTER TABLE a_likes ALTER price TYPE numeric(8,2)",
            "numeric(8,2) here and numeric(12,4) in the file",
        ),
        (
            "ALTER TABLE a_likes ALTER price TYPE numeric(12,4); ALTER TABLE no_key RENAME t TO u",
            "no column t",
        ),
        ("DROP TABLE no_key", "There is no table no_key"),
    ] {
        run(driver, OTHER, change).await;
        let error = refusal(driver, OTHER, &file).await;
        assert!(error.contains(reason), "{reason}: {error}");
    }
    // A trigger that leaves the rows out without an error is found by their count
    run(
        driver,
        OTHER,
        "CREATE TABLE no_key (n int, t text);
         CREATE FUNCTION leave_out() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RETURN NULL; END $$;
         CREATE TRIGGER outs BEFORE INSERT ON no_key FOR EACH ROW EXECUTE FUNCTION leave_out()",
    )
    .await;
    let error = refusal(driver, OTHER, &file).await;
    assert!(error.contains("0 of 3 rows were written"), "{error}");
    assert_eq!(rows_of(driver, OTHER, COUNTS).await, ["0 0 0"]);
    run(
        driver,
        "public",
        &format!("DROP SCHEMA {NAME} CASCADE; DROP SCHEMA {OTHER} CASCADE"),
    )
    .await;
    driver.close().await;
}

// *** SQLITE

/// WHY the driver is dropped first: Windows does not delete a file that is open
pub async fn end_sqlite(driver: impl Deref<Target = dyn Driver>, file: PathBuf) {
    driver.close().await;
    drop(driver);
    std::fs::remove_file(file).unwrap();
}

pub fn import_to_file(text: &str, new_file: &Path) -> DbResult<DatabaseImported> {
    let file = TextFile::new(text);
    import_to_new_sqlite_file(&file.0, new_file, &Progress::default())
}

#[tokio::test]
async fn a_file_of_sqlite_is_a_new_file() {
    let (source, driver) = make_sqlite(SQLITE_FILE).await;
    let (dump, exported) = export(driver.as_ref(), "main", DumpContent::All).await;
    let copy = TextFile(new_file());
    let imported = import_to_file(&dump, &copy.0).unwrap();
    assert_eq!(by_name(&imported.tables), by_name(&exported.tables));
    let second = open_sqlite(&copy.0).await;
    let (again, _) = export(second.as_ref(), "main", DumpContent::All).await;
    assert_same_files(&dump, &again);
    second.close().await;
    drop(second);

    let before = std::fs::read(&copy.0).unwrap();
    let error = import_to_file(&dump, &copy.0).unwrap_err();
    assert!(error.contains("already"), "{error}");
    assert_eq!(std::fs::read(&copy.0).unwrap(), before);
    let error = refusal(driver.as_ref(), "main", &dump).await;
    assert!(error.contains("never over a database"), "{error}");
    let (rows, _) = export(driver.as_ref(), "main", DumpContent::Rows).await;
    let nowhere = new_file();
    let error = import_to_file(&rows, &nowhere).unwrap_err();
    assert!(error.contains("only the rows"), "{error}");
    end_sqlite(driver, source).await;

    let sql = "CREATE TABLE t (n INT); INSERT INTO t VALUES (1); CREATE INDEX i ON t (n)";
    let (source, driver) = make_sqlite(sql).await;
    let (small, _) = export(driver.as_ref(), "main", DumpContent::All).await;
    for (old, new, reason) in [
        ("CREATE TABLE t", "DROP   TABLE t", "does not write"),
        ("INSERT INTO \"t\"", "INSERT INTO a.t", "does not write"),
        ("(n INT)", "(n I;T)", "stopped at the table t"),
        ("ON t (n)", "ON t (a)", "stopped at the index i"),
    ] {
        let error = import_to_file(&changed(&small, old, new), &nowhere).unwrap_err();
        assert!(error.contains(reason), "{reason}: {error}");
    }
    // Cut anywhere after its first lines
    let start = small.find("-- [").unwrap();
    for end in start..small.len() - 1 {
        let error = import_to_file(&small[..end], &nowhere).unwrap_err();
        assert!(error.contains("not whole"), "{end}: {error}");
    }
    let stopped = Progress::default();
    stopped.stop();
    let file = TextFile::new(&small);
    let error = import_to_new_sqlite_file(&file.0, &nowhere, &stopped).unwrap_err();
    assert_eq!(error, STOPPED);
    let mut part = nowhere.clone().into_os_string();
    part.push(".part");
    assert!(!nowhere.exists() && !Path::new(&part).exists());
    end_sqlite(driver, source).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stopped_import_of_sqlite_leaves_nothing() {
    let (source, driver) = make_sqlite(&many_rows()).await;
    let driver: Arc<dyn Driver> = driver.into();
    let (dump, _) = export(driver.as_ref(), "main", DumpContent::All).await;
    let (file, nowhere) = (TextFile::new(&dump), new_file());
    let progress = Arc::new(Progress::default());
    let work = {
        let (file, nowhere, progress) = (file.0.clone(), nowhere.clone(), progress.clone());
        std::thread::spawn(move || import_to_new_sqlite_file(&file, &nowhere, &progress))
    };
    while progress.read().rows == 0 && !work.is_finished() {
        std::thread::yield_now();
    }
    progress.stop();
    assert_eq!(work.join().unwrap().unwrap_err(), STOPPED);
    assert!(!nowhere.exists());

    let (rows, _) = export(driver.as_ref(), "main", DumpContent::Rows).await;
    run(driver.as_ref(), "main", "DELETE FROM many").await;
    let error = stop_in_the_middle(driver.clone(), "main", &rows).await;
    assert_eq!(error, STOPPED);
    assert_eq!(
        rows_of(driver.as_ref(), "main", "SELECT count(*) FROM many").await,
        ["0"]
    );
    end_sqlite(driver, source).await;
}

#[tokio::test]
async fn the_rows_of_sqlite_go_into_the_same_tables() {
    let structure =
        structure("INTEGER PRIMARY KEY").replace("best INT", "best INT REFERENCES a_likes (id)");
    let (source, driver) = make_sqlite(&structure).await;
    let (into, filled) = make_sqlite(&structure).await;
    let other = filled.as_ref();
    run(driver.as_ref(), "main", ROWS).await;
    run(other, "main", OWN_ROWS).await;
    run(
        other,
        "main",
        "INSERT INTO no_key VALUES (7, 'own'); CREATE TABLE seen (n);
         CREATE TRIGGER sees AFTER INSERT ON people BEGIN INSERT INTO seen VALUES (NEW.id); END;
         CREATE TRIGGER sleeps AFTER DELETE ON people BEGIN INSERT INTO seen VALUES ('insert'); END",
    )
    .await;
    let (file, _) = export(driver.as_ref(), "main", DumpContent::Rows).await;
    keep("sqlite-rows.sql", &file);
    let imported = import(other, "main", &file).await.unwrap();
    assert_eq!(rows_of(other, "main", PEOPLE).await, ALL_PEOPLE);
    assert_eq!(rows_of(other, "main", COUNTS).await, ["4 3 4"]);
    assert_eq!(
        imported.notes,
        ["The triggers of the tables ran for the new rows: sees."]
    );

    let error = refusal(other, "main", &file).await;
    assert!(
        error.contains("UNIQUE") && error.contains("Nothing is imported."),
        "{error}"
    );
    run(
        other,
        "main",
        "DELETE FROM no_key; PRAGMA foreign_keys = OFF; DELETE FROM a_likes; DELETE FROM people",
    )
    .await;
    for (old, new) in [("(2, 5, NULL)", "(2, 8, NULL)"), ("'two', 7,", "'two', 8,")] {
        let error = refusal(other, "main", &changed(&file, old, new)).await;
        assert!(error.contains("FOREIGN KEY"), "{error}");
        assert_eq!(rows_of(other, "main", COUNTS).await, ["0 0 0"]);
    }
    run(other, "main", "DROP TABLE no_key").await;
    let error = refusal(other, "main", &file).await;
    assert!(error.contains("There is no table no_key"), "{error}");
    run(other, "main", "CREATE TABLE no_key (n INT, t BLOB)").await;
    let error = refusal(other, "main", &file).await;
    assert!(error.contains("BLOB here and TEXT in the file"), "{error}");
    assert_eq!(rows_of(other, "main", COUNTS).await, ["0 0 0"]);
    end_sqlite(driver, source).await;
    end_sqlite(filled, into).await;
}
