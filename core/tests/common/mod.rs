// Bismillah
//
// common/mod.rs - Ozden DB v0.3
// What the tests of the driver share: the test server of the project (./tools/test-mysql.sh start, 127.0.0.1:3307;
// OZDEN_DB_TEST_MYSQL=host:port chooses another one with the same sample data) and the tables of the tests of a
// safety, made in a database of their own (ozden_safety) so the lists of shop stay as the other tests read them.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use ozden_db_core::{connect, CellValue, ConnectionSettings, Driver, QueryRun, Secrets, SshTrust};

const DEFAULT_SERVER: &str = "127.0.0.1:3307";

pub fn settings() -> ConnectionSettings {
    let server =
        std::env::var("OZDEN_DB_TEST_MYSQL").unwrap_or_else(|_| DEFAULT_SERVER.to_string());
    let (host, port) = server
        .split_once(':')
        .expect("OZDEN_DB_TEST_MYSQL is host:port");
    ConnectionSettings {
        kind: "mysql".to_string(),
        host: host.to_string(),
        port: port.parse().expect("a port number"),
        user: "root".to_string(),
        file: String::new(),
        database: String::new(),
        use_tls: false,
        ssh: None,
        read_only: false,
    }
}

pub async fn open() -> Box<dyn Driver> {
    match connect(&settings(), &Secrets::default(), &SshTrust::default()).await {
        Ok(driver) => driver,
        Err(error) => panic!(
            "The test server does not answer ({error}). Start it: ./tools/test-mysql.sh start"
        ),
    }
}

pub const SAFETY_DATABASE: &str = "ozden_safety";

/// Runs sql in the database of the safety tests, as the SQL tab does (every_row is asked)
pub async fn run_safely(driver: &dyn Driver, sql: &str) -> QueryRun {
    driver.run_query(SAFETY_DATABASE, sql, false).await.unwrap()
}

/// A table of its own for a test: id (the key) and n, with the rows (1, 10) and (2, 20)
// WHY allowed: each test file builds this module on its own, and one of them may not use it
#[allow(dead_code)]
pub async fn safety_table(driver: &dyn Driver, name: &str, engine: &str) {
    let sql = format!(
        "CREATE DATABASE IF NOT EXISTS {SAFETY_DATABASE}; USE {SAFETY_DATABASE}; DROP TABLE IF EXISTS `{name}`; \
         CREATE TABLE `{name}` (id INT PRIMARY KEY, n INT NOT NULL) ENGINE = {engine}; \
         INSERT INTO `{name}` VALUES (1, 10), (2, 20)"
    );
    let made = driver.run_query("", &sql, false).await.unwrap();
    assert_eq!(made.error, None, "the table {name}");
}

/// The text of n in a row of a table of the safety tests
// WHY allowed: each test file builds this module on its own, and one of them may not use it
#[allow(dead_code)]
pub async fn n_of(driver: &dyn Driver, table: &str, id: u32) -> String {
    let sql = format!("SELECT n FROM `{table}` WHERE id = {id}");
    let run = run_safely(driver, &sql).await;
    match &run.results[0].rows[0][0] {
        CellValue::Text(text) => text.clone(),
        other => panic!("n is {other:?}"),
    }
}
