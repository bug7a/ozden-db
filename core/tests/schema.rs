// Bismillah
//
// schema.rs - Ozden DB v0.3
// THE CHANGES OF THE STRUCTURE on the test server of the project, in tables of their own (ozden_safety): a table made,
// its columns and indexes added, changed and dropped, renamed, dropped. The first test is the one that keeps the data
// safe: a column written again as the dialog reads it changes nothing, on every column of the sample tables and on a
// table of hard columns (a collation of its own, a quote and a backslash in a default and in a comment...).
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

mod common;

use common::{n_of, open, run_safely, safety_table, SAFETY_DATABASE};
use ozden_db_core::{CellValue, ColumnDefault, ColumnDefinition, Driver, SchemaChange};
use std::time::Duration;

const SAMPLE_TABLES: &[&str] = &[
    "customers",
    "products",
    "orders",
    "order_items",
    "log_lines",
    "odd `name",
];

/// A table with the columns that are hard to write again exactly
const HARD_TABLE: &str = "CREATE TABLE `hard columns` (
    id INT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY,
    code VARCHAR(20) CHARACTER SET utf8mb4 COLLATE utf8mb4_bin NOT NULL DEFAULT 'it''s a \\\\ b',
    latin TEXT CHARACTER SET latin1 COLLATE latin1_swedish_ci NULL COMMENT 'a ''quote'' and a \\\\',
    size ENUM('small', 'it''s big', 'x,y') NOT NULL DEFAULT 'small',
    tags SET('a', 'b') NULL,
    changed_at DATETIME(3) NULL DEFAULT CURRENT_TIMESTAMP(3) ON UPDATE CURRENT_TIMESTAMP(3),
    stamp TIMESTAMP NULL DEFAULT NULL,
    price DECIMAL(12, 2) UNSIGNED NOT NULL DEFAULT 0.50,
    ratio DOUBLE NULL,
    born YEAR NULL,
    clock TIME(2) NOT NULL DEFAULT '12:00:00.00',
    flag TINYINT(1) NOT NULL DEFAULT 1,
    note JSON NULL,
    ascii_code CHAR(3) CHARACTER SET ascii COLLATE ascii_bin NOT NULL DEFAULT ''
)";

fn is_mariadb(driver: &dyn Driver) -> bool {
    driver.server_version().to_lowercase().contains("mariadb")
}

async fn create_sql(driver: &dyn Driver, table: &str) -> String {
    driver
        .table_structure(SAFETY_DATABASE, table)
        .await
        .unwrap()
        .create_sql
}

/// Writes every column of a table again as the dialog reads it; the table must stay exactly as it was
async fn change_nothing(driver: &dyn Driver, table: &str) -> usize {
    let before = create_sql(driver, table).await;
    let structure = driver
        .table_structure(SAFETY_DATABASE, table)
        .await
        .unwrap();
    let mut written = 0;
    for column in structure.columns {
        let Some(definition) = column.definition else {
            // WHY on MariaDB: a default with a backslash is locked there on purpose (default_of of mysql_schema.rs)
            let default_value = column.default_value.as_deref().unwrap_or("");
            if is_mariadb(driver) && default_value.contains('\\') {
                continue;
            }
            panic!(
                "{table}.{} is locked: {}",
                column.name, column.locked_reason
            );
        };
        let change = SchemaChange::ChangeColumn {
            name: column.name.clone(),
            column: definition,
        };
        let result = driver.change_schema(SAFETY_DATABASE, table, &change).await;
        assert_eq!(result, Ok(()), "{table}.{}", column.name);
        assert_eq!(
            create_sql(driver, table).await,
            before,
            "{table}.{} was changed by writing it again",
            column.name
        );
        written += 1;
    }
    written
}

#[tokio::test]
async fn a_column_written_again_changes_nothing() {
    let driver = open().await;
    safety_table(driver.as_ref(), "same_columns", "InnoDB").await;
    for table in SAMPLE_TABLES {
        let copy = format!("copy of {table}");
        let sql = format!(
            "DROP TABLE IF EXISTS `{}`; CREATE TABLE `{}` LIKE shop.`{}`",
            copy.replace('`', "``"),
            copy.replace('`', "``"),
            table.replace('`', "``")
        );
        let made = run_safely(driver.as_ref(), &sql).await;
        assert_eq!(made.error, None, "{table}");
        assert!(change_nothing(driver.as_ref(), &copy).await > 0, "{table}");
        let dropped = run_safely(
            driver.as_ref(),
            &format!("DROP TABLE `{}`", copy.replace('`', "``")),
        )
        .await;
        assert_eq!(dropped.error, None);
    }
    let sql = format!("DROP TABLE IF EXISTS `hard columns`; {HARD_TABLE}");
    let made = run_safely(driver.as_ref(), &sql).await;
    assert_eq!(made.error, None, "the hard table");
    let written = if is_mariadb(driver.as_ref()) { 13 } else { 14 };
    assert_eq!(
        change_nothing(driver.as_ref(), "hard columns").await,
        written
    );
    run_safely(
        driver.as_ref(),
        "DROP TABLE `hard columns`; DROP TABLE same_columns",
    )
    .await;
    driver.close().await;
}

/// MariaDB keeps the CHECK of a column on the column (MODIFY COLUMN without it would drop it): such a column is locked.
/// Its JSON is a LONGTEXT with CHECK (json_valid(...)): read as json (a_column_written_again_changes_nothing writes the
/// JSON of customers again).
#[tokio::test]
async fn a_column_with_a_check_of_its_own_is_locked_on_mariadb() {
    let driver = open().await;
    if !is_mariadb(driver.as_ref()) {
        driver.close().await;
        return;
    }
    safety_table(driver.as_ref(), "checked_columns", "InnoDB").await;
    let made = run_safely(
        driver.as_ref(),
        "ALTER TABLE checked_columns ADD amount INT NOT NULL DEFAULT 1 CHECK (amount > 0), ADD data JSON NULL",
    )
    .await;
    assert_eq!(made.error, None);
    let structure = driver
        .table_structure(SAFETY_DATABASE, "checked_columns")
        .await
        .unwrap();
    let amount = &structure.columns[2];
    assert!(amount.definition.is_none(), "amount is not locked");
    assert!(
        amount.locked_reason.contains("CHECK"),
        "{}",
        amount.locked_reason
    );
    assert_eq!(structure.columns[3].type_name, "json");
    let info = driver
        .table_info(SAFETY_DATABASE, "checked_columns")
        .await
        .unwrap();
    assert_eq!(info.columns[3].kind, "json");
    run_safely(driver.as_ref(), "DROP TABLE checked_columns").await;
    driver.close().await;
}

fn column(name: &str, type_name: &str) -> ColumnDefinition {
    ColumnDefinition {
        name: name.to_string(),
        type_name: type_name.to_string(),
        is_nullable: true,
        default: ColumnDefault::Null,
        is_auto: false,
        on_update: String::new(),
        comment: String::new(),
        charset: String::new(),
        collation: String::new(),
    }
}

async fn names_of_columns(driver: &dyn Driver, table: &str) -> Vec<String> {
    let structure = driver
        .table_structure(SAFETY_DATABASE, table)
        .await
        .unwrap();
    structure
        .columns
        .into_iter()
        .map(|column| column.name)
        .collect()
}

#[tokio::test]
async fn a_table_is_made_changed_and_dropped() {
    let opened = open().await;
    let driver = opened.as_ref();
    // WHY safety_table: it makes the database of the tests when it is not there yet
    safety_table(driver, "steps_holder", "InnoDB").await;
    run_safely(driver, "DROP TABLE IF EXISTS steps, `steps renamed`").await;
    let change = |change: SchemaChange| async move {
        driver
            .change_schema(SAFETY_DATABASE, "steps", &change)
            .await
    };

    let create = SchemaChange::CreateTable {
        columns: Vec::new(),
    };
    assert_eq!(
        driver.schema_sql(SAFETY_DATABASE, "steps", &create).await,
        Ok("CREATE TABLE `ozden_safety`.`steps` (`id` INT UNSIGNED NOT NULL AUTO_INCREMENT, PRIMARY KEY (`id`))".to_string())
    );
    change(create).await.unwrap();
    let info = driver.table_info(SAFETY_DATABASE, "steps").await.unwrap();
    assert_eq!(info.key, vec!["id"]);
    assert!(info.can_edit);

    let mut title = column("title", "varchar(40)");
    title.is_nullable = false;
    title.default = ColumnDefault::Text("none".to_string());
    change(SchemaChange::AddColumn {
        column: title,
        after: None,
    })
    .await
    .unwrap();
    change(SchemaChange::AddColumn {
        column: column("first", "int"),
        after: Some(String::new()),
    })
    .await
    .unwrap();
    change(SchemaChange::AddColumn {
        column: column("middle", "int"),
        after: Some("id".to_string()),
    })
    .await
    .unwrap();
    assert_eq!(
        names_of_columns(driver, "steps").await,
        vec!["first", "id", "middle", "title"]
    );
    run_safely(driver, "INSERT INTO steps (first) VALUES (5), (6)").await;
    assert_eq!(
        run_safely(driver, "SELECT COUNT(*) FROM steps WHERE title = 'none'")
            .await
            .results[0]
            .rows[0][0],
        CellValue::Text("2".to_string())
    );

    let mut renamed = column("rank", "bigint unsigned");
    renamed.default = ColumnDefault::Null;
    change(SchemaChange::ChangeColumn {
        name: "first".to_string(),
        column: renamed,
    })
    .await
    .unwrap();
    assert_eq!(
        run_safely(driver, "SELECT SUM(`rank`) FROM steps")
            .await
            .results[0]
            .rows[0][0],
        CellValue::Text("11".to_string()),
        "a renamed column keeps its values"
    );

    change(SchemaChange::AddIndex {
        name: "by_title".to_string(),
        columns: vec!["title(10)".to_string(), "rank".to_string()],
        is_unique: true,
    })
    .await
    .unwrap();
    let structure = driver
        .table_structure(SAFETY_DATABASE, "steps")
        .await
        .unwrap();
    assert_eq!(structure.indexes.len(), 2);
    assert_eq!(structure.indexes[0].name, "PRIMARY");
    assert_eq!(structure.indexes[1].columns, vec!["title(10)", "rank"]);
    assert!(structure.indexes[1].is_unique);
    assert!(change(SchemaChange::DropIndex {
        name: "PRIMARY".to_string()
    })
    .await
    .is_err());
    change(SchemaChange::DropIndex {
        name: "by_title".to_string(),
    })
    .await
    .unwrap();
    change(SchemaChange::DropColumn {
        name: "middle".to_string(),
    })
    .await
    .unwrap();
    assert_eq!(
        names_of_columns(driver, "steps").await,
        vec!["rank", "id", "title"]
    );

    change(SchemaChange::RenameTable {
        new_name: "steps renamed".to_string(),
    })
    .await
    .unwrap();
    assert!(driver.table_info(SAFETY_DATABASE, "steps").await.is_err());
    driver
        .change_schema(SAFETY_DATABASE, "steps renamed", &SchemaChange::DropTable)
        .await
        .unwrap();
    assert!(driver
        .table_info(SAFETY_DATABASE, "steps renamed")
        .await
        .is_err());
    run_safely(driver, "DROP TABLE steps_holder").await;
    opened.close().await;
}

/// A trigger of another table, in another database too, writes into a column: its drop stops every new row of that table.
/// A name that is only the one of the row of the trigger (NEW.name) says nothing of the table it writes into
#[tokio::test]
async fn a_column_a_trigger_of_another_table_writes_is_not_dropped() {
    let driver = open().await;
    let driver = driver.as_ref();
    let made = format!(
        "DROP DATABASE IF EXISTS ozden_safety_uses; CREATE DATABASE ozden_safety_uses; \
         DROP TABLE IF EXISTS used_clients, used_audit; \
         CREATE TABLE used_clients (id INT PRIMARY KEY, name VARCHAR(20)); \
         CREATE TABLE used_audit (customer VARCHAR(20), name VARCHAR(20), noted INT); \
         CREATE TRIGGER used_by_name AFTER INSERT ON used_clients FOR EACH ROW \
             INSERT INTO used_audit (customer) VALUES (IF(NEW.id = 0, 'it''s new', NEW.name)); \
         CREATE TABLE ozden_safety_uses.sales (id INT PRIMARY KEY, name VARCHAR(20)); \
         CREATE TRIGGER ozden_safety_uses.used_from_afar AFTER INSERT ON ozden_safety_uses.sales FOR EACH ROW \
             INSERT INTO {SAFETY_DATABASE}.used_audit (noted) VALUES (NEW.id); \
         INSERT INTO used_clients VALUES (1, 'Ada')"
    );
    assert_eq!(run_safely(driver, &made).await.error, None);
    let drop = async |table: &str, name: &str| {
        let change = SchemaChange::DropColumn {
            name: name.to_string(),
        };
        driver.change_schema(SAFETY_DATABASE, table, &change).await
    };
    for (table, column, user) in [
        ("used_audit", "customer", "used_by_name"),
        ("used_audit", "noted", "used_from_afar"),
        ("used_clients", "name", "used_by_name"),
    ] {
        let error = drop(table, column).await.unwrap_err();
        assert!(error.contains(user), "{table}.{column}: {error}");
    }
    assert_eq!(drop("used_audit", "name").await, Ok(()));
    // (it writes whole rows: one column more stops it too, a new name does not)
    let whole = "CREATE TRIGGER used_whole AFTER DELETE ON used_clients FOR EACH ROW INSERT INTO used_audit VALUES (OLD.name, 1)";
    assert_eq!(run_safely(driver, whole).await.error, None);
    let more = SchemaChange::AddColumn {
        column: column("more", "int"),
        after: None,
    };
    let added = driver.change_schema(SAFETY_DATABASE, "used_audit", &more);
    let error = added.await.unwrap_err();
    assert!(
        error.contains("used_whole") && !error.contains("used_by_name"),
        "{error}"
    );
    let read = "INSERT INTO used_clients VALUES (2, 'Ela'); INSERT INTO ozden_safety_uses.sales VALUES (1, 'b')";
    assert_eq!(run_safely(driver, read).await.error, None);
    let gone = "DROP DATABASE ozden_safety_uses; DROP TABLE used_clients, used_audit";
    run_safely(driver, gone).await;
}

/// What a trigger of one table does with the whole rows of another, or with a column that only has the same name: the next
/// new row says whether the change was right
#[tokio::test]
async fn a_new_row_goes_where_it_went_before_the_change() {
    let driver = open().await;
    let driver = driver.as_ref();
    let tables = "used_rows, used_kept, used_buyers, used_journal";
    let drop = |name: &str| SchemaChange::DropColumn {
        name: name.to_string(),
    };
    let more = || SchemaChange::AddColumn {
        column: column("more", "int"),
        after: None,
    };
    let by_alias = "INSERT INTO used_journal (sale, note) SELECT NEW.id, b.name FROM used_buyers b";
    let whole = "INSERT used_kept VALUES (NEW.id, NEW.note)";
    let copied = "INSERT INTO used_kept SELECT id, name FROM used_buyers";
    let all = "REPLACE used_kept SELECT * FROM used_buyers";
    for (does, table, change, is_refused) in [
        (whole, "used_kept", more(), true),
        (whole, "used_kept", drop("note"), true),
        (whole, "used_rows", more(), false),
        (all, "used_buyers", more(), true),
        (all, "used_buyers", drop("name"), true),
        (copied, "used_buyers", more(), false),
        (by_alias, "used_journal", drop("name"), false),
        (by_alias, "used_buyers", drop("name"), true),
        (by_alias, "used_journal", drop("note"), true),
        (by_alias, "used_journal", SchemaChange::DropTable, true),
        (by_alias, "used_kept", SchemaChange::DropTable, false),
        // (its trigger goes with it)
        (by_alias, "used_rows", SchemaChange::DropTable, false),
    ] {
        let made = format!(
            "DROP TABLE IF EXISTS {tables}; \
             CREATE TABLE used_rows (id INT PRIMARY KEY, note VARCHAR(20)); CREATE TABLE used_kept (id INT, note VARCHAR(20)); \
             CREATE TABLE used_buyers (id INT, name VARCHAR(20)); INSERT INTO used_buyers VALUES (7, 'Ada'); \
             CREATE TABLE used_journal (sale INT, name VARCHAR(20), note VARCHAR(20)); \
             CREATE TRIGGER used_does AFTER INSERT ON used_rows FOR EACH ROW {does}"
        );
        assert_eq!(run_safely(driver, &made).await.error, None);
        let shown = driver.schema_sql(SAFETY_DATABASE, table, &change).await;
        let done = driver.change_schema(SAFETY_DATABASE, table, &change).await;
        assert_eq!(shown.is_err(), is_refused, "{does}, {table}: {shown:?}");
        assert_eq!(done.is_err(), is_refused, "{does}, {table}: {done:?}");
        if matches!(change, SchemaChange::DropTable) && table == "used_rows" {
            continue;
        }
        let added = "INSERT INTO used_rows (id, note) VALUES (1, 'a')";
        assert_eq!(
            run_safely(driver, added).await.error,
            None,
            "{does}, {table}"
        );
    }
    run_safely(driver, &format!("DROP TABLE IF EXISTS {tables}")).await;
}

/// The server gives the text of a trigger only when its table is free: a table that is held by others keeps a change of
/// another one waiting only when its trigger names that one, and only shortly
#[tokio::test]
async fn a_trigger_of_a_held_table_stops_no_other_change() {
    // WHY a database of its own: a CREATE DATABASE IF NOT EXISTS of another test waits for the tables of this one
    const HELD: &str = "ozden_safety_behind";
    let driver = open().await;
    let driver = driver.as_ref();
    let made = "DROP DATABASE IF EXISTS ozden_safety_behind; CREATE DATABASE ozden_safety_behind; USE ozden_safety_behind; \
                CREATE TABLE held_sales (id INT PRIMARY KEY); CREATE TABLE held_log (id INT, note INT); \
                CREATE TABLE held_catalog (id INT, code INT); \
                CREATE TRIGGER held_noted AFTER INSERT ON held_sales FOR EACH ROW INSERT INTO held_log (id) VALUES (NEW.id)";
    assert_eq!(run_safely(driver, made).await.error, None);
    let run_in = async |tab: &str, sql: &str| {
        let run = driver.run_in_session(tab, HELD, sql, false).await;
        run.unwrap()
    };
    let begun = run_in("held-1", "BEGIN; SELECT * FROM held_sales").await;
    assert_eq!(begun.error, None);
    // A change of the table waits for the transaction, and every new reader of the table waits behind it
    let waits = run_in("held-2", "ALTER TABLE held_sales ADD COLUMN more INT");
    let changes = async {
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        let started = std::time::Instant::now();
        let free = SchemaChange::DropColumn {
            name: "id".to_string(),
        };
        let shown = driver.schema_sql(HELD, "held_catalog", &free).await;
        let done = driver.change_schema(HELD, "held_catalog", &free).await;
        assert!(shown.is_ok() && done.is_ok(), "{shown:?} {done:?}");
        assert!(started.elapsed().as_secs() < 3, "{:?}", started.elapsed());
        let named = driver
            .schema_sql(HELD, "held_log", &free)
            .await
            .unwrap_err();
        // (MariaDB gives the text of a trigger without its table, so the answer is the whole one)
        let is_told = ["Another session uses it", "names it"]
            .iter()
            .any(|words| named.contains(words));
        assert!(named.contains("held_noted") && is_told, "{named}");
        assert!(started.elapsed().as_secs() < 12, "{:?}", started.elapsed());
        run_in("held-1", "ROLLBACK").await
    };
    let (altered, ended) = tokio::join!(waits, changes);
    assert_eq!((altered.error, ended.error), (None, None));
    driver.close_session("held-1").await;
    driver.close_session("held-2").await;
    run_safely(driver, "DROP DATABASE ozden_safety_behind").await;
}

/// MySQL leaves the views and the triggers that name a renamed or dropped column as they are: the view fails (or shows
/// another column that gets the name later), and no row can be added to a table with such a trigger
#[tokio::test]
async fn a_column_a_view_or_a_trigger_uses_keeps_its_name() {
    let driver = open().await;
    let driver = driver.as_ref();
    let made = "DROP VIEW IF EXISTS used_view, used_alias; DROP TABLE IF EXISTS used_log, used_tracks, used_sales, used_left; \
                CREATE TABLE used_tracks (id INT PRIMARY KEY, code VARCHAR(10), price INT, Seen INT, free INT, `left` INT); \
                CREATE TABLE used_log (what VARCHAR(10)); \
                CREATE TABLE used_sales (id INT PRIMARY KEY, free INT); \
                CREATE TRIGGER used_take AFTER INSERT ON used_sales FOR EACH ROW \
                    UPDATE used_tracks SET `left` = `left` - 1 WHERE id = NEW.id; \
                CREATE VIEW used_view AS SELECT code, 1 AS free FROM used_tracks; \
                CREATE VIEW used_alias AS SELECT t.Price * 2 AS twice FROM used_tracks t; \
                CREATE TRIGGER used_add AFTER INSERT ON used_tracks FOR EACH ROW \
                    INSERT INTO used_log VALUES (new . `seen`); \
                INSERT INTO used_tracks VALUES (1, 'a', 5, 6, 7, 8)";
    assert_eq!(run_safely(driver, made).await.error, None);
    let change_both = async |column: &str| {
        let renamed = SchemaChange::ChangeColumn {
            name: column.to_string(),
            column: ColumnDefinition {
                name: "other".to_string(),
                ..self::column(column, "int")
            },
        };
        let dropped = SchemaChange::DropColumn {
            name: column.to_string(),
        };
        let mut errors = Vec::new();
        for change in [renamed, dropped] {
            let shown = driver
                .schema_sql(SAFETY_DATABASE, "used_tracks", &change)
                .await;
            let done = driver
                .change_schema(SAFETY_DATABASE, "used_tracks", &change)
                .await;
            assert_eq!(shown.is_ok(), done.is_ok(), "{column}: {shown:?} {done:?}");
            errors.push(done.err().unwrap_or_default());
        }
        errors
    };
    for (column, user) in [
        ("code", "used_view"),
        ("price", "used_alias"),
        ("Seen", "used_add"),
        ("left", "used_take"),
    ] {
        for error in change_both(column).await {
            assert!(error.contains(user), "{column}: {error}");
        }
    }
    // A new type and the same name: nothing is lost
    let wider = SchemaChange::ChangeColumn {
        name: "price".to_string(),
        column: column("price", "bigint"),
    };
    let changed = driver
        .change_schema(SAFETY_DATABASE, "used_tracks", &wider)
        .await;
    assert_eq!(changed, Ok(()));
    // (only the name of a column of the view: nothing reads free)
    let renamed = SchemaChange::ChangeColumn {
        name: "free".to_string(),
        column: column("freed", "int"),
    };
    let changed = driver
        .change_schema(SAFETY_DATABASE, "used_tracks", &renamed)
        .await;
    assert_eq!(changed, Ok(()));
    let read = "SELECT code FROM used_view; SELECT twice FROM used_alias; \
                INSERT INTO used_tracks VALUES (2, 'b', 6, 7, 8, 9); \
                INSERT INTO used_sales VALUES (1, 1)";
    assert_eq!(run_safely(driver, read).await.error, None);
    // A new name of the table: its views and the trigger of another table would look for the old one
    let rename = async |table: &str, new_name: &str| {
        let change = SchemaChange::RenameTable {
            new_name: new_name.to_string(),
        };
        driver.change_schema(SAFETY_DATABASE, table, &change).await
    };
    let error = rename("used_tracks", "used_songs").await.unwrap_err();
    for user in ["used_view", "used_alias", "used_take"] {
        assert!(error.contains(user), "{user}: {error}");
    }
    assert!(!error.contains("used_add"), "{error}");
    assert_eq!(rename("used_sales", "used_left").await, Ok(()));
    let read = "SELECT code FROM used_view; INSERT INTO used_left VALUES (2, 1)";
    assert_eq!(run_safely(driver, read).await.error, None);
    let gone = "DROP VIEW used_view, used_alias; DROP TABLE used_log, used_tracks, used_left";
    run_safely(driver, gone).await;
}

#[tokio::test]
async fn a_change_that_would_cut_a_value_fails_and_keeps_it() {
    let driver = open().await;
    safety_table(driver.as_ref(), "cut_values", "InnoDB").await;
    let mut tiny = column("n", "tinyint");
    tiny.is_nullable = false;
    tiny.default = ColumnDefault::None;
    let change = SchemaChange::ChangeColumn {
        name: "n".to_string(),
        column: tiny,
    };
    run_safely(
        driver.as_ref(),
        "UPDATE cut_values SET n = 300 WHERE id = 2",
    )
    .await;
    let error = driver
        .change_schema(SAFETY_DATABASE, "cut_values", &change)
        .await
        .unwrap_err();
    assert!(error.starts_with("Error 1264 "), "{error}");
    assert_eq!(n_of(driver.as_ref(), "cut_values", 2).await, "300");
    run_safely(driver.as_ref(), "DROP TABLE cut_values").await;
    driver.close().await;
}

/// The value of the first row of a table of one column, as its text
async fn only_value(driver: &dyn Driver, table: &str) -> String {
    let run = run_safely(driver, &format!("SELECT v FROM `{table}`")).await;
    match &run.results[0].rows[0][0] {
        CellValue::Text(text) => text.clone(),
        other => panic!("v is {other:?}"),
    }
}

/// A table of one value (v of a type), and the change of its type
async fn change_type(
    driver: &dyn Driver,
    table: &str,
    (old, value, new): (&str, &str, &str),
) -> Result<(), String> {
    let made = run_safely(
        driver,
        &format!(
            "DROP TABLE IF EXISTS {table}; CREATE TABLE {table} (v {old} NULL); \
             INSERT INTO {table} VALUES ({value}), (NULL)"
        ),
    )
    .await;
    assert_eq!(made.error, None, "{old} {value}");
    let change = SchemaChange::ChangeColumn {
        name: "v".to_string(),
        column: column("v", new),
    };
    driver.change_schema(SAFETY_DATABASE, table, &change).await
}

/// MariaDB writes the time of now into each NULL of a TIMESTAMP that becomes NOT NULL, with no error: a column with a
/// NULL keeps it, with its type or with a new one
#[tokio::test]
async fn a_column_with_a_null_does_not_lose_it() {
    const TABLE: &str = "nulls_kept";
    let opened = open().await;
    let driver = opened.as_ref();
    safety_table(driver, TABLE, "InnoDB").await;
    for (old, new, value) in [
        ("TIMESTAMP", "timestamp", "'2026-01-02 03:04:05'"),
        ("TIMESTAMP", "datetime", "'2026-01-02 03:04:05'"),
        ("INT", "int", "7"),
        ("INT", "smallint", "7"),
        ("VARCHAR(20)", "varchar(20)", "'7'"),
    ] {
        let made = run_safely(
            driver,
            &format!(
                "DROP TABLE {TABLE}; CREATE TABLE {TABLE} (id INT PRIMARY KEY, v {old} NULL); \
                 INSERT INTO {TABLE} VALUES (1, {value}), (2, NULL)"
            ),
        )
        .await;
        assert_eq!(made.error, None, "{old}");
        let mut required = column("v", new);
        required.is_nullable = false;
        required.default = ColumnDefault::None;
        let change = SchemaChange::ChangeColumn {
            name: "v".to_string(),
            column: required,
        };
        let refused = driver.change_schema(SAFETY_DATABASE, TABLE, &change).await;
        assert!(
            refused
                .as_ref()
                .is_err_and(|error| error.contains("\"v\" is NULL in 1 row:")),
            "{old} {refused:?}"
        );
        let count = format!("SELECT COUNT(*) FROM {TABLE} WHERE v IS NULL");
        let left = run_safely(driver, &count).await;
        assert_eq!(left.results[0].rows[0][0], CellValue::Text("1".to_string()));
        run_safely(driver, &format!("DELETE FROM {TABLE} WHERE id = 2")).await;
        let changed = driver.change_schema(SAFETY_DATABASE, TABLE, &change).await;
        assert_eq!(changed, Ok(()), "{old}");
    }
    run_safely(driver, &format!("DROP TABLE {TABLE}")).await;
    driver.close().await;
}

/// A table another session works with: a change of a type waits a little, then says it (never for ever)
// WHY a database of its own: while the change waits, the server lets nobody make the one of the other tests
#[tokio::test]
async fn a_new_type_does_not_wait_for_ever() {
    const DATABASE: &str = "ozden_safety_held";
    let opened = open().await;
    let driver = opened.as_ref();
    let made = format!(
        "DROP DATABASE IF EXISTS {DATABASE}; CREATE DATABASE {DATABASE}; \
         CREATE TABLE {DATABASE}.held (id INT PRIMARY KEY, n INT); INSERT INTO {DATABASE}.held VALUES (1, 1)"
    );
    assert_eq!(run_safely(driver, &made).await.error, None);
    let held = "START TRANSACTION; SELECT * FROM held";
    let run = driver.run_in_session("a tab", DATABASE, held, false).await;
    assert_eq!(run.unwrap().error, None);
    for new in ["smallint", "bigint"] {
        let change = SchemaChange::ChangeColumn {
            name: "n".to_string(),
            column: column("n", new),
        };
        let waited = driver.change_schema(DATABASE, "held", &change);
        let changed = tokio::time::timeout(Duration::from_secs(30), waited).await;
        let refused = changed.expect("the change still waits").unwrap_err();
        assert!(refused.contains("Another session"), "{refused}");
    }
    driver.close_session("a tab").await;
    run_safely(driver, &format!("DROP DATABASE {DATABASE}")).await;
    driver.close().await;
}

/// A default its type would round is refused: the server keeps it rounded with no error (DECIMAL(8,3) DEFAULT 12.345
/// as DECIMAL(8,2) gives 12.35 to a new row), and nothing of the change is made
#[tokio::test]
async fn a_default_the_type_would_round_is_refused() {
    let opened = open().await;
    let driver = opened.as_ref();
    safety_table(driver, "rounded_default", "InnoDB").await;
    let made = run_safely(
        driver,
        "DROP TABLE rounded_default; \
         CREATE TABLE rounded_default (id INT PRIMARY KEY, amount DECIMAL(8,3) DEFAULT 12.345); \
         INSERT INTO rounded_default VALUES (1, 12.3)",
    )
    .await;
    assert_eq!(made.error, None);
    let structure = driver
        .table_structure(SAFETY_DATABASE, "rounded_default")
        .await
        .unwrap();
    let mut amount = structure.columns[1].definition.clone().unwrap();
    amount.type_name = "decimal(8,2)".to_string();
    let change = |column: &ColumnDefinition| SchemaChange::ChangeColumn {
        name: "amount".to_string(),
        column: column.clone(),
    };
    let error = driver
        .change_schema(SAFETY_DATABASE, "rounded_default", &change(&amount))
        .await
        .unwrap_err();
    assert!(
        error.contains("default") && error.contains("\"amount\" would not keep 12.345 as it is"),
        "{error}"
    );
    let type_and_default = format!(
        "SELECT CONCAT(COLUMN_TYPE, ' ', COLUMN_DEFAULT) FROM information_schema.COLUMNS \
         WHERE TABLE_SCHEMA = '{SAFETY_DATABASE}' AND TABLE_NAME = 'rounded_default' AND COLUMN_NAME = 'amount'"
    );
    let run = run_safely(driver, &type_and_default).await;
    assert_eq!(
        run.results[0].rows[0][0],
        CellValue::Text("decimal(8,3) 12.345".to_string())
    );
    amount.default = ColumnDefault::Text("12.340".to_string());
    driver
        .change_schema(SAFETY_DATABASE, "rounded_default", &change(&amount))
        .await
        .unwrap();
    let mut whole = column("whole", "int");
    whole.default = ColumnDefault::Text("1.5".to_string());
    let add = SchemaChange::AddColumn {
        column: whole,
        after: None,
    };
    let error = driver
        .schema_sql(SAFETY_DATABASE, "rounded_default", &add)
        .await
        .unwrap_err();
    assert!(error.contains("int keeps whole numbers"), "{error}");
    run_safely(driver, "DROP TABLE rounded_default").await;
    opened.close().await;
}

#[tokio::test]
async fn a_new_type_that_would_change_a_value_is_refused() {
    let opened = open().await;
    let driver = opened.as_ref();
    safety_table(driver, "lost_value", "InnoDB").await;
    // WHY these: the server changes each of them with no error, in a strict sql_mode too
    for (old, value, new) in [
        ("DECIMAL(8,3)", "12.345", "decimal(8,2)"),
        ("DECIMAL(8,3)", "12.345", "int"),
        ("DOUBLE", "0.1234567891", "float"),
        ("DOUBLE", "12.7", "int"),
        ("BIGINT", "9007199254740993", "double"),
        ("DATETIME(3)", "'2026-12-11 10:11:12.345'", "datetime"),
        ("DATETIME", "'2026-12-11 10:11:12'", "date"),
        ("VARCHAR(10)", "'0012'", "int"),
        ("VARCHAR(10)", "'a '", "char(10)"),
        ("VARCHAR(10)", "'ab  '", "varchar(2)"),
        ("ENUM('small','big')", "'big'", "int"),
        ("INT", "1", "enum('3','2','1')"),
    ] {
        let same = change_type(driver, "lost_value", (old, value, old)).await;
        assert_eq!(same, Ok(()), "{old} as it is");
        let before = only_value(driver, "lost_value").await;
        let result = change_type(driver, "lost_value", (old, value, new)).await;
        let after = only_value(driver, "lost_value").await;
        assert!(result.is_err(), "{old} {value} as {new} became {after}");
        assert_eq!(after, before, "{old} as {new}");
        let error = result.unwrap_err();
        assert!(error.contains("Nothing is changed"), "{error}");
    }
    run_safely(driver, "DROP TABLE lost_value").await;
    opened.close().await;
}

/// A text that becomes a JSON of MySQL keeps its numbers: one a DOUBLE would change is refused; a number a DOUBLE
/// keeps, and a long one in a text of the JSON, are taken. MariaDB keeps a JSON as its text: it takes both.
#[tokio::test]
async fn a_text_whose_number_a_json_would_change_is_refused() {
    let opened = open().await;
    let driver = opened.as_ref();
    safety_table(driver, "json_numbers", "InnoDB").await;
    let written = "{\"amount\": 123456789.123456789, \"s\": \"x\"}";
    let result = change_type(
        driver,
        "json_numbers",
        ("TEXT", &format!("'{written}'"), "json"),
    )
    .await;
    if is_mariadb(driver) {
        assert_eq!(result, Ok(()));
    } else {
        let error = result.unwrap_err();
        assert!(
            error.contains("Nothing is changed") && error.contains("123456789.123456789"),
            "{error}"
        );
    }
    assert_eq!(only_value(driver, "json_numbers").await, written);
    let kept = "'{\"pi\": 3.141592653589793, \"id\": 1234567890123456789, \"s\": \"123456789.123456789\"}'";
    let result = change_type(driver, "json_numbers", ("TEXT", kept, "json")).await;
    assert_eq!(result, Ok(()));
    // a long text in the JSON: the regular expression of the server would run out of its time (Error 3699)
    let long = |number: &str| {
        format!("CONCAT('{{\"note\": \"', REPEAT('a', 200000), '\", \"n\": {number}}}')")
    };
    let result = change_type(
        driver,
        "json_numbers",
        ("LONGTEXT", &long("3.141592653589793"), "json"),
    )
    .await;
    assert_eq!(result, Ok(()));
    let result = change_type(
        driver,
        "json_numbers",
        ("LONGTEXT", &long("123456789.123456789"), "json"),
    )
    .await;
    if is_mariadb(driver) {
        assert_eq!(result, Ok(()));
    } else {
        let error = result.unwrap_err();
        assert!(error.contains("Nothing is changed"), "{error}");
    }
    run_safely(driver, "DROP TABLE json_numbers").await;
    opened.close().await;
}

/// A text with a key written twice in one object does not become a JSON of MySQL, which keeps only one of its values
#[tokio::test]
async fn a_text_with_a_key_twice_does_not_become_a_json() {
    let opened = open().await;
    let driver = opened.as_ref();
    safety_table(driver, "json_keys", "InnoDB").await;
    for written in [
        r#"{"status":"pending","status":"shipped"}"#,
        r#"{"order":[{"lines":{"x":1,"x":2}}]}"#,
    ] {
        let change = ("TEXT", format!("'{written}'"), "json");
        let result = change_type(driver, "json_keys", (change.0, &change.1, change.2)).await;
        if is_mariadb(driver) {
            assert_eq!(result, Ok(()));
        } else {
            let error = result.unwrap_err();
            assert!(error.contains("Nothing is changed"), "{error}");
        }
        assert_eq!(only_value(driver, "json_keys").await, written);
    }
    run_safely(driver, "DROP TABLE json_keys").await;
    opened.close().await;
}

/// A column that becomes AUTO_INCREMENT keeps its values, a 0 too (ALTER TABLE would give the row the next number)
#[tokio::test]
async fn a_new_auto_increment_keeps_the_row_0() {
    let opened = open().await;
    let driver = opened.as_ref();
    safety_table(driver, "auto_zero", "InnoDB").await;
    let made = run_safely(
        driver,
        "DROP TABLE auto_zero; CREATE TABLE auto_zero (id INT NOT NULL PRIMARY KEY); \
         INSERT INTO auto_zero VALUES (0), (5)",
    )
    .await;
    assert_eq!(made.error, None);
    let mut id = column("id", "int");
    id.is_nullable = false;
    id.is_auto = true;
    id.default = ColumnDefault::None;
    let change = SchemaChange::ChangeColumn {
        name: "id".to_string(),
        column: id,
    };
    let changed = driver
        .change_schema(SAFETY_DATABASE, "auto_zero", &change)
        .await;
    assert_eq!(changed, Ok(()));
    let ids = run_safely(
        driver,
        "INSERT INTO auto_zero VALUES (NULL); SELECT GROUP_CONCAT(id ORDER BY id) FROM auto_zero",
    )
    .await;
    assert_eq!(
        ids.results.last().unwrap().rows[0][0],
        CellValue::Text("0,5,6".to_string())
    );
    run_safely(driver, "DROP TABLE auto_zero").await;
    opened.close().await;
}

#[tokio::test]
async fn a_new_type_that_keeps_every_value_is_taken() {
    let opened = open().await;
    let driver = opened.as_ref();
    safety_table(driver, "kept_value", "InnoDB").await;
    for (old, value, new, kept) in [
        ("DECIMAL(8,3)", "12.340", "decimal(8,2)", "12.34"),
        ("DECIMAL(8,3)", "12.000", "int", "12"),
        ("INT", "42", "varchar(20)", "42"),
        ("INT", "42", "bigint unsigned", "42"),
        ("VARCHAR(20)", "'12.5'", "decimal(8,2)", "12.50"),
        ("VARCHAR(20)", "'-7'", "int", "-7"),
        ("VARCHAR(20)", "'2026-12-11'", "date", "2026-12-11"),
        ("VARCHAR(20)", "'{\"a\":1}'", "json", "{\"a\": 1}"),
        ("VARCHAR(12000)", "'İzmir ✓'", "text", "İzmir ✓"),
        ("TEXT", "'İzmir ✓'", "varchar(10)", "İzmir ✓"),
        ("FLOAT", "0.1", "double", "0.10000000149011612"),
        (
            "DATETIME(3)",
            "'2026-12-11 10:11:12.000'",
            "datetime",
            "2026-12-11 10:11:12",
        ),
        ("ENUM('a','b')", "'b'", "enum('b','a','c')", "b"),
        ("ENUM('a','b')", "'b'", "varchar(5)", "b"),
        ("TINYINT", "1", "boolean", "1"),
    ] {
        let result = change_type(driver, "kept_value", (old, value, new)).await;
        assert_eq!(result, Ok(()), "{old} {value} as {new}");
        let after = only_value(driver, "kept_value").await;
        // WHY on MariaDB: its JSON is a text, kept letter by letter
        let is_text_json = new == "json" && is_mariadb(driver);
        let expected = if is_text_json { "{\"a\":1}" } else { kept };
        assert_eq!(after, expected, "{old} {value} as {new}");
    }
    run_safely(driver, "DROP TABLE kept_value").await;
    opened.close().await;
}

#[tokio::test]
async fn a_type_changes_in_a_table_with_foreign_keys() {
    let opened = open().await;
    let driver = opened.as_ref();
    run_safely(
        driver,
        "DROP TABLE IF EXISTS type_grandchild; DROP TABLE IF EXISTS type_child",
    )
    .await;
    safety_table(driver, "type_parent", "InnoDB").await;
    let made = run_safely(
        driver,
        "CREATE TABLE type_child (id INT PRIMARY KEY, parent_id INT, price DECIMAL(8,3), \
         CONSTRAINT type_child_parent FOREIGN KEY (parent_id) REFERENCES type_parent (id)); \
         CREATE TABLE type_grandchild (id INT PRIMARY KEY, child_id INT, \
         CONSTRAINT type_grandchild_child FOREIGN KEY (child_id) REFERENCES type_child (id)); \
         INSERT INTO type_child VALUES (1, 1, 1.250); INSERT INTO type_grandchild VALUES (1, 1)",
    )
    .await;
    assert_eq!(made.error, None);
    let change = |type_name: &str| SchemaChange::ChangeColumn {
        name: "price".to_string(),
        column: column("new price", type_name),
    };
    let refused = driver
        .change_schema(SAFETY_DATABASE, "type_child", &change("decimal(8,1)"))
        .await;
    assert!(refused.unwrap_err().contains("Ex: \"1.250\""));
    let changed = driver
        .change_schema(SAFETY_DATABASE, "type_child", &change("decimal(8,2)"))
        .await;
    assert_eq!(changed, Ok(()));
    assert_eq!(names_of_columns(driver, "type_child").await[2], "new price");
    // the connection goes back to the pool with no lock and no table of the check
    let left = run_safely(driver, "SELECT COUNT(*) FROM type_parent").await;
    assert_eq!(left.error, None);
    run_safely(
        driver,
        "DROP TABLE type_grandchild; DROP TABLE type_child; DROP TABLE type_parent",
    )
    .await;
    opened.close().await;
}
