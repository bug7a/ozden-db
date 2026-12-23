// Bismillah
//
// random_database/main.rs - Ozden DB v0.4
// A RANDOM DATABASE, on the three kinds: tables with odd names, columns of every type, keys, indexes, checks, views and
// triggers, rows with the values that break things. Nobody chose them, so they meet in ways no written test has.
//   - The database goes into a file and comes back (whole; its structure first and then its rows): the copy must hold the
//     same, or the export must have said what is not the same.
//   - A cell is saved, a column, an index or a table is changed through the app: nothing else in the database may change.
// What is there is read past the code under test (the catalog of the server, the bytes of the values: seen.rs).
//
// A seed makes the same database again: OZDEN_DB_SEEDS=17 (or 1-200) OZDEN_DB_KINDS=mysql cargo test -p ozden-db-core
// --test random_database -- --nocapture
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

mod alive;
mod changes;
#[path = "../common/mod.rs"]
#[allow(dead_code)]
mod common;
mod file;
mod maker;
mod mysql;
mod postgres;
#[path = "../dump/samples.rs"]
#[allow(dead_code)]
mod samples;
mod seen;
mod sqlite;
mod triggers;

use maker::{MadeTable, Maker, Rng};
use ozden_db_core::Driver;

/// The seeds of an ordinary run: few, because each one makes a whole database
const FIRST_SEED: u64 = 1;
const LAST_SEED: u64 = 6;
const CHANGES_PER_SEED: usize = 8;
const DATABASE: &str = "ozden_safety_chance";
const COPY: &str = "ozden_safety_chance_copy";

/// "17", "1-200" or "3,9,20-30"
fn seeds() -> Vec<u64> {
    let Ok(text) = std::env::var("OZDEN_DB_SEEDS") else {
        return (FIRST_SEED..=LAST_SEED).collect();
    };
    text.split(',')
        .flat_map(|part| {
            let (first, last) = part.split_once('-').unwrap_or((part, part));
            let number = |text: &str| text.trim().parse::<u64>().expect("a seed is a number");
            number(first)..=number(last)
        })
        .collect()
}

fn is_asked(kind: &str) -> bool {
    std::env::var("OZDEN_DB_KINDS").map_or(true, |kinds| kinds.split(',').any(|one| one == kind))
}

/// WHY: MySQL of Windows keeps the name of a table in small letters ("Upper 7" is "upper 7" there), and the person changes
/// the table the server names
async fn name_as_the_server(place: &Place, tables: &mut [MadeTable]) {
    let nodes = place
        .driver
        .children(std::slice::from_ref(&place.name))
        .await;
    let names: Vec<String> = nodes.unwrap().into_iter().map(|node| node.name).collect();
    for table in tables {
        let small = table.name.to_lowercase();
        if !names.contains(&table.name) && names.contains(&small) {
            table.name = small;
        }
    }
}

/// Plays the seeds of a kind, and tells all that failed at the end
async fn play(kind: &'static str) {
    if !is_asked(kind) {
        return;
    }
    let mut failures = Vec::new();
    let mut made = (0, 0);
    for seed in seeds() {
        let mut rng = Rng::new(seed);
        let place = Place::open(kind).await;
        let mut maker = Maker::new(kind, place.driver.as_ref(), &place.name, &mut rng);
        match kind {
            "mysql" => mysql::make(&mut maker).await,
            "postgres" => postgres::make(&mut maker).await,
            _ => sqlite::make(&mut maker).await,
        }
        let mut tables = std::mem::take(&mut maker.tables);
        made = (made.0 + maker.done, made.1 + maker.refused);
        name_as_the_server(&place, &mut tables).await;
        let say = |what: String| format!("{kind} seed {seed}: {what}");
        failures.extend(file::check(&place).await.into_iter().map(say));
        failures.extend(
            changes::check(&place, &tables, &mut rng, CHANGES_PER_SEED)
                .await
                .into_iter()
                .map(say),
        );
        place.close().await;
    }
    println!(
        "{kind}: {} statements made, {} refused by the server",
        made.0, made.1
    );
    // WHY: a maker whose statements are refused would test nothing and pass
    assert!(
        made.0 > made.1 * 2,
        "{kind}: the databases are nearly empty"
    );
    assert!(
        failures.is_empty(),
        "{} failures\n{}",
        failures.len(),
        failures.join("\n\n")
    );
}

#[tokio::test]
async fn a_random_database_of_mysql_loses_nothing() {
    play("mysql").await;
}

#[tokio::test]
async fn a_random_schema_of_postgresql_loses_nothing() {
    play("postgres").await;
}

#[tokio::test]
async fn a_random_file_of_sqlite_loses_nothing() {
    play("sqlite").await;
}

/// Where a random database is made
pub struct Place {
    pub kind: &'static str,
    pub driver: Box<dyn Driver>,
    /// The database (MySQL), the schema (PostgreSQL) or "main"
    pub name: String,
    files: Vec<std::path::PathBuf>,
}

impl Place {
    async fn open(kind: &'static str) -> Self {
        let mut files = Vec::new();
        let driver = match kind {
            "mysql" => common::open().await,
            "postgres" => samples::open_postgres().await,
            _ => {
                let (file, driver) = samples::make_sqlite("PRAGMA user_version = 7").await;
                files.push(file);
                driver
            }
        };
        let name = if kind == "sqlite" { "main" } else { DATABASE };
        let place = Self {
            kind,
            driver,
            name: name.to_string(),
            files,
        };
        place.drop_copy().await;
        match kind {
            "mysql" => samples::new_mysql(place.driver.as_ref(), DATABASE).await,
            "postgres" => samples::new_postgres(place.driver.as_ref(), DATABASE, &[]).await,
            _ => {}
        }
        place
    }

    pub async fn drop_copy(&self) {
        self.drop_one(COPY).await;
    }

    async fn drop_one(&self, name: &str) {
        let driver = self.driver.as_ref();
        match self.kind {
            "mysql" => samples::run(driver, "", &format!("DROP DATABASE IF EXISTS `{name}`")).await,
            "postgres" => {
                let sql = format!("DROP SCHEMA IF EXISTS \"{name}\" CASCADE");
                samples::run(driver, "public", &sql).await
            }
            _ => {}
        }
    }

    async fn close(self) {
        self.drop_copy().await;
        self.drop_one(DATABASE).await;
        self.driver.close().await;
        for file in self.files {
            let _ = std::fs::remove_file(file);
        }
    }
}
