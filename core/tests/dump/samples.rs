// Bismillah
//
// dump/samples.rs - Ozden DB v0.4
// What the tests of the files of a whole database share: a database of each kind with every sort of thing in it (names with
// quotes, keys in a circle, bodies with ";", every type), and the functions that make one and write it into a file.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::common;
use ozden_db_core::{
    check_dump, connect, create_sqlite_file, ConnectionSettings, DatabaseExport, DatabaseExported,
    DbResult, Driver, DumpContent, Progress, Secrets, SshTrust,
};
use std::path::{Path, PathBuf};

// *** A FILE

pub async fn run(driver: &dyn Driver, database: &str, sql: &str) {
    let run = driver.run_query(database, sql, true).await.unwrap();
    assert_eq!(run.error, None, "{}", &sql[..sql.len().min(3000)]);
}

pub async fn try_export(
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

pub async fn export(
    driver: &dyn Driver,
    database: &str,
    content: DumpContent,
) -> (String, DatabaseExported) {
    try_export(driver, database, content, None).await.unwrap()
}

/// The file without the two lines that tell which database it is from
pub fn body_of(file: &str) -> Vec<&str> {
    file.lines()
        .filter(|line| {
            !line.starts_with("-- From: ") && !line.starts_with("-- End of the export: ")
        })
        .collect()
}

pub fn assert_same_files(first: &str, second: &str) {
    let (first, second) = (body_of(first), body_of(second));
    for (line, (old, new)) in first.iter().zip(&second).enumerate() {
        assert_eq!(old, new, "line {line}");
    }
    assert_eq!(first.len(), second.len(), "the count of the lines");
}

pub fn has_note(exported: &DatabaseExported, text: &str) -> bool {
    exported.notes.iter().any(|note| note.contains(text))
}

/// What OZDEN_DB_KEEP_DUMPS=<folder> gets: the files, to run them in the real clients by hand
pub fn keep(name: &str, file: &str) {
    if let Ok(folder) = std::env::var("OZDEN_DB_KEEP_DUMPS") {
        std::fs::write(Path::new(&folder).join(name), file).unwrap();
    }
}

// *** MYSQL

/// WHY with sql_mode = '': an old database has zero dates, and routines made in a session of another mode
pub const MYSQL_DATABASE: &str = r#"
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
pub const MYSQL_OTHERS: &str = r#"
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

/// Makes the database of the two texts above
pub async fn fill_mysql(driver: &dyn Driver, name: &str) {
    new_mysql(driver, name).await;
    let tables = MYSQL_DATABASE.replace(
        "CREATE VIEW a_first",
        "CREATE VIEW z_second AS SELECT id, name, 'İ' AS i FROM people;\nCREATE VIEW a_first",
    );
    run(driver, name, &tables).await;
    run(driver, name, MYSQL_OTHERS).await;
}

pub async fn new_mysql(driver: &dyn Driver, name: &str) {
    run(
        driver,
        "",
        &format!(
            "DROP DATABASE IF EXISTS `{name}`; CREATE DATABASE `{name}` CHARACTER SET utf8mb4"
        ),
    )
    .await;
}

// *** POSTGRESQL

pub fn postgres_settings() -> ConnectionSettings {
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
pub async fn open_postgres() -> Box<dyn Driver> {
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

pub async fn connect_postgres(database: &str) -> Box<dyn Driver> {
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

/// An empty schema, and no one of the other names
pub async fn new_postgres(driver: &dyn Driver, schema: &str, others: &[&str]) {
    let drops: Vec<String> = [&[schema], others]
        .concat()
        .iter()
        .map(|name| format!("DROP SCHEMA IF EXISTS \"{name}\" CASCADE; "))
        .collect();
    let sql = format!("{}CREATE SCHEMA \"{schema}\"", drops.concat());
    run(driver, "public", &sql).await;
}

pub const POSTGRES_SCHEMA: &str = r#"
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

// *** SQLITE

pub const SQLITE_FILE: &str = r#"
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

pub fn new_file() -> PathBuf {
    static COUNT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let number = COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let name = format!("ozden-db-test-dump-{}-{number}.sqlite", std::process::id());
    std::env::temp_dir().join(name)
}

pub async fn open_sqlite(file: &Path) -> Box<dyn Driver> {
    let settings = ConnectionSettings {
        kind: "sqlite".to_string(),
        file: file.display().to_string(),
        ..common::settings()
    };
    connect(&settings, &Secrets::default(), &SshTrust::default())
        .await
        .unwrap()
}

pub async fn make_sqlite(sql: &str) -> (PathBuf, Box<dyn Driver>) {
    let file = new_file();
    create_sqlite_file(&file.display().to_string()).unwrap();
    let driver = open_sqlite(&file).await;
    run(driver.as_ref(), "main", sql).await;
    (file, driver)
}
