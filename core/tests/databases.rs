// Bismillah
//
// databases.rs - Ozden DB v0.4
// A NEW DATABASE AND THE END OF ONE on the test server of MySQL, in databases of their own (ozden_safety_...): it is
// made, what is in it is counted, and it is dropped only when nothing outside it would break and it is not one the
// server or the connection needs. The schemas of PostgreSQL: postgres.rs. SQLite refuses both: sqlite.rs.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

mod common;

use common::{open, settings};
use ozden_db_core::{
    connect, ConnectionSettings, DatabaseChange, DatabaseContent, Driver, Secrets, SshTrust,
};
use std::time::{Duration, Instant};

async fn run(driver: &dyn Driver, sql: &str) {
    let run = driver.run_query("", sql, true).await.unwrap();
    assert_eq!(run.error, None, "{sql}");
}

async fn names_of(driver: &dyn Driver) -> Vec<String> {
    let nodes = driver.children(&[]).await.unwrap();
    nodes.into_iter().map(|node| node.name).collect()
}

#[tokio::test]
async fn a_database_is_made_counted_and_dropped() {
    const NAME: &str = "ozden_safety_new `one`";
    let driver = open().await;
    run(
        driver.as_ref(),
        "DROP DATABASE IF EXISTS `ozden_safety_new ``one```",
    )
    .await;

    driver
        .change_database(NAME, DatabaseChange::Create)
        .await
        .unwrap();
    assert!(names_of(driver.as_ref()).await.contains(&NAME.to_string()));
    let again = driver.change_database(NAME, DatabaseChange::Create).await;
    assert!(again.unwrap_err().contains("exists"));
    assert_eq!(
        driver.database_content(NAME).await.unwrap(),
        DatabaseContent::default()
    );

    run(
        driver.as_ref(),
        "USE `ozden_safety_new ``one```;
         CREATE TABLE parents (id INT PRIMARY KEY, name VARCHAR(20));
         CREATE TABLE children (id INT PRIMARY KEY, parent INT, FOREIGN KEY (parent) REFERENCES parents (id));
         INSERT INTO parents VALUES (1, 'İzmir'), (2, '😀');
         INSERT INTO children VALUES (1, 1), (2, 1), (3, 2);
         CREATE VIEW names AS SELECT name FROM parents;
         CREATE TRIGGER no_name BEFORE INSERT ON parents FOR EACH ROW SET NEW.name = IFNULL(NEW.name, '');
         CREATE PROCEDURE clean() DELETE FROM children;
         CREATE FUNCTION one() RETURNS INT DETERMINISTIC RETURN 1;
         CREATE EVENT nightly ON SCHEDULE EVERY 1 DAY DISABLE DO DELETE FROM children",
    )
    .await;
    let content = driver.database_content(NAME).await.unwrap();
    assert_eq!((content.tables, content.views, content.rows), (2, 1, 5));
    assert!(!content.has_more_rows);
    assert_eq!(
        content.others,
        ["1 trigger", "1 procedure", "1 function", "1 event"]
    );
    assert_eq!(content.locked_reason, "");

    driver
        .change_database(NAME, DatabaseChange::Drop)
        .await
        .unwrap();
    assert!(!names_of(driver.as_ref()).await.contains(&NAME.to_string()));
    driver.close().await;
}

#[tokio::test]
async fn a_database_something_needs_is_not_dropped() {
    let driver = open().await;
    run(
        driver.as_ref(),
        "DROP DATABASE IF EXISTS ozden_safety_user;
         DROP DATABASE IF EXISTS ozden_safety_used;
         CREATE DATABASE ozden_safety_used;
         CREATE TABLE ozden_safety_used.alone (id INT PRIMARY KEY);
         CREATE TABLE ozden_safety_used.parents (id INT PRIMARY KEY);
         INSERT INTO ozden_safety_used.alone VALUES (1);
         CREATE DATABASE ozden_safety_user;
         CREATE TABLE ozden_safety_user.children (id INT PRIMARY KEY, parent INT,
            CONSTRAINT to_parent FOREIGN KEY (parent) REFERENCES ozden_safety_used.parents (id))",
    )
    .await;

    // The databases of the server, however their names are written
    for name in [
        "mysql",
        "MySQL",
        "information_schema",
        "performance_schema",
        "sys",
    ] {
        let content = driver.database_content(name).await.unwrap();
        assert!(content.locked_reason.contains("server itself"), "{name}");
        let error = driver.change_database(name, DatabaseChange::Drop).await;
        assert!(error.unwrap_err().contains("server itself"), "{name}");
    }

    // A foreign key of another database: nothing is dropped, the tables before it neither
    let error = driver
        .change_database("ozden_safety_used", DatabaseChange::Drop)
        .await
        .unwrap_err();
    assert!(
        error.contains("ozden_safety_user.children (to_parent)"),
        "{error}"
    );
    let content = driver.database_content("ozden_safety_used").await.unwrap();
    assert_eq!((content.tables, content.locked_reason == error), (2, true));

    // The database the connection opens with
    let own = ConnectionSettings {
        database: "ozden_safety_user".to_string(),
        ..settings()
    };
    let owner = connect(&own, &Secrets::default(), &SshTrust::default())
        .await
        .unwrap();
    let error = owner
        .change_database("ozden_safety_user", DatabaseChange::Drop)
        .await;
    assert!(error.unwrap_err().contains("opens with ozden_safety_user"));
    owner.close().await;

    for name in ["ozden_safety_user", "ozden_safety_used"] {
        driver
            .change_database(name, DatabaseChange::Drop)
            .await
            .unwrap();
    }
    driver.close().await;
}

/// WHY: the wait of the server for a table in a transaction is a year, and every reader waits behind it
#[tokio::test]
async fn an_open_transaction_does_not_hold_the_drop_for_ever() {
    const NAME: &str = "ozden_safety_held";
    let driver = open().await;
    run(
        driver.as_ref(),
        "DROP DATABASE IF EXISTS ozden_safety_held; CREATE DATABASE ozden_safety_held;
         CREATE TABLE ozden_safety_held.t (id INT PRIMARY KEY)",
    )
    .await;
    let reads = driver
        .run_in_session("tab", NAME, "START TRANSACTION; SELECT * FROM t", false)
        .await
        .unwrap();
    assert!(reads.in_transaction);

    let started = Instant::now();
    let drop_table = ozden_db_core::SchemaChange::DropTable;
    let error = driver.change_schema(NAME, "t", &drop_table).await;
    assert!(error.unwrap_err().contains("Another session uses it"));
    let error = driver.change_database(NAME, DatabaseChange::Drop).await;
    assert!(error.unwrap_err().contains("Another session uses it"));
    assert!(started.elapsed() < Duration::from_secs(20));
    assert_eq!(driver.database_content(NAME).await.unwrap().tables, 1);

    driver.close_session("tab").await;
    driver
        .change_database(NAME, DatabaseChange::Drop)
        .await
        .unwrap();
    driver.close().await;
}
