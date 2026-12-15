// Bismillah
//
// trigger_judge.rs - Ozden DB v0.4
// WHAT A REFUSED CHANGE WOULD HAVE BROKEN, with the server as the judge: every trigger here meets every change of the
// structure. When the app makes the change, the trigger must write what it wrote before it; when the app refuses it, the
// same change is made past the app, and the trigger must fail or write something else: a change refused for nothing stops
// the work of a person, one that goes through loses their rows. A trigger written in a new way gets its line in BODIES.
// OZDEN_DB_JUDGE=<words> takes only the triggers with these words, OZDEN_DB_JUDGE_FILE=<file> the triggers of a file in
// their place: the statements of one on each line (checks/random-triggers.py writes them); one the server does not take,
// or that fails before the change, is left out.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use ozden_db_core::{
    connect, create_sqlite_file, CellValue, ColumnDefault, ColumnDefinition, ConnectionSettings,
    Driver, SchemaChange, Secrets, SshTrust,
};
use std::collections::BTreeMap;

/// The tables, each with its columns and its row. WHY texts: a value that moves into the column beside it is no error there.
/// "status" is a table and a column of others; "date", "day" and "hour" are words of the language too
const TABLES: &[(&str, &[&str], &str)] = &[
    ("orders", &["id", "status", "note", "amount"], ""),
    (
        "log",
        &["id", "status", "note", "amount"],
        "1, 'ls', 'ln', 'la'",
    ),
    ("kept", &["id", "status", "note", "amount"], ""),
    ("buyers", &["id", "status", "note"], "7, 'bs', 'bn'"),
    ("status", &["id", "code"], "1, 'sc'"),
    ("days", &["id", "date", "day"], "1, '2026-01-31', 'dd'"),
    ("shifts", &["id", "start", "hour"], "1, '2026-01-31', '9'"),
];
const MYSQL: &str = "mysql";
const POSTGRES: &str = "postgres";
const SQLITE: &str = "sqlite";

/// What a trigger after a new row of orders does: (the kinds, its statements)
const BODIES: &[(&[&str], &str)] = &[
    (&[MYSQL, POSTGRES, SQLITE], "INSERT INTO log (status) VALUES (NEW.status);"),
    (&[MYSQL, POSTGRES, SQLITE], "INSERT INTO log (id, note) VALUES (NEW.id, NEW.note);"),
    (&[MYSQL, POSTGRES, SQLITE], "INSERT INTO log VALUES (NEW.id, NEW.status, NEW.note, 'x');"),
    (&[MYSQL, POSTGRES, SQLITE], "INSERT INTO kept SELECT * FROM log;"),
    (&[MYSQL, POSTGRES, SQLITE], "INSERT INTO kept SELECT l.* FROM buyers b JOIN log l ON l.id < b.id;"),
    (&[MYSQL, POSTGRES, SQLITE], "INSERT INTO kept (id, status, note) SELECT b.* FROM buyers b, log l;"),
    (&[MYSQL, POSTGRES, SQLITE], "INSERT INTO kept (status) SELECT b.status FROM buyers b, log l;"),
    (&[MYSQL, POSTGRES, SQLITE], "INSERT INTO kept (id, note) SELECT * FROM (SELECT id, note FROM log) x;"),
    (&[MYSQL, POSTGRES, SQLITE], "INSERT INTO kept (note) SELECT l.note AS status FROM log l;"),
    (&[MYSQL, POSTGRES, SQLITE], "INSERT INTO kept (note) SELECT s.code FROM status s;"),
    (&[MYSQL, POSTGRES, SQLITE], "INSERT INTO kept (note) SELECT 'x' WHERE EXISTS (SELECT * FROM log);"),
    (&[MYSQL, POSTGRES, SQLITE], "INSERT INTO kept (note) SELECT COUNT(*) FROM log;"),
    (&[MYSQL, POSTGRES, SQLITE], "INSERT INTO kept (id, note) SELECT DISTINCT id, note FROM log;"),
    (&[MYSQL, POSTGRES, SQLITE], "UPDATE buyers SET status = NEW.status WHERE id = NEW.id;"),
    (&[MYSQL, POSTGRES, SQLITE], "UPDATE buyers SET note = (SELECT note FROM log WHERE id = 1);"),
    (&[MYSQL, POSTGRES, SQLITE], "DELETE FROM buyers WHERE note IN (SELECT status FROM log) OR id = 7;"),
    (&[MYSQL, POSTGRES], "DELETE FROM log; INSERT INTO log (amount) VALUES ('status of the log');"),
    (&[MYSQL], "REPLACE log SET id = 9, note = NEW.note;"),
    (&[MYSQL], "INSERT IGNORE log SELECT DISTINCT * FROM kept;"),
    (&[MYSQL], "INSERT INTO kept SELECT SQL_NO_CACHE * FROM log;"),
    (&[MYSQL], "UPDATE buyers b, log SET b.note = log.status WHERE log.id < b.id;"),
    (&[MYSQL], "DELETE b FROM buyers b JOIN log l ON l.id < b.id;"),
    (&[MYSQL], "BEGIN DECLARE status VARCHAR(20) DEFAULT 'own'; INSERT INTO kept (note) VALUES (status); END;"),
    (&[MYSQL], "SELECT note INTO @status FROM log; INSERT INTO kept (note) VALUES (@status);"),
    (&[MYSQL], "IF EXISTS (SELECT * FROM log) THEN INSERT INTO kept (note) VALUES ('x'); END IF;"),
    (
        &[MYSQL],
        "INSERT INTO buyers (id, note) VALUES (NEW.id, 'x') ON DUPLICATE KEY UPDATE status = NEW.status;",
    ),
    (&[POSTGRES], "INSERT INTO kept (note) VALUES (to_jsonb(NEW.*)->>'note');"),
    (&[POSTGRES], "INSERT INTO kept (note) VALUES (to_jsonb(NEW)->>'note');"),
    (&[POSTGRES], "INSERT INTO kept SELECT NEW.*;"),
    (&[POSTGRES], "INSERT INTO kept SELECT (NEW).*;"),
    (&[POSTGRES], "INSERT INTO kept VALUES (NEW.*);"),
    (&[POSTGRES], "INSERT INTO kept SELECT DISTINCT ON (id) * FROM log ORDER BY id;"),
    (&[POSTGRES], "INSERT INTO kept (note) SELECT to_jsonb(l.*)->>'note' FROM log l;"),
    (&[POSTGRES], "INSERT INTO kept TABLE log;"),
    (&[POSTGRES], "WITH gone AS (DELETE FROM log RETURNING *) INSERT INTO kept SELECT * FROM gone;"),
    (&[POSTGRES], "INSERT INTO log AS l VALUES (NEW.id, NEW.status);"),
    (&[POSTGRES], "DELETE FROM buyers USING log WHERE log.id < buyers.id;"),
    (&[POSTGRES], "DECLARE r log%ROWTYPE; BEGIN SELECT * INTO r FROM log; INSERT INTO kept (note) VALUES (r.note); END;"),
    (&[POSTGRES], "DECLARE r record; BEGIN SELECT * INTO r FROM log; INSERT INTO kept (note) VALUES (r.status); END;"),
    (&[POSTGRES], "DECLARE r log; BEGIN SELECT * INTO r FROM log; INSERT INTO kept VALUES (r.*); END;"),
    (&[POSTGRES], "DECLARE a text; b text; BEGIN SELECT * INTO a, b FROM log; INSERT INTO kept (note) VALUES (b); END;"),
    (&[POSTGRES], "DECLARE status text := 'own'; BEGIN INSERT INTO kept (note) VALUES (status); END;"),
    (
        &[POSTGRES],
        "DECLARE r record; BEGIN r := NEW; INSERT INTO kept (note) VALUES (r.note); END;",
    ),
    (
        &[POSTGRES],
        "DECLARE r record; BEGIN SELECT NEW.* INTO r; INSERT INTO kept (note) VALUES (r.note); END;",
    ),
    (
        &[POSTGRES],
        "DECLARE status text; BEGIN UPDATE buyers SET status = 'own' RETURNING id INTO status; END;",
    ),
    (&[POSTGRES], "EXECUTE 'INSERT INTO log (note) VALUES ($1)' USING NEW.status;"),
    (&[POSTGRES], "EXECUTE format('INSERT INTO %I (note) VALUES ($1)', 'log') USING NEW.note;"),
    (&[POSTGRES], "EXECUTE 'INSERT INTO kept SELECT ($1).*' USING NEW;"),
    (&[POSTGRES], "EXECUTE format('INSERT INTO kept (note) SELECT note FROM log');"),
    (&[POSTGRES], "EXECUTE format('INSERT INTO kept (note) SELECT note FROM %I', 'log');"),
    (&[POSTGRES], "EXECUTE concat('DELETE FROM log WHERE status = ', quote_literal('ls'));"),
    (
        &[POSTGRES],
        "CREATE TEMP TABLE status AS SELECT NEW.note AS word; \
         INSERT INTO kept (note) SELECT word FROM status; DROP TABLE pg_temp.status;",
    ),
    (
        &[POSTGRES],
        "INSERT INTO buyers (id, note) VALUES (NEW.id, 'x') ON CONFLICT (id) DO UPDATE SET status = excluded.note;",
    ),
    (&[MYSQL, POSTGRES, SQLITE], "UPDATE log SET note = NEW.note WHERE status = 'ls';"),
    (&[MYSQL, POSTGRES, SQLITE], "INSERT INTO kept (id, status) SELECT id, status FROM log UNION ALL SELECT id, status FROM buyers;"),
    (&[MYSQL, POSTGRES, SQLITE], "INSERT INTO kept (note) SELECT MAX(l.note) FROM log l GROUP BY l.status;"),
    (&[MYSQL, POSTGRES, SQLITE], "INSERT INTO kept (note) SELECT CASE WHEN l.status = 'ls' THEN l.note END FROM log AS l;"),
    (&[MYSQL, POSTGRES, SQLITE], "INSERT INTO kept (note) SELECT x.note FROM (SELECT l.note, l.id FROM log l) x;"),
    (&[MYSQL, POSTGRES, SQLITE], "INSERT INTO kept (id, note) SELECT b.id, (SELECT l.status FROM log l WHERE l.id < b.id) FROM buyers b;"),
    (&[MYSQL, POSTGRES, SQLITE], "INSERT INTO log (id, status, note) SELECT id, note, status FROM buyers;"),
    (&[MYSQL], "UPDATE `log` l SET l.`note` = NEW.`note` WHERE l.id = 1;"),
    (&[MYSQL], "INSERT INTO log SET note = NEW.note;"),
    (&[MYSQL], "BEGIN DECLARE n VARCHAR(40); DECLARE c CURSOR FOR SELECT note FROM log; OPEN c; FETCH c INTO n; CLOSE c; INSERT INTO kept (note) VALUES (n); END;"),
    (&[MYSQL], "BEGIN DECLARE a, b, c, d VARCHAR(40); DECLARE x CURSOR FOR SELECT * FROM log; OPEN x; FETCH x INTO a, b, c, d; CLOSE x; INSERT INTO kept (note) VALUES (c); END;"),
    (&[MYSQL], "BEGIN DECLARE a, b, c, d VARCHAR(40); SELECT * INTO a, b, c, d FROM log; INSERT INTO kept (note) VALUES (c); END;"),
    (&[POSTGRES], "INSERT INTO kept (note) WITH x AS (SELECT note FROM log) SELECT note FROM x;"),
    (&[POSTGRES], "UPDATE \"log\" l SET \"note\" = NEW.\"note\" WHERE l.id = 1;"),
    (&[POSTGRES], "DECLARE r record; BEGIN FOR r IN SELECT * FROM log LOOP INSERT INTO kept (note) VALUES (r.note); END LOOP; END;"),
    (&[POSTGRES], "DECLARE s text; BEGIN INSERT INTO log (id, note) VALUES (NEW.id, NEW.note) RETURNING status INTO s; END;"),
    (&[POSTGRES], "DECLARE n text; BEGIN SELECT note INTO n FROM log; INSERT INTO kept (note) VALUES (n); END;"),
    (&[POSTGRES], "IF (SELECT count(*) FROM log) > 0 THEN INSERT INTO kept (note) VALUES ('status'); END IF;"),
    (&[POSTGRES], "PERFORM 1 FROM log WHERE status = 'ls'; INSERT INTO kept (note) VALUES (FOUND::text);"),
    (&[POSTGRES], "INSERT INTO kept (note) SELECT row_to_json(l)->>'note' FROM log l;"),
    (&[POSTGRES], "INSERT INTO kept (note) SELECT string_agg(l.note, ',') FROM log l;"),
    (&[POSTGRES], "INSERT INTO log SELECT (jsonb_populate_record(NULL::log, to_jsonb(NEW))).*;"),
    (&[POSTGRES], "INSERT INTO kept (note) VALUES (jsonb_build_object('status', NEW.note)->>'status');"),
    (&[MYSQL, POSTGRES, SQLITE], "UPDATE days SET day = date('2026-01-02');"),
    (&[MYSQL, POSTGRES, SQLITE], "UPDATE days SET date = date('2026-01-02') WHERE id = 1;"),
    (&[MYSQL, POSTGRES, SQLITE], "UPDATE days SET day = CAST('2026-01-02' AS date);"),
    (&[MYSQL, SQLITE], "UPDATE days SET day = date(date);"),
    (&[MYSQL], "UPDATE days SET date = DATE_ADD('2026-01-02', INTERVAL 1 DAY);"),
    (&[MYSQL], "UPDATE days SET date = '2026-01-02' + INTERVAL (1 + 1) DAY WHERE id < 5;"),
    (&[MYSQL], "UPDATE days SET date = '2026-01-02' + INTERVAL '1' DAY;"),
    (&[MYSQL], "UPDATE days SET date = TIMESTAMPDIFF(DAY, '2026-01-01', '2026-02-01');"),
    (&[MYSQL], "UPDATE days SET day = TIMESTAMPDIFF(DAY, date, '2026-02-01');"),
    (&[MYSQL], "UPDATE days SET date = EXTRACT(DAY FROM '2026-01-02');"),
    (&[POSTGRES], "UPDATE days SET date = EXTRACT(day FROM '2026-01-02'::timestamp);"),
    (&[POSTGRES], "UPDATE days SET day = '2026-01-02'::date;"),
    (&[POSTGRES], "UPDATE days SET day = date::date + 1;"),
    (&[POSTGRES], "DECLARE d date := '2026-01-02'; BEGIN UPDATE days SET day = d; END;"),
    (&[SQLITE], "UPDATE days SET day = strftime('%d', date);"),
    (&[MYSQL, POSTGRES], "UPDATE days SET day = EXTRACT(MONTH FROM CAST(date AS date));"),
    (&[MYSQL], "UPDATE days SET day = EXTRACT(MONTH FROM date);"),
    (&[MYSQL, POSTGRES], "UPDATE days SET date = 'x' WHERE SUBSTRING(day FROM 1 FOR 1) = 'd';"),
    (&[MYSQL, POSTGRES], "UPDATE days SET date = TRIM(LEADING 'd' FROM day);"),
    (&[POSTGRES, SQLITE], "UPDATE days SET date = 'x' WHERE date IS DISTINCT FROM day;"),
    (&[MYSQL], "INSERT INTO kept (note) SELECT DATE_ADD(start, INTERVAL hour HOUR) FROM shifts;"),
    (&[MYSQL], "INSERT INTO kept (note) SELECT DATE_ADD(s.start, INTERVAL s.hour HOUR) FROM shifts s;"),
    (&[MYSQL], "INSERT INTO kept (note) SELECT start + INTERVAL hour * 2 DAY FROM shifts;"),
    (&[MYSQL], "INSERT INTO kept (note) SELECT start + INTERVAL 2 * hour MINUTE FROM shifts;"),
    (&[MYSQL], "INSERT INTO kept (note) SELECT DATE_ADD(start, INTERVAL hour HOUR_MINUTE) FROM shifts;"),
    (&[MYSQL], "UPDATE shifts SET start = start + INTERVAL '5' MINUTE WHERE hour = '9';"),
    (&[MYSQL], "UPDATE shifts SET start = start + INTERVAL '5' HOUR WHERE id = 1;"),
    (&[MYSQL], "UPDATE shifts SET start = INTERVAL '5' HOUR + start;"),
    (&[POSTGRES], "INSERT INTO kept (note) SELECT start::date + INTERVAL '1 hour' * hour::int FROM shifts;"),
    (&[POSTGRES], "INSERT INTO kept (note) SELECT start::date + INTERVAL '1' HOUR * s.hour::int FROM shifts s;"),
    (&[POSTGRES], "UPDATE shifts SET start = '2026-01-02'::date + INTERVAL '3 hours' WHERE hour = '9';"),
    (&[POSTGRES], "UPDATE shifts SET start = '2026-01-02'::date + INTERVAL '5' HOUR WHERE id = 1;"),
    (&[POSTGRES], "UPDATE shifts SET start = '2026-01-02'::date + INTERVAL '1 5' DAY TO HOUR;"),
    (&[POSTGRES], "EXECUTE 'UPDATE shifts SET start = ''2026-01-02''::date + INTERVAL ''5'' HOUR WHERE id = 1';"),
    (&[POSTGRES], "EXECUTE 'UPDATE shifts SET start = ''2026-01-02''::date + INTERVAL ''3 hours'' WHERE hour = ''9''';"),
    (&[SQLITE], "INSERT OR REPLACE INTO buyers (id, note) VALUES (NEW.id, NEW.status);"),
    (&[SQLITE], "INSERT INTO kept ([note]) SELECT [note] FROM [log];"),
    (&[SQLITE], "INSERT INTO kept (note) SELECT \"log\".\"note\" FROM \"log\";"),
];

/// The changes that are refused though this trigger writes the same: (a part of its statements, the change, why)
const CAREFUL: &[(&str, &str, &str)] = &[
    (
        "note IN (SELECT status FROM log)",
        "COLUMN",
        "which of the two tables has the column is not told by the text",
    ),
    (
        "SELECT * INTO a, b",
        "DROP COLUMN",
        "a column after the ones the variables take is not told apart",
    ),
    (
        "jsonb_populate_record",
        " COLUMN ",
        "the row of the type is not told from the one it is written into",
    ),
];

/// MariaDB 10 itself ends with a signal 11 when this one runs again after a change of a table it reads (10.11, in CI)
const STOPS_MARIADB_10: &str = "note IN (SELECT status FROM log)";

struct Change {
    table: &'static str,
    change: SchemaChange,
    sql: String,
}

const NEW_TABLE: &str = "renamed";
const NEW_COLUMN: &str = "renamed_column";

/// Every change of every table but the one the trigger is of, which stays a table with its name
fn changes() -> Vec<Change> {
    let definition = |name: &str| ColumnDefinition {
        name: name.to_string(),
        type_name: "varchar(40)".to_string(),
        is_nullable: true,
        default: ColumnDefault::None,
        is_auto: false,
        on_update: String::new(),
        comment: String::new(),
        charset: String::new(),
        collation: String::new(),
    };
    let mut found = Vec::new();
    for (table, columns, _) in TABLES {
        let mut add = |change: SchemaChange, sql: String| found.push(Change { table, change, sql });
        add(
            SchemaChange::AddColumn {
                column: definition("extra"),
                after: None,
            },
            format!("ALTER TABLE {table} ADD COLUMN extra varchar(40)"),
        );
        for column in columns.iter().filter(|name| **name != "id") {
            add(
                SchemaChange::DropColumn {
                    name: column.to_string(),
                },
                format!("ALTER TABLE {table} DROP COLUMN {column}"),
            );
            add(
                SchemaChange::ChangeColumn {
                    name: column.to_string(),
                    column: definition(NEW_COLUMN),
                },
                format!("ALTER TABLE {table} RENAME COLUMN {column} TO {NEW_COLUMN}"),
            );
        }
        if *table == "orders" {
            continue;
        }
        add(
            SchemaChange::RenameTable {
                new_name: NEW_TABLE.to_string(),
            },
            format!("ALTER TABLE {table} RENAME TO {NEW_TABLE}"),
        );
        add(SchemaChange::DropTable, format!("DROP TABLE {table}"));
    }
    found
}

/// The names after the change. None: the thing is gone
fn new_names(change: Option<&Change>, table: &str, column: &str) -> Option<(String, String)> {
    let same = (table.to_string(), column.to_string());
    let Some(change) = change.filter(|change| change.table == table) else {
        return Some(same);
    };
    match &change.change {
        SchemaChange::DropTable => None,
        SchemaChange::RenameTable { new_name } => Some((new_name.clone(), same.1)),
        SchemaChange::DropColumn { name } if name == column => None,
        SchemaChange::ChangeColumn { name, column: new } if name == column => {
            Some((same.0, new.name.clone()))
        }
        _ => Some(same),
    }
}

async fn open(kind: &str) -> Box<dyn Driver> {
    let (variable, server, user, database) = match kind {
        MYSQL => ("OZDEN_DB_TEST_MYSQL", "127.0.0.1:3307", "root", ""),
        _ => (
            "OZDEN_DB_TEST_POSTGRES",
            "127.0.0.1:5433",
            "postgres",
            "ozden_test",
        ),
    };
    let server = std::env::var(variable).unwrap_or_else(|_| server.to_string());
    let (host, port) = server.split_once(':').expect("host:port");
    let mut settings = ConnectionSettings {
        kind: kind.to_string(),
        host: host.to_string(),
        port: port.parse().expect("a port number"),
        user: user.to_string(),
        file: String::new(),
        database: database.to_string(),
        use_tls: false,
        ssh: None,
        read_only: false,
    };
    if kind == SQLITE {
        let file = std::env::temp_dir().join("ozden-db-judge.sqlite");
        let _ = std::fs::remove_file(&file);
        settings.file = file.to_string_lossy().to_string();
        create_sqlite_file(&settings.file).expect("a new file");
    }
    match connect(&settings, &Secrets::default(), &SshTrust::default()).await {
        Ok(driver) => driver,
        Err(error) => panic!(
            "The test server of {kind} does not answer ({error}). Start it: ./tools/test-{kind}.sh start"
        ),
    }
}

/// What the tables hold after a new order, by the first names of their columns; the order is taken back
type Written = BTreeMap<String, Vec<String>>;

async fn fire(
    driver: &dyn Driver,
    place: &str,
    change: Option<&Change>,
) -> Result<Written, String> {
    let given = [
        ("id", "7"),
        ("status", "'os'"),
        ("note", "'on'"),
        ("amount", "'oa'"),
    ];
    let cells: Vec<(String, &str)> = given
        .iter()
        .filter_map(|(column, value)| Some((new_names(change, "orders", column)?.1, *value)))
        .collect();
    let names: Vec<&str> = cells.iter().map(|cell| cell.0.as_str()).collect();
    let values: Vec<&str> = cells.iter().map(|cell| cell.1).collect();
    let mut asked = Vec::new();
    let mut sql = format!(
        "BEGIN; INSERT INTO orders ({}) VALUES ({});",
        names.join(", "),
        values.join(", ")
    );
    for (table, columns, _) in TABLES {
        for column in *columns {
            if let Some((new_table, new_column)) = new_names(change, table, column) {
                sql.push_str(&format!("SELECT {new_column} FROM {new_table} ORDER BY 1;"));
                asked.push(format!("{table}.{column}"));
            }
        }
    }
    sql.push_str("ROLLBACK");
    let run = driver.run_query(place, &sql, true).await?;
    if let Some(error) = run.error {
        return Err(error);
    }
    let results = run.results.iter().filter(|result| result.has_rows);
    let rows = results.map(|result| {
        result.rows.iter().map(|row| match &row[0] {
            CellValue::Text(text) => text.clone(),
            _ => "NULL".to_string(),
        })
    });
    Ok(asked.into_iter().zip(rows.map(Iterator::collect)).collect())
}

/// Err: the server does not take the trigger
async fn make(driver: &dyn Driver, kind: &str, place: &str, body: &str) -> Result<(), String> {
    let clear = match kind {
        MYSQL => format!("DROP DATABASE IF EXISTS {place}; CREATE DATABASE {place};"),
        POSTGRES => format!("DROP SCHEMA IF EXISTS {place} CASCADE; CREATE SCHEMA {place};"),
        _ => format!(
            "DROP TRIGGER IF EXISTS noted; {}",
            TABLES
                .iter()
                .map(|(table, ..)| *table)
                .chain([NEW_TABLE])
                .map(|table| format!("DROP TABLE IF EXISTS {table};"))
                .collect::<String>()
        ),
    };
    let database = if kind == SQLITE { place } else { "" };
    let run = driver.run_query(database, &clear, true).await.unwrap();
    assert_eq!(run.error, None, "{clear}");
    let mut sql = String::new();
    for (table, columns, row) in TABLES {
        let columns: Vec<String> = columns
            .iter()
            .map(|column| match (*column, *table) {
                ("id", "orders" | "buyers") => "id int PRIMARY KEY".to_string(),
                ("id", _) => "id int".to_string(),
                _ => format!("{column} varchar(40)"),
            })
            .collect();
        sql.push_str(&format!("CREATE TABLE {table} ({});", columns.join(", ")));
        if !row.is_empty() {
            sql.push_str(&format!("INSERT INTO {table} VALUES ({row});"));
        }
    }
    let run = driver.run_query(place, &sql, true).await.unwrap();
    assert_eq!(run.error, None, "{sql}");
    let triggers = match kind {
        POSTGRES => {
            let body = match body.starts_with("DECLARE") {
                // (the block of the function has the variables)
                true => body.replace(" END;", " RETURN NEW; END;"),
                false => format!("BEGIN {body} RETURN NEW; END;"),
            };
            format!(
                "CREATE FUNCTION note_it() RETURNS trigger LANGUAGE plpgsql AS $f$ {body} $f$; \
                 CREATE TRIGGER noted AFTER INSERT ON orders FOR EACH ROW EXECUTE FUNCTION note_it();"
            )
        }
        MYSQL => format!(
            "DELIMITER //\nCREATE TRIGGER noted AFTER INSERT ON orders FOR EACH ROW BEGIN {body} END//\nDELIMITER ;"
        ),
        _ => format!("CREATE TRIGGER noted AFTER INSERT ON orders BEGIN {body} END;"),
    };
    let run = driver.run_query(place, &triggers, true).await.unwrap();
    run.error.map_or(Ok(()), Err)
}

fn is_mariadb_10(driver: &dyn Driver) -> bool {
    let version = driver.server_version();
    version.starts_with("10.") && version.contains("MariaDB")
}

/// What is wrong with the answer of the app to this change ("": nothing)
async fn judge(driver: &dyn Driver, place: &str, body: &str, change: &Change) -> String {
    let before = fire(driver, place, None).await;
    let before = before.unwrap_or_else(|error| panic!("{body}: {error}"));
    let answer = driver
        .change_schema(place, change.table, &change.change)
        .await;
    if answer.is_err() {
        let made = driver.run_query(place, &change.sql, true).await.unwrap();
        if made.error.is_some() {
            // (the server refuses it too)
            return String::new();
        }
    }
    let is_same = |after: &Result<Written, String>| {
        after.as_ref().is_ok_and(|after| {
            after
                .iter()
                .all(|(column, rows)| before.get(column) == Some(rows))
        })
    };
    let mut after = fire(driver, place, Some(change)).await;
    // WHY: there a trigger that ran goes on with the columns its tables had, until the server reads them again
    if answer.is_err() && is_same(&after) && is_mariadb_10(driver) {
        driver.run_query(place, "FLUSH TABLES", true).await.unwrap();
        after = fire(driver, place, Some(change)).await;
    }
    let goes_on = is_same(&after);
    let is_careful = CAREFUL
        .iter()
        .any(|(words, sql, _)| body.contains(words) && change.sql.contains(sql));
    match (answer, goes_on) {
        (Ok(()), false) => format!(
            "LOST: {} | {body}\n    {after:?}\n    was {before:?}",
            change.sql
        ),
        (Err(error), true) if !is_careful => {
            format!("REFUSED FOR NOTHING: {} | {body}\n    {error}", change.sql)
        }
        _ => String::new(),
    }
}

/// Is it a trigger the server takes, which works before any change?
async fn try_body(driver: &dyn Driver, kind: &str, place: &str, body: &str) -> Result<(), String> {
    make(driver, kind, place, body).await?;
    fire(driver, place, None).await.map(|_| ())
}

async fn check(kind: &str) {
    let place = match kind {
        SQLITE => "main",
        _ => "ozden_safety_judge",
    };
    let driver = open(kind).await;
    let words = std::env::var("OZDEN_DB_JUDGE").unwrap_or_default();
    let mut faults = Vec::new();
    let (mut count, mut left_out) = (0, 0);
    let file = std::env::var("OZDEN_DB_JUDGE_FILE").ok();
    let of_file = file.map(|file| std::fs::read_to_string(file).expect("the file of the triggers"));
    let bodies: Vec<&str> = match &of_file {
        Some(text) => text.lines().collect(),
        None => {
            let of_kind = BODIES.iter().filter(|(kinds, _)| kinds.contains(&kind));
            of_kind.map(|(_, body)| *body).collect()
        }
    };
    for body in bodies {
        let stops_server = is_mariadb_10(driver.as_ref()) && body.contains(STOPS_MARIADB_10);
        if !body.contains(&words) || stops_server {
            continue;
        }
        if let Err(error) = try_body(driver.as_ref(), kind, place, body).await {
            assert!(of_file.is_some(), "{body}: {error}");
            left_out += 1;
            continue;
        }
        for change in changes() {
            make(driver.as_ref(), kind, place, body).await.unwrap();
            let fault = judge(driver.as_ref(), place, body, &change).await;
            count += 1;
            if !fault.is_empty() {
                faults.push(fault);
            }
        }
    }
    driver.close().await;
    println!("{kind}: {count} changes judged, {left_out} triggers left out");
    assert!(
        faults.is_empty(),
        "{} wrong answers of {count}\n{}",
        faults.len(),
        faults.join("\n")
    );
}

#[tokio::test]
async fn mysql_is_the_judge_of_a_change_under_a_trigger() {
    check(MYSQL).await;
}

#[tokio::test]
async fn postgresql_is_the_judge_of_a_change_under_a_trigger() {
    check(POSTGRES).await;
}

#[tokio::test]
async fn sqlite_is_the_judge_of_a_change_under_a_trigger() {
    check(SQLITE).await;
}
