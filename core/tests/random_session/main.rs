// Bismillah
//
// random_session/main.rs - Ozden DB v0.4
// A RANDOM SQL TAB, on the three kinds: scripts of statements nobody chose (rows, transactions, savepoints, a change of the
// structure in the middle of a transaction, errors, texts that hold a ";") run in the session of an SQL tab, one run after the
// other. The same statements run one by one through the library of the server (twin.rs) in a place of their own, as its own
// client sends them. After every run:
//   - the results are the same: the rows, the counts, the statement that failed;
//   - another connection sees the same rows in both places: nothing more is written, and nothing less;
//   - the tab says that a transaction is open when one is: the page asks by it before its changes go.
//
// A seed plays the same scripts again: OZDEN_DB_SEEDS=17 (or 1-200) OZDEN_DB_KINDS=mysql cargo test -p ozden-db-core
// --test random_session -- --nocapture
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

#[path = "../common/mod.rs"]
#[allow(dead_code)]
mod common;
#[path = "../random_database/maker.rs"]
#[allow(dead_code)]
mod maker;
#[path = "../dump/samples.rs"]
#[allow(dead_code)]
mod samples;
mod script;
mod twin;

use maker::Rng;
use ozden_db_core::{CellValue, Driver, QueryResult, QueryRun};
use script::{Script, Writer};
use std::path::PathBuf;
use twin::{Answer, Twin};

const FIRST_SEED: u64 = 1;
const LAST_SEED: u64 = 12;
const RUNS_PER_SEED: usize = 40;
/// Two places with the same tables: the one of the app and the one of the twin
const OURS: &str = "ozden_safety_talk";
const THEIRS: &str = "ozden_safety_talk_twin";
const SESSION: &str = "a tab";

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

async fn play(kind: &'static str) {
    if !is_asked(kind) {
        return;
    }
    let mut failures = Vec::new();
    let mut counts = Counts::default();
    for seed in seeds() {
        if let Err(what) = play_seed(kind, seed, &mut counts).await {
            failures.push(format!("{kind} seed {seed}: {what}"));
        }
    }
    println!("{kind}: {counts:?}");
    // WHY: scripts that all fail, or never leave a transaction open, would test nothing and pass
    assert!(
        counts.done > counts.failed && counts.left_open * 12 > counts.runs,
        "{kind}: the scripts do little: {counts:?}"
    );
    assert!(
        failures.is_empty(),
        "{} failures\n{}",
        failures.len(),
        failures.join("\n\n")
    );
}

#[derive(Debug, Default)]
struct Counts {
    runs: usize,
    done: usize,
    failed: usize,
    left_open: usize,
}

async fn play_seed(kind: &'static str, seed: u64, counts: &mut Counts) -> Result<(), String> {
    let mut rng = Rng::new(seed);
    let place = Place::open(kind).await;
    let mut told = Vec::new();
    let mut result = Ok(());
    let mut twin = Twin::open(kind, &place.theirs, &place.files).await;
    let outside = Twin::open(kind, &place.theirs, &place.files).await;
    let mut our_number = place.number_of_session().await;
    for _ in 0..RUNS_PER_SEED {
        let script = Writer::new(kind, &mut rng).script();
        told.push(script.text.clone());
        counts.runs += 1;
        result = play_run(&place, &mut twin, &outside, &script, &our_number, counts).await;
        if result.is_err() {
            break;
        }
        // The tab is closed: what is not committed goes
        if rng.chance(5) {
            told.push("(the tab is closed)".to_string());
            place.driver.close_session(SESSION).await;
            twin.end().await;
            twin = Twin::open(kind, &place.theirs, &place.files).await;
            our_number = place.number_of_session().await;
            result = same_outside(&place, &outside).await;
            if result.is_err() {
                break;
            }
        }
    }
    place.driver.close_session(SESSION).await;
    twin.end().await;
    if result.is_ok() {
        result = same_outside(&place, &outside).await;
    }
    outside.end().await;
    place.close().await;
    result.map_err(|what| {
        let last = told.len().saturating_sub(12);
        format!(
            "{what}\n--- the last scripts:\n{}",
            told[last..].join("\n---\n")
        )
    })
}

async fn play_run(
    place: &Place,
    twin: &mut Twin,
    outside: &Twin,
    script: &Script,
    our_number: &str,
    counts: &mut Counts,
) -> Result<(), String> {
    let run = place
        .driver
        .run_in_session(SESSION, &place.ours, &script.text, true)
        .await?;
    let mut answers = Vec::new();
    let mut error = None;
    let mut is_commit_lost = false;
    for statement in &script.statements {
        // The run of the app ends at a COMMIT that saves nothing, and says so: the statements after it counted on it
        is_commit_lost = script::is_commit(statement) && twin.is_failed().await;
        match twin.run(statement).await {
            Ok(answer) => answers.push(answer),
            Err(text) => {
                error = Some(text);
                break;
            }
        }
        if is_commit_lost {
            break;
        }
    }
    counts.done += answers.len();
    counts.failed += usize::from(error.is_some());
    counts.left_open += usize::from(run.in_transaction);
    if std::env::var("OZDEN_DB_SHOW").is_ok() {
        println!(
            "{}\n    => {} done, {error:?}, open: {}",
            script.text,
            answers.len(),
            run.in_transaction
        );
    }
    same_results(&run, &answers, &error, script)?;
    let note = run.notice.as_ref().or(run.session_note.as_ref());
    let is_said = note.is_some_and(|note| note.contains("COMMIT saved nothing"));
    if is_said != is_commit_lost || (note.is_some() && !is_said) {
        return Err(format!(
            "a COMMIT that saved nothing: {is_commit_lost}, the note of the run: {note:?}"
        ));
    }
    let is_open = match twin.is_open().await {
        None => outside.is_open_of(our_number).await,
        said => said,
    };
    // (None: no transaction was ever there in the session)
    if is_open.unwrap_or(false) != run.in_transaction {
        return Err(format!(
            "the tab says a transaction is open: {}, the server: {is_open:?}",
            run.in_transaction
        ));
    }
    same_outside(place, outside).await
}

fn same_results(
    run: &QueryRun,
    answers: &[Answer],
    error: &Option<String>,
    script: &Script,
) -> Result<(), String> {
    if run.error.is_some() != error.is_some() || run.results.len() != answers.len() {
        return Err(format!(
            "the app: {} results, {:?}; the server: {}, {error:?}",
            run.results.len(),
            run.error,
            answers.len()
        ));
    }
    for ((ours, theirs), statement) in run.results.iter().zip(answers).zip(&script.statements) {
        let rows = rows_of(ours);
        if rows != theirs.rows {
            return Err(format!(
                "{statement}\n  the app: {rows:?}\n  the server: {:?}",
                theirs.rows
            ));
        }
        if rows.is_none() && script::counts_rows(statement) && ours.affected_rows != theirs.affected
        {
            return Err(format!(
                "{statement}\n  the app: {} rows, the server: {}",
                ours.affected_rows, theirs.affected
            ));
        }
    }
    Ok(())
}

fn rows_of(result: &QueryResult) -> Option<Vec<Vec<Option<String>>>> {
    let text = |cell: &CellValue| match cell {
        CellValue::Null => None,
        CellValue::Text(text) => Some(text.clone()),
        other => Some(format!("{other:?}")),
    };
    let rows = result.rows.iter();
    result
        .has_rows
        .then(|| rows.map(|row| row.iter().map(text).collect()).collect())
}

/// What another connection sees in both places
async fn same_outside(place: &Place, outside: &Twin) -> Result<(), String> {
    let ours = outside.look(&place.ours, true).await;
    let theirs = outside.look(&place.theirs, false).await;
    if ours == theirs {
        return Ok(());
    }
    Err(format!(
        "another connection sees\n  of the app: {ours:?}\n  of the twin: {theirs:?}"
    ))
}

/// The place of the app and the one of the twin
struct Place {
    kind: &'static str,
    driver: Box<dyn Driver>,
    ours: String,
    theirs: String,
    /// SQLite: the file of the app and the one of the twin
    files: Vec<PathBuf>,
}

impl Place {
    async fn open(kind: &'static str) -> Self {
        let mut files = Vec::new();
        let driver = match kind {
            "mysql" => common::open().await,
            "postgres" => samples::open_postgres().await,
            _ => {
                let (theirs, twin) = samples::make_sqlite(&script::tables(kind)).await;
                twin.close().await;
                let (ours, driver) = samples::make_sqlite(&script::tables(kind)).await;
                files.extend([ours, theirs]);
                driver
            }
        };
        let is_file = kind == "sqlite";
        let place = Self {
            kind,
            driver,
            ours: if is_file { "main" } else { OURS }.to_string(),
            theirs: if is_file { "main" } else { THEIRS }.to_string(),
            files,
        };
        for name in [OURS, THEIRS] {
            match kind {
                "mysql" => samples::new_mysql(place.driver.as_ref(), name).await,
                "postgres" => samples::new_postgres(place.driver.as_ref(), name, &[]).await,
                _ => continue,
            }
            samples::run(place.driver.as_ref(), name, &script::tables(kind)).await;
        }
        place
    }

    /// The number the server knows the session of the tab by
    async fn number_of_session(&self) -> String {
        let sql = match self.kind {
            "mysql" => "SELECT CONNECTION_ID()",
            "postgres" => "SELECT pg_backend_pid()",
            _ => return String::new(),
        };
        let run = self
            .driver
            .run_in_session(SESSION, &self.ours, sql, true)
            .await
            .unwrap();
        rows_of(&run.results[0]).unwrap()[0][0].clone().unwrap()
    }

    async fn close(self) {
        let driver = self.driver.as_ref();
        for name in [OURS, THEIRS] {
            match self.kind {
                "mysql" => samples::run(driver, "", &format!("DROP DATABASE `{name}`")).await,
                "postgres" => {
                    samples::run(driver, "public", &format!("DROP SCHEMA {name} CASCADE")).await
                }
                _ => {}
            }
        }
        driver.close().await;
        for file in &self.files {
            let _ = std::fs::remove_file(file);
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_random_tab_of_mysql_does_what_the_server_does() {
    play("mysql").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_random_tab_of_postgresql_does_what_the_server_does() {
    play("postgres").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_random_tab_of_sqlite_does_what_the_library_does() {
    play("sqlite").await;
}
