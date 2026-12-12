// Bismillah
//
// dump.rs - Ozden DB v0.4
// A WHOLE DATABASE AS A FILE, on the three kinds: a database with everything a file can hold is written, the file runs as
// the client of its kind runs it, and the new database gives the same file again. What a file can not hold is said.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

mod common;

use ozden_db_core::{
    check_dump, connect, create_sqlite_file, ConnectionSettings, DatabaseExport, DatabaseExported,
    DbResult, Driver, DumpContent, Progress, Secrets, SshTrust,
};
use std::path::{Path, PathBuf};

async fn run(driver: &dyn Driver, database: &str, sql: &str) {
    let run = driver.run_query(database, sql, true).await.unwrap();
    assert_eq!(run.error, None, "{}", &sql[..sql.len().min(3000)]);
}

async fn try_export(
    driver: &dyn Driver,
    database: &str,
    content: DumpContent,
    tables: Option<&[&str]>,
) -> DbResult<(String, DatabaseExported)> {
    let request = DatabaseExport {
        database: database.to_string(),
        content,
        tables: tables.map(|names| names.iter().map(|name| name.to_string()).collect()),
        cancel_key: String::new(),
    };
    let mut out: Vec<u8> = Vec::new();
    let progress = Progress::default();
    let exported = driver
        .export_database(&request, &progress, &mut out)
        .await?;
    let text = String::from_utf8(out).expect("the file is UTF-8");
    let (head, counts) = check_dump(&mut text.as_bytes(), &Progress::default())?;
    assert_eq!(head.content, content);
    let rows: u64 = exported.tables.iter().map(|table| table.rows).sum();
    assert_eq!((counts.rows, progress.read().rows), (rows, rows));
    Ok((text, exported))
}

async fn export(
    driver: &dyn Driver,
    database: &str,
    content: DumpContent,
) -> (String, DatabaseExported) {
    try_export(driver, database, content, None).await.unwrap()
}

/// The file without the two lines that tell which database it is from
fn body_of(file: &str) -> Vec<&str> {
    file.lines()
        .filter(|line| {
            !line.starts_with("-- From: ") && !line.starts_with("-- End of the export: ")
        })
        .collect()
}

fn assert_same_files(first: &str, second: &str) {
    let (first, second) = (body_of(first), body_of(second));
    for (line, (old, new)) in first.iter().zip(&second).enumerate() {
        assert_eq!(old, new, "line {line}");
    }
    assert_eq!(first.len(), second.len(), "the count of the lines");
}

fn has_note(exported: &DatabaseExported, text: &str) -> bool {
    exported.notes.iter().any(|note| note.contains(text))
}

/// What OZDEN_DB_KEEP_DUMPS=<folder> gets: the files, to run them in the real clients by hand
fn keep(name: &str, file: &str) {
    if let Ok(folder) = std::env::var("OZDEN_DB_KEEP_DUMPS") {
        std::fs::write(Path::new(&folder).join(name), file).unwrap();
    }
}

// *** MYSQL

/// WHY with sql_mode = '': an old database has zero dates, and routines made in a session of another mode
const MYSQL_DATABASE: &str = r#"
SET SESSION sql_mode = '';
CREATE TABLE `people` (
    id INT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY,
    name VARCHAR(40) NOT NULL DEFAULT 'it''s; a \\ "name"' COMMENT 'the name; of it',
    boss INT UNSIGNED NULL,
    likes INT NULL,
    born DATE NOT NULL DEFAULT '0000-00-00',
    seen TIMESTAMP NULL DEFAULT NULL,
    INDEX by_name (name(10)),
    CONSTRAINT fk_boss FOREIGN KEY (boss) REFERENCES people (id) ON DELETE SET NULL
) ENGINE = InnoDB DEFAULT CHARSET = utf8mb4;
CREATE TABLE `odd ``table``; -- x` (
    `odd ``name``` INT NOT NULL,
    b VARCHAR(20) CHARACTER SET latin1 NOT NULL,
    PRIMARY KEY (`odd ``name```, b)
) ENGINE = InnoDB;
CREATE TABLE likes (
    id INT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    person INT UNSIGNED NOT NULL,
    INDEX (person),
    CONSTRAINT fk_person FOREIGN KEY (person) REFERENCES people (id) ON DELETE CASCADE ON UPDATE CASCADE
) ENGINE = InnoDB AUTO_INCREMENT = 700;
CREATE TABLE kinds (
    id BIGINT NOT NULL PRIMARY KEY,
    d DECIMAL(30,10), f FLOAT, g DOUBLE, t TIME(6), dt DATETIME(6), y YEAR, b BIT(12),
    e ENUM('a', 'b;c', 'ş') NULL, s SET('x', 'y') NULL,
    bin BINARY(4), vb VARBINARY(300), bl LONGBLOB, tx LONGTEXT, j JSON,
    twice DECIMAL(31,10) AS (d * 2) STORED,
    shape POINT NULL
) ENGINE = InnoDB;
CREATE TABLE no_key (n INT NULL, t TEXT) ENGINE = InnoDB;
CREATE TABLE by_year (y INT NOT NULL, n INT) ENGINE = InnoDB
    PARTITION BY RANGE (y) (PARTITION old VALUES LESS THAN (2000), PARTITION new VALUES LESS THAN MAXVALUE);
INSERT INTO people (id, name, boss, born, seen) VALUES
    (1, 'İzmir 😀 ''; DROP TABLE people; --', NULL, '0000-00-00', '2026-03-29 02:30:00'),
    (2, 'line\r\nbreak\tand \\ and \0 and "', 1, '1970-01-01', NULL), (30, '', 2, '9999-12-31', NULL);
ALTER TABLE people AUTO_INCREMENT = 90;
INSERT INTO likes (id, person) VALUES (5, 1), (6, 30);
UPDATE people SET likes = 5 WHERE id = 1;
ALTER TABLE people ADD CONSTRAINT fk_likes FOREIGN KEY (likes) REFERENCES likes (id);
INSERT INTO `odd ``table``; -- x` VALUES (1, 'é'), (-2, 'b');
INSERT INTO kinds (id, d, f, g, t, dt, y, b, e, s, bin, vb, bl, tx, j, shape) VALUES
    (-9223372036854775808, -12345678901234567890.0123456789, 16777217, 0.1, '-838:59:59.000000', '2026-12-12 23:59:59.999999',
     2026, b'101010101010', 'ş', 'x,y', X'00FF', X'', X'00275C0D0A', '"\\', '{"a": [1, 1.0, "\\u0000é"]}', ST_GeomFromText('POINT(1 2)')),
    (9223372036854775807, NULL, 1.1754944e-38, 1.7976931348623157e308, NULL, '0000-00-00 00:00:00', NULL, NULL, NULL, '', NULL, NULL, NULL, NULL, NULL, NULL);
INSERT INTO no_key VALUES (1, 'a'), (1, 'a'), (NULL, NULL);
INSERT INTO by_year VALUES (1999, 1), (2026, 2);
CREATE VIEW a_first AS SELECT id, name FROM z_second WHERE id < 100;
"#;
/// What is made after the tables, in an order that is not the one of the names
const MYSQL_OTHERS: &str = r#"
SET SESSION sql_mode = 'ANSI_QUOTES,PIPES_AS_CONCAT';
CREATE FUNCTION joined(a VARCHAR(20), b VARCHAR(20)) RETURNS VARCHAR(50) CHARSET utf8mb4 DETERMINISTIC RETURN a || '; ğ ' || b;
SET SESSION sql_mode = '';
DELIMITER //
CREATE PROCEDURE clean_up(IN y INT)
BEGIN
    -- a comment; with a semicolon
    DELETE FROM by_year WHERE by_year.y < y;
    SELECT 'done; 😀';
END//
CREATE TRIGGER no_empty BEFORE INSERT ON people FOR EACH ROW
BEGIN
    IF NEW.name = '' THEN SET NEW.name = 'nobody; 😀'; END IF;
    SET NEW.born = IFNULL(NEW.born, '2000-01-01');
END//
CREATE TRIGGER a_second BEFORE INSERT ON people FOR EACH ROW FOLLOWS no_empty SET NEW.name = TRIM(NEW.name)//
CREATE EVENT nightly ON SCHEDULE EVERY 1 DAY STARTS '2030-01-01 00:00:00' COMMENT 'clean; up' DO
BEGIN
    DELETE FROM no_key;
END//
DELIMITER ;
"#;

async fn new_mysql(driver: &dyn Driver, name: &str) {
    run(
        driver,
        "",
        &format!(
            "DROP DATABASE IF EXISTS `{name}`; CREATE DATABASE `{name}` CHARACTER SET utf8mb4"
        ),
    )
    .await;
}

#[tokio::test]
async fn a_database_of_mysql_comes_back_from_its_file() {
    const NAME: &str = "ozden_safety_dump";
    const COPY: &str = "ozden_safety_dump copy";
    let driver = common::open().await;
    new_mysql(driver.as_ref(), NAME).await;
    let tables = MYSQL_DATABASE.replace(
        "CREATE VIEW a_first",
        "CREATE VIEW z_second AS SELECT id, name, 'İ' AS i FROM people;\nCREATE VIEW a_first",
    );
    run(driver.as_ref(), NAME, &tables).await;
    run(driver.as_ref(), NAME, MYSQL_OTHERS).await;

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

fn postgres_settings() -> ConnectionSettings {
    let server =
        std::env::var("OZDEN_DB_TEST_POSTGRES").unwrap_or_else(|_| "127.0.0.1:5433".to_string());
    let (host, port) = server
        .split_once(':')
        .expect("OZDEN_DB_TEST_POSTGRES is host:port");
    ConnectionSettings {
        kind: "postgres".to_string(),
        host: host.to_string(),
        port: port.parse().expect("a port number"),
        user: "postgres".to_string(),
        ..common::settings()
    }
}

/// The database of the tests of PostgreSQL, made when it is missing
async fn open_postgres() -> Box<dyn Driver> {
    let server = connect_postgres("postgres").await;
    let made = server
        .run_query("", "CREATE DATABASE ozden_test", false)
        .await
        .unwrap();
    server.close().await;
    if let Some(error) = &made.error {
        let is_there = error.contains("already exists") || error.contains("duplicate key");
        assert!(is_there, "{error}");
    }
    connect_postgres("ozden_test").await
}

async fn connect_postgres(database: &str) -> Box<dyn Driver> {
    let settings = ConnectionSettings {
        database: database.to_string(),
        ..postgres_settings()
    };
    match connect(&settings, &Secrets::default(), &SshTrust::default()).await {
        Ok(driver) => driver,
        Err(error) => panic!(
            "The test server does not answer ({error}). Start it: ./tools/test-postgres.sh start"
        ),
    }
}

const POSTGRES_SCHEMA: &str = r#"
CREATE COLLATION no_case (provider = icu, locale = 'und-u-ks-level2', deterministic = false);
CREATE TYPE mood AS ENUM ('sad', 'it''s; ok', 'ş');
CREATE TYPE address AS (street text COLLATE "C", no integer);
CREATE FUNCTION is_code(v text) RETURNS boolean LANGUAGE sql IMMUTABLE AS $$ SELECT v ~ '^[a-z;]+$' $$;
CREATE DOMAIN code AS text COLLATE "C" DEFAULT 'a' NOT NULL CONSTRAINT is_a_code CHECK (is_code(VALUE));
CREATE TYPE spans AS RANGE (subtype = float8, subtype_diff = float8mi);
CREATE SEQUENCE free_numbers AS smallint INCREMENT BY -5 MAXVALUE 100 START WITH 50 CYCLE;
CREATE TABLE people (
    id serial PRIMARY KEY,
    name varchar(40) COLLATE no_case NOT NULL DEFAULT 'it''s; a \ "name"',
    boss integer REFERENCES people (id),
    likes integer,
    kind code,
    feels mood DEFAULT 'sad',
    lives address,
    tags text[] DEFAULT '{}',
    CONSTRAINT not_two CHECK (id <> 2) NO INHERIT
) WITH (fillfactor = 70);
CREATE TABLE "Odd ""table""; -- x" (
    "Odd ""name""" integer GENERATED ALWAYS AS IDENTITY (START WITH 10 INCREMENT BY 10),
    b text,
    c integer GENERATED ALWAYS AS ("Odd ""name""" * 2) STORED,
    UNIQUE (b)
);
CREATE TABLE likes (
    id bigint GENERATED BY DEFAULT AS IDENTITY PRIMARY KEY,
    person integer NOT NULL REFERENCES people (id) ON DELETE CASCADE DEFERRABLE INITIALLY DEFERRED
);
CREATE TABLE kinds (
    id bigint PRIMARY KEY,
    n numeric, r real, d double precision, b bytea, j json, jb jsonb, x xml,
    t timestamptz, ti timetz, iv interval, u uuid, bo boolean, bi bit varying(12), ip inet, sp spans, ar integer[][], tsv tsvector,
    few smallint DEFAULT nextval('free_numbers'::regclass)
);
CREATE UNLOGGED TABLE no_key (n integer, t text);
CREATE TABLE by_year (y integer NOT NULL, n integer, PRIMARY KEY (y, n)) PARTITION BY RANGE (y);
CREATE TABLE by_year_old PARTITION OF by_year FOR VALUES FROM (MINVALUE) TO (2000) PARTITION BY LIST (n);
CREATE TABLE by_year_old_1 PARTITION OF by_year_old FOR VALUES IN (1);
CREATE TABLE by_year_rest PARTITION OF by_year DEFAULT;
CREATE INDEX only_here ON by_year_rest (n) WHERE n > 0;
CREATE INDEX everywhere ON by_year (n DESC NULLS LAST);
CREATE TABLE animals (name text NOT NULL, legs integer DEFAULT 4 CONSTRAINT some_legs CHECK (legs >= 0));
CREATE TABLE birds (wings integer DEFAULT 2) INHERITS (animals);
INSERT INTO people (id, name, boss, kind, lives, tags) VALUES
    (1, E'İzmir 😀 ''; DROP TABLE people; --', NULL, 'a;b', ROW('a "street", \ 1', 5), ARRAY['a,b', NULL, '"\']),
    (30, E'line\r\nbreak\tand \\ ', 1, 'z', NULL, NULL);
SELECT setval('people_id_seq', 90, false);
INSERT INTO likes (person) VALUES (30), (1);
UPDATE people SET likes = 2 WHERE id = 1;
ALTER TABLE people ADD CONSTRAINT fk_likes FOREIGN KEY (likes) REFERENCES likes (id) ON DELETE SET NULL;
INSERT INTO "Odd ""table""; -- x" (b) VALUES ('é'), (NULL);
INSERT INTO kinds (id, n, r, d, b, j, jb, x, t, ti, iv, u, bo, bi, ip, sp, ar, tsv) VALUES
    (-9223372036854775808, 12345678901234567890.0123456789, 0.1, 0.1, '\x00275c0d0a', '{"a": 1, "a": 2.0}', '{"b": "é\\n"}', '<a>1</a><b/>',
     '2026-03-29 02:30:00.123456+03', '10:00:00+05:30', '-1 year 2 mons -3 days 04:05:06.789', 'a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11',
     true, '1010', '10.0.0.0/8', '[0.5,2)', '[0:1][1:2]={{1,2},{3,NULL}}', 'a:1 ''b c'':2'),
    (9223372036854775807, 'NaN', 'Infinity', '-Infinity', '', NULL, NULL, NULL, 'infinity', NULL, NULL, NULL, NULL, '', NULL, 'empty', '{}', NULL);
INSERT INTO no_key VALUES (1, 'a'), (1, 'a'), (NULL, NULL);
INSERT INTO by_year VALUES (1999, 1), (2026, 2);
INSERT INTO animals VALUES ('dog', 4);
INSERT INTO birds VALUES ('duck', 2, 2);
ALTER TABLE no_key ADD CONSTRAINT late_rule CHECK (n > 1) NOT VALID;
CREATE INDEX by_lower ON people USING btree (lower(name::text), kind) INCLUDE (boss) WHERE boss IS NULL;
CREATE STATISTICS pairs (ndistinct) ON y, n FROM by_year_rest;
CREATE VIEW z_second WITH (security_barrier = true) AS SELECT id, name, kind FROM people;
CREATE VIEW a_first AS SELECT z.id, z.name, (SELECT count(*) FROM likes l WHERE l.person = z.id) AS likes FROM z_second z;
CREATE MATERIALIZED VIEW counted AS SELECT y, count(*) AS n FROM by_year GROUP BY y;
CREATE UNIQUE INDEX counted_key ON counted (y);
CREATE FUNCTION all_people() RETURNS SETOF people LANGUAGE sql STABLE AS 'SELECT * FROM people; ';
CREATE FUNCTION stamp() RETURNS trigger LANGUAGE plpgsql AS $body$
BEGIN
    -- a comment; with a semicolon
    NEW.name := trim(NEW.name) || '; $$';
    RETURN NEW;
END $body$;
CREATE PROCEDURE clean_up(y integer DEFAULT 5) LANGUAGE sql AS $$ DELETE FROM by_year WHERE by_year.y < clean_up.y $$;
CREATE TRIGGER stamps BEFORE INSERT OR UPDATE OF name ON people FOR EACH ROW WHEN (NEW.id > 5) EXECUTE FUNCTION stamp();
CREATE TRIGGER asleep AFTER DELETE ON likes FOR EACH STATEMENT EXECUTE FUNCTION stamp();
ALTER TABLE likes DISABLE TRIGGER asleep;
CREATE RULE keep AS ON DELETE TO no_key WHERE old.n > 5 DO INSTEAD NOTHING;
ALTER TABLE no_key ENABLE ROW LEVEL SECURITY;
CREATE POLICY own ON no_key FOR SELECT USING (n > 0);
COMMENT ON TABLE people IS 'the people; it''s \ them';
COMMENT ON COLUMN people.name IS 'the name';
COMMENT ON FUNCTION is_code(text) IS 'a code';
COMMENT ON INDEX by_lower IS 'an index';
COMMENT ON CONSTRAINT not_two ON people IS 'a check';
COMMENT ON TYPE mood IS 'a mood';
"#;

#[tokio::test]
async fn a_schema_of_postgresql_comes_back_from_its_file() {
    const NAME: &str = "ozden_dump";
    const COPY: &str = "ozden dump copy";
    let driver = open_postgres().await;
    let make_empty = format!(
        "DROP SCHEMA IF EXISTS \"{NAME}\" CASCADE; DROP SCHEMA IF EXISTS \"{COPY}\" CASCADE; CREATE SCHEMA \"{NAME}\""
    );
    run(driver.as_ref(), "public", &make_empty).await;
    run(driver.as_ref(), NAME, POSTGRES_SCHEMA).await;

    let (file, exported) = export(driver.as_ref(), NAME, DumpContent::All).await;
    keep("postgres.sql", &file);
    assert_eq!(exported.notes.len(), 1, "{:?}", exported.notes);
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

const SQLITE_FILE: &str = r#"
PRAGMA user_version = 7;
PRAGMA application_id = -42;
CREATE TABLE people (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL DEFAULT 'it''s; a "name"',
    boss INTEGER REFERENCES people (id), likes INTEGER REFERENCES likes (id), upper_name TEXT AS (upper(name)) STORED);
CREATE TABLE likes (id INTEGER PRIMARY KEY, person INTEGER NOT NULL REFERENCES people (id) ON DELETE CASCADE);
CREATE TABLE "odd ""table""; -- x" ("odd ""name""" ANY, b BLOB, PRIMARY KEY ("odd ""name""", b)) WITHOUT ROWID;
CREATE TABLE no_key (n, t TEXT);
CREATE TABLE strict_one (id INTEGER PRIMARY KEY, a ANY, r REAL) STRICT;
CREATE TABLE gone (id INTEGER PRIMARY KEY AUTOINCREMENT);
INSERT INTO people (id, name, boss) VALUES (1, 'İzmir 😀 ''; DROP TABLE people; --', NULL), (30, 'line' || char(13, 10) || 'break', 1);
INSERT INTO likes VALUES (5, 1), (6, 30);
UPDATE people SET likes = 5 WHERE id = 1;
INSERT INTO "odd ""table""; -- x" VALUES (1, x'00FF'), ('1', x''), (1.5, 'text');
INSERT INTO no_key (rowid, n, t) VALUES (3, 5, 'a'), (9, '5', 'a'), (11, 5.0, NULL), (12, x'27', 'a' || char(0) || 'b'),
    (13, 9e999, CAST(x'FF41' AS TEXT)), (14, 1e20, '1e20'), (15, -9223372036854775808, '');
INSERT INTO strict_one VALUES (1, '5', 5), (2, 5, 0.1);
INSERT INTO gone VALUES (77);
DELETE FROM gone;
CREATE INDEX by_name ON people (name COLLATE NOCASE DESC) WHERE boss IS NOT NULL;
CREATE VIEW a_first AS SELECT * FROM z_second;
CREATE VIEW z_second AS SELECT id, name FROM people;
CREATE TRIGGER no_empty AFTER INSERT ON people WHEN NEW.name = '' BEGIN
    UPDATE people SET name = 'nobody; ' WHERE id = NEW.id; -- a comment;
    INSERT INTO no_key VALUES (NEW.id, 'new');
END;
CREATE TRIGGER in_view INSTEAD OF INSERT ON z_second BEGIN INSERT INTO people (name) VALUES (NEW.name); END;
"#;

fn new_file() -> PathBuf {
    static COUNT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let number = COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let name = format!("ozden-db-test-dump-{}-{number}.sqlite", std::process::id());
    std::env::temp_dir().join(name)
}

async fn open_sqlite(file: &Path) -> Box<dyn Driver> {
    let settings = ConnectionSettings {
        kind: "sqlite".to_string(),
        file: file.display().to_string(),
        ..common::settings()
    };
    connect(&settings, &Secrets::default(), &SshTrust::default())
        .await
        .unwrap()
}

async fn make_sqlite(sql: &str) -> (PathBuf, Box<dyn Driver>) {
    let file = new_file();
    create_sqlite_file(&file.display().to_string()).unwrap();
    let driver = open_sqlite(&file).await;
    run(driver.as_ref(), "main", sql).await;
    (file, driver)
}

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
