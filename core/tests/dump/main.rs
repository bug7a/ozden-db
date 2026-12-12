// Bismillah
//
// dump/main.rs - Ozden DB v0.4
// A WHOLE DATABASE AS A FILE, on the three kinds: a database with everything a file can hold is written, the file runs as
// the client of its kind runs it, and the new database gives the same file again. What a file can not hold is said.
// The file read back by the app: restore.rs. The databases: samples.rs.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

#[path = "../common/cable.rs"]
mod cable;
#[path = "../common/mod.rs"]
mod common;
mod losses;
mod restore;
mod samples;

use ozden_db_core::{DatabaseExport, Driver, DumpContent, Progress};
use samples::*;

// *** MYSQL

#[tokio::test]
async fn a_database_of_mysql_comes_back_from_its_file() {
    const NAME: &str = "ozden_safety_dump";
    const COPY: &str = "ozden_safety_dump copy";
    let driver = common::open().await;
    fill_mysql(driver.as_ref(), NAME).await;

    let (file, exported) = export(driver.as_ref(), NAME, DumpContent::All).await;
    keep("mysql.sql", &file);
    assert!(
        !file.contains("DEFINER="),
        "a user of this server is in the file"
    );
    let rows: Vec<(String, u64)> = exported
        .tables
        .iter()
        .map(|table| (table.name.clone(), table.rows))
        .collect();
    assert!(rows.contains(&("people".to_string(), 3)), "{rows:?}");
    assert!(has_note(&exported, "permissions"));
    assert!(has_note(&exported, "nightly"), "{:?}", exported.notes);

    new_mysql(driver.as_ref(), COPY).await;
    run(driver.as_ref(), COPY, &file).await;
    let (again, _) = export(driver.as_ref(), COPY, DumpContent::All).await;
    assert_same_files(&file, &again);
    run(
        driver.as_ref(),
        "",
        &format!("DROP DATABASE `{NAME}`; DROP DATABASE `{COPY}`"),
    )
    .await;
    driver.close().await;
}

// *** POSTGRESQL

#[tokio::test]
async fn a_schema_of_postgresql_comes_back_from_its_file() {
    const NAME: &str = "ozden_dump";
    const COPY: &str = "ozden dump copy";
    let driver = open_postgres().await;
    new_postgres(driver.as_ref(), NAME, &[COPY]).await;
    run(driver.as_ref(), NAME, POSTGRES_SCHEMA).await;

    let (file, exported) = export(driver.as_ref(), NAME, DumpContent::All).await;
    keep("postgres.sql", &file);
    assert_eq!(exported.notes.len(), 2, "{:?}", exported.notes);
    assert!(has_note(&exported, "materialized views counted"));
    let copied = file.replacen(
        &format!("CREATE SCHEMA IF NOT EXISTS \"{NAME}\";\nSET LOCAL search_path TO \"{NAME}\""),
        &format!("CREATE SCHEMA IF NOT EXISTS \"{COPY}\";\nSET LOCAL search_path TO \"{COPY}\""),
        1,
    );
    assert_ne!(copied, file);
    run(driver.as_ref(), "public", &copied).await;
    let (again, _) = export(driver.as_ref(), COPY, DumpContent::All).await;
    assert_same_files(
        &file,
        &again.replace(&format!("\"{COPY}\""), &format!("\"{NAME}\"")),
    );
    run(
        driver.as_ref(),
        "public",
        &format!("DROP SCHEMA \"{NAME}\" CASCADE; DROP SCHEMA \"{COPY}\" CASCADE"),
    )
    .await;
    driver.close().await;
}

// *** SQLITE

#[tokio::test]
async fn a_file_of_sqlite_comes_back_from_its_file() {
    let (file, driver) = make_sqlite(SQLITE_FILE).await;
    let (dump, exported) = export(driver.as_ref(), "main", DumpContent::All).await;
    keep("sqlite.sql", &dump);
    assert_eq!(exported.notes, Vec::<String>::new());
    let (second_file, second) = make_sqlite(&dump).await;
    let (again, _) = export(second.as_ref(), "main", DumpContent::All).await;
    assert_same_files(&dump, &again);

    let copy = new_file();
    std::fs::write(&copy, "").unwrap();
    let progress = Progress::default();
    driver.copy_database(&copy, &progress).await.unwrap();
    assert_eq!(progress.read().percent, None.or(progress.read().percent));
    let third = open_sqlite(&copy).await;
    let (from_copy, _) = export(third.as_ref(), "main", DumpContent::All).await;
    assert_same_files(&dump, &from_copy);
    assert!(driver.is_own_file(&file) && !driver.is_own_file(&copy));
    for driver in [driver, second, third] {
        driver.close().await;
    }
    for file in [file, second_file, copy] {
        std::fs::remove_file(file).unwrap();
    }
}

// *** WHAT IS NOT IN THE FILE IS SAID

#[tokio::test]
async fn the_chosen_tables_of_mysql_take_only_what_works_without_the_others() {
    const NAME: &str = "ozden_safety_dump_part";
    let driver = common::open().await;
    new_mysql(driver.as_ref(), NAME).await;
    run(
        driver.as_ref(),
        NAME,
        &format!(
            "CREATE TABLE people (id INT AUTO_INCREMENT PRIMARY KEY, boss INT, FOREIGN KEY (boss) REFERENCES people (id));
             CREATE TABLE a_likes (id INT AUTO_INCREMENT PRIMARY KEY, person INT NOT NULL,
                 FOREIGN KEY a_key (person) REFERENCES people (id));
             CREATE TABLE gone (id INT);
             CREATE TABLE old_one (id INT) ENGINE = MyISAM;
             INSERT INTO people VALUES (5, NULL), (6, 5);
             INSERT INTO a_likes VALUES (1, 5);
             CREATE VIEW of_people AS SELECT id FROM people;
             CREATE VIEW a_of_view AS SELECT id FROM of_people;
             CREATE VIEW of_likes AS SELECT id FROM a_likes;
             CREATE VIEW broken AS SELECT id FROM gone;
             CREATE TRIGGER t_people BEFORE INSERT ON people FOR EACH ROW SET NEW.boss = NULL;
             CREATE PROCEDURE named() SELECT * FROM {NAME}.people;
             DROP TABLE gone"
        ),
    )
    .await;

    let (file, all) = export(driver.as_ref(), NAME, DumpContent::All).await;
    for note in [
        "the view broken",
        "procedure named names",
        "The engine of old_one",
    ] {
        assert!(has_note(&all, note), "{note}: {:?}", all.notes);
    }
    assert!(file.contains("VIEW `a_of_view`") && !file.contains("VIEW `broken`"));

    let chosen = ["a_likes", "a_of_view", "of_likes", "old_one"];
    let (file, some) = try_export(driver.as_ref(), NAME, DumpContent::All, Some(&chosen))
        .await
        .unwrap();
    assert_eq!(some.tables.len(), 2);
    assert!(!file.contains("CREATE TABLE `people`") && !file.contains("t_people"));
    assert!(file.contains("VIEW `of_likes`") && !file.contains("VIEW `a_of_view`"));
    for note in [
        "points at people",
        "the view a_of_view, which reads of_people",
    ] {
        assert!(has_note(&some, note), "{note}: {:?}", some.notes);
    }

    let (file, _) = export(driver.as_ref(), NAME, DumpContent::Structure).await;
    assert!(!file.contains("INSERT INTO") && !file.contains("AUTO_INCREMENT="));
    let (file, rows) = export(driver.as_ref(), NAME, DumpContent::Rows).await;
    assert!(!file.contains("CREATE "));
    let names: Vec<&str> = rows
        .tables
        .iter()
        .map(|table| table.name.as_str())
        .collect();
    assert_eq!(
        names,
        ["people", "a_likes", "old_one"],
        "a key before the rows that point at it"
    );

    let no_one = try_export(driver.as_ref(), "ozden_safety_none", DumpContent::All, None).await;
    assert!(no_one.unwrap_err().contains("ozden_safety_none"));
    let of_server = try_export(driver.as_ref(), "MySQL", DumpContent::All, None).await;
    assert!(of_server.unwrap_err().contains("of the server itself"));
    run(driver.as_ref(), "", &format!("DROP DATABASE `{NAME}`")).await;
    driver.close().await;
}

#[tokio::test]
async fn the_chosen_tables_of_postgresql_take_only_what_works_without_the_others() {
    const NAME: &str = "ozden_dump_part";
    let driver = open_postgres().await;
    let sql = format!(
        "DROP SCHEMA IF EXISTS {NAME} CASCADE; DROP SCHEMA IF EXISTS {NAME}_2 CASCADE; CREATE SCHEMA {NAME};
         CREATE SCHEMA {NAME}_2; CREATE TABLE {NAME}_2.far (id int PRIMARY KEY); SET search_path TO {NAME};
         DO $$ BEGIN CREATE ROLE ozden_dump_role; EXCEPTION WHEN duplicate_object THEN NULL; END $$;
         CREATE TABLE people (id serial PRIMARY KEY, boss int REFERENCES people, far int REFERENCES {NAME}_2.far);
         CREATE TABLE a_likes (id int PRIMARY KEY, person int NOT NULL CONSTRAINT a_key REFERENCES people);
         INSERT INTO people VALUES (5, NULL), (6, 5);
         INSERT INTO a_likes VALUES (1, 5);
         CREATE VIEW of_people AS SELECT id FROM people;
         CREATE VIEW a_of_view AS SELECT id FROM of_people;
         CREATE VIEW of_likes AS SELECT id FROM a_likes;
         CREATE VIEW of_far AS SELECT id FROM {NAME}_2.far;
         CREATE MATERIALIZED VIEW counted AS SELECT count(*) FROM a_likes;
         CREATE FUNCTION all_people() RETURNS SETOF people LANGUAGE sql AS 'SELECT * FROM people';
         CREATE FUNCTION named() RETURNS bigint LANGUAGE sql AS 'SELECT count(*) FROM {NAME}.people';
         CREATE AGGREGATE my_sum (int) (SFUNC = int4pl, STYPE = int);
         CREATE VIEW of_sum AS SELECT my_sum(id) FROM a_likes;
         ALTER TABLE a_likes ENABLE ROW LEVEL SECURITY;
         CREATE POLICY for_one ON a_likes TO ozden_dump_role USING (id = 1)"
    );
    run(driver.as_ref(), "public", &sql).await;

    let (file, all) = export(driver.as_ref(), NAME, DumpContent::All).await;
    for note in [
        "the function my_sum(integer)",
        "the view of_sum, which needs the function my_sum(integer)",
        "people_far_fkey of people, which needs table ozden_dump_part_2.far",
        "things of other schemas, which are not in it: table ozden_dump_part_2.far",
        "function named() names the schema",
        "the policies for_one of a_likes",
    ] {
        assert!(has_note(&all, note), "{note}: {:#?}", all.notes);
    }
    assert!(file.contains("CREATE FUNCTION all_people") || file.contains("FUNCTION all_people"));
    assert!(file.contains("ENABLE ROW LEVEL SECURITY") && !file.contains("CREATE POLICY"));

    let chosen = ["a_likes", "a_of_view", "of_likes", "counted"];
    let (file, some) = try_export(driver.as_ref(), NAME, DumpContent::All, Some(&chosen))
        .await
        .unwrap();
    assert_eq!(some.tables.len(), 1);
    assert!(!file.contains("CREATE TABLE \"people\"") && !file.contains("people_id_seq"));
    assert!(
        file.contains("VIEW \"of_likes\"")
            && file.contains("REFRESH MATERIALIZED VIEW \"counted\"")
    );
    for note in [
        "the foreign key a_key of a_likes, which needs people",
        "the view a_of_view, which needs of_people",
        "the function all_people(), which needs people",
    ] {
        assert!(has_note(&some, note), "{note}: {:#?}", some.notes);
    }

    let (file, rows) = export(driver.as_ref(), NAME, DumpContent::Rows).await;
    assert!(!file.contains("CREATE ") && !file.contains("setval"));
    let names: Vec<&str> = rows
        .tables
        .iter()
        .map(|table| table.name.as_str())
        .collect();
    assert_eq!(names, ["people", "a_likes"]);
    let (file, structure) = export(driver.as_ref(), NAME, DumpContent::Structure).await;
    assert!(!file.contains("INSERT INTO") && !file.contains("setval") && !file.contains("REFRESH"));
    assert!(has_note(
        &structure,
        "materialized views counted without rows"
    ));

    let no_one = try_export(driver.as_ref(), "ozden_dump_none", DumpContent::All, None).await;
    assert!(no_one.unwrap_err().contains("ozden_dump_none"));
    run(
        driver.as_ref(),
        "public",
        &format!(
            "DROP SCHEMA {NAME} CASCADE; DROP SCHEMA {NAME}_2 CASCADE; DROP ROLE ozden_dump_role"
        ),
    )
    .await;
    driver.close().await;
}

#[tokio::test]
async fn a_virtual_table_of_sqlite_is_only_in_the_copy_of_the_file() {
    let (file, driver) = make_sqlite(
        "CREATE TABLE notes (id INTEGER PRIMARY KEY, body TEXT);
         CREATE TABLE people (id INTEGER PRIMARY KEY, boss INTEGER REFERENCES people (id));
         CREATE TABLE a_likes (id INTEGER PRIMARY KEY, person INTEGER REFERENCES people (id));
         CREATE VIRTUAL TABLE found USING fts5(body, content = 'notes', content_rowid = 'id');
         CREATE TRIGGER finds AFTER INSERT ON notes BEGIN INSERT INTO found (rowid, body) VALUES (NEW.id, NEW.body); END;
         CREATE TRIGGER trims AFTER UPDATE OF body ON notes BEGIN UPDATE notes SET body = trim(body) WHERE id = NEW.id; END;
         CREATE VIEW in_found AS SELECT rowid FROM found;
         CREATE VIEW a_view AS SELECT * FROM in_found;
         CREATE VIEW of_notes AS SELECT count(*) AS n FROM notes;
         INSERT INTO notes VALUES (1, 'one two'), (2, 'three');
         INSERT INTO people VALUES (1, 2), (2, NULL);
         INSERT INTO a_likes VALUES (1, 2)",
    )
    .await;
    let (dump, all) = export(driver.as_ref(), "main", DumpContent::All).await;
    assert!(dump.contains("CREATE TRIGGER trims") && dump.contains("CREATE VIEW of_notes"));
    for left in ["fts5", "found_data", "CREATE TRIGGER finds", "in_found"] {
        assert!(!dump.contains(left), "{left}");
    }
    for note in [
        "Not in the file: found.",
        "trigger finds, which uses found",
        "view a_view, which uses in_found",
    ] {
        assert!(has_note(&all, note), "{note}: {:#?}", all.notes);
    }
    let (copy, second) = make_sqlite(&dump).await;
    run(
        second.as_ref(),
        "main",
        "INSERT INTO notes VALUES (3, 'a write works')",
    )
    .await;

    let chosen = ["a_likes"];
    let (_, some) = try_export(driver.as_ref(), "main", DumpContent::All, Some(&chosen))
        .await
        .unwrap();
    assert_eq!(some.tables.len(), 1);
    assert!(has_note(&some, "people"), "{:#?}", some.notes);
    let (_, rows) = export(driver.as_ref(), "main", DumpContent::Rows).await;
    let names: Vec<&str> = rows
        .tables
        .iter()
        .map(|table| table.name.as_str())
        .collect();
    assert_eq!(names, ["notes", "people", "a_likes"]);

    let whole = new_file();
    driver
        .copy_database(&whole, &Progress::default())
        .await
        .unwrap();
    let third = open_sqlite(&whole).await;
    let found = third
        .run_query(
            "main",
            "SELECT rowid FROM found WHERE found MATCH 'two'",
            false,
        )
        .await
        .unwrap();
    assert_eq!(
        (found.error.as_ref(), found.results[0].rows.len()),
        (None, 1)
    );
    for driver in [driver, second, third] {
        driver.close().await;
    }
    for file in [file, copy, whole] {
        std::fs::remove_file(file).unwrap();
    }
}

// *** ONE MOMENT, AND A STOP

/// A file that calls back when the first row is written, before the next byte goes in
struct Watched<F: FnMut() + Send> {
    text: Vec<u8>,
    at_first_row: Option<F>,
}

impl<F: FnMut() + Send> std::io::Write for Watched<F> {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.text.extend_from_slice(bytes);
        if bytes.windows(11).any(|part| part == b"INSERT INTO") {
            if let Some(mut call) = self.at_first_row.take() {
                call();
            }
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn request_of(database: &str, key: &str) -> DatabaseExport {
    DatabaseExport {
        database: database.to_string(),
        content: DumpContent::All,
        tables: None,
        cancel_key: key.to_string(),
    }
}

/// The table b_second gets a row of another session while the rows of a_first are written: the file has none of it.
/// Then a Stop in the middle of the rows ends the work
async fn check_moment_and_stop(
    driver: &dyn Driver,
    other: std::sync::Arc<dyn Driver>,
    database: &'static str,
) {
    const ROWS: usize = 30_000;
    let many: Vec<String> = (0..ROWS)
        .map(|n| format!("({n}, 'a text of row {n}')"))
        .collect();
    let many = many.join(", ");
    run(
        driver,
        database,
        &format!(
            "CREATE TABLE a_first (id INT PRIMARY KEY, t VARCHAR(40)); CREATE TABLE b_second (id INT PRIMARY KEY, t VARCHAR(40));
             INSERT INTO a_first VALUES {many}; INSERT INTO b_second VALUES (1, 'one')"
        ),
    )
    .await;
    let runtime = tokio::runtime::Handle::current();
    let write_there = {
        let (other, runtime) = (other.clone(), runtime.clone());
        move || {
            let other = other.clone();
            tokio::task::block_in_place(|| {
                runtime.block_on(async move {
                    run(
                        other.as_ref(),
                        database,
                        "INSERT INTO b_second VALUES (2, 'two')",
                    )
                    .await;
                })
            });
        }
    };
    let mut file = Watched {
        text: Vec::new(),
        at_first_row: Some(write_there),
    };
    let exported = driver
        .export_database(&request_of(database, ""), &Progress::default(), &mut file)
        .await
        .unwrap();
    assert_eq!(
        (exported.tables[0].rows, exported.tables[1].rows),
        (ROWS as u64, 1)
    );

    let progress = std::sync::Arc::new(Progress::default());
    let stop = {
        let (other, progress) = (other.clone(), progress.clone());
        move || {
            let _ = other.server_version();
            progress.stop();
        }
    };
    let mut file = Watched {
        text: Vec::new(),
        at_first_row: Some(stop),
    };
    let stopped = driver
        .export_database(&request_of(database, "dump-1"), &progress, &mut file)
        .await;
    assert_eq!(stopped.unwrap_err(), "It was stopped.");
    assert!(progress.read().rows < ROWS as u64);
    // (the driver still works, and nothing waits for the stopped read)
    assert!(!driver.cancel_query("dump-1").await.unwrap());
    let (_, again) = export(driver, database, DumpContent::All).await;
    assert_eq!(again.tables[1].rows, 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_of_mysql_is_of_one_moment() {
    const NAME: &str = "ozden_safety_dump_moment";
    let driver = common::open().await;
    new_mysql(driver.as_ref(), NAME).await;
    let other: std::sync::Arc<dyn Driver> = common::open().await.into();
    check_moment_and_stop(driver.as_ref(), other, NAME).await;
    run(driver.as_ref(), "", &format!("DROP DATABASE {NAME}")).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_of_postgresql_is_of_one_moment() {
    const NAME: &str = "ozden_dump_moment";
    let driver = open_postgres().await;
    let make_empty = format!("DROP SCHEMA IF EXISTS {NAME} CASCADE; CREATE SCHEMA {NAME}");
    run(driver.as_ref(), "public", &make_empty).await;
    let other: std::sync::Arc<dyn Driver> = open_postgres().await.into();
    check_moment_and_stop(driver.as_ref(), other, NAME).await;
    run(
        driver.as_ref(),
        "public",
        &format!("DROP SCHEMA {NAME} CASCADE"),
    )
    .await;
}
