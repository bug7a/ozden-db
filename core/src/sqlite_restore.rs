// Bismillah
//
// sqlite_restore.rs - Ozden DB v0.4
// A FILE OF A WHOLE DATABASE INTO SQLITE (restore.rs has the rules): the structure into a new file, which gets its name
// only when it is whole, or only the rows into the tables of the open one, in one transaction.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::dump::{DumpContent, DumpPart, Progress, COLUMNS_PART, ROWS_PART};
use crate::restore::{
    check_columns, check_part, named, note_triggers, refused, stopped_at, unnamed,
    DatabaseImported, ImportFile, PartRule,
};
use crate::sqlite::{describe, guard, read_table_info, MAIN};
use crate::DbResult;
use rusqlite::hooks::{AuthAction, AuthContext, Authorization};
use rusqlite::{Connection, OpenFlags};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

const KIND: &str = "sqlite";
const SETTING_PART: &str = "set";
const RULES: &[PartRule] = &[
    unnamed(
        SETTING_PART,
        &["PRAGMA application_id = ", "PRAGMA user_version = "],
    ),
    unnamed("table", &["CREATE TABLE "]),
    named(ROWS_PART, &["INSERT INTO "]),
    unnamed(
        "number",
        &[
            "DELETE FROM sqlite_sequence WHERE name = '",
            "INSERT INTO sqlite_sequence (name, seq) VALUES ('",
        ],
    ),
    unnamed("index", &["CREATE INDEX ", "CREATE UNIQUE INDEX "]),
    unnamed("view", &["CREATE VIEW "]),
    unnamed("trigger", &["CREATE TRIGGER "]),
];
const PART_ENDING: &str = ".part";
/// How often a long statement (an index of many rows) looks whether it was stopped
const STOP_LOOK_STEPS: i32 = 10_000;

fn check(part: &DumpPart) -> DbResult<()> {
    check_part(part, RULES, '"')?;
    if part.part == SETTING_PART {
        let value = part.statement.rsplit(' ').next().unwrap_or_default();
        return value.parse::<i32>().map(|_| ()).map_err(|_| refused(part));
    }
    Ok(())
}

pub(crate) fn open_file<'a>(file: &Path, progress: &'a Progress) -> DbResult<ImportFile<'a>> {
    ImportFile::open(file, KIND, progress, check)
}

// *** A NEW FILE

/// Makes the database file new_file from file (a file that is there is never written over)
pub fn import_to_new_file(
    file: &Path,
    new_file: &Path,
    progress: &Progress,
) -> DbResult<DatabaseImported> {
    let imported = make_file(file, new_file, progress);
    progress.end(imported)
}

fn make_file(file: &Path, new_file: &Path, progress: &Progress) -> DbResult<DatabaseImported> {
    let opened = open_file(file, progress)?;
    if opened.head().content == DumpContent::Rows {
        return Err(
            "The file has only the rows: they go into the tables of a database that is there."
                .to_string(),
        );
    }
    // WHY made now, empty: nobody else gets the name while the import runs
    fs::File::create_new(new_file).map_err(|error| match error.kind() {
        std::io::ErrorKind::AlreadyExists => format!(
            "There is a file {} already, and an import never writes over one: choose another name.",
            new_file.display()
        ),
        _ => format!("{} could not be made: {error}", new_file.display()),
    })?;
    let mut part_name = new_file.as_os_str().to_owned();
    part_name.push(PART_ENDING);
    let part_file = PathBuf::from(part_name);
    let made = fill_file(&part_file, opened, progress).and_then(|imported| {
        fs::rename(&part_file, new_file)
            .map(|()| imported)
            .map_err(|error| format!("{} could not be written: {error}", new_file.display()))
    });
    if made.is_err() {
        let _ = fs::remove_file(&part_file);
        let _ = fs::remove_file(new_file);
    }
    made.map_err(|error| format!("{error}\n\nNo file was made."))
}

/// WHY a function of its own: the connection is closed at its end, before the file gets its name (Windows does not rename
/// a file that is open)
fn fill_file(
    part_file: &Path,
    mut opened: ImportFile<'_>,
    progress: &Progress,
) -> DbResult<DatabaseImported> {
    let written = |error: std::io::Error| format!("The file could not be written: {error}");
    if part_file.exists() {
        fs::remove_file(part_file).map_err(written)?;
    }
    let flags = OpenFlags::SQLITE_OPEN_READ_WRITE
        | OpenFlags::SQLITE_OPEN_CREATE
        | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let conn = Connection::open_with_flags(part_file, flags).map_err(describe)?;
    // WHY no journal: a file that is not whole is deleted, never rolled back. WHY the keys are off: a table may point at one
    // that comes after it
    conn.execute_batch(
        "PRAGMA journal_mode = OFF; PRAGMA synchronous = OFF; PRAGMA foreign_keys = OFF",
    )
    .map_err(describe)?;
    guard(&conn)?;
    stay_in_file(&conn)?;
    let stop = progress.stop_mark();
    conn.progress_handler(STOP_LOOK_STEPS, Some(move || stop.load(Ordering::Relaxed)));
    conn.execute_batch("BEGIN").map_err(describe)?;
    while let Some(part) = opened.next_part()? {
        run(&conn, &part, &mut opened)?;
    }
    conn.execute_batch("COMMIT").map_err(describe)?;
    conn.close().map_err(|(_, error)| describe(error))?;
    let file = fs::File::options()
        .write(true)
        .open(part_file)
        .map_err(written)?;
    file.sync_all().map_err(written)?;
    Ok(opened.finish(Vec::new()))
}

/// The statements of a file reach only the database they go into
fn stay_in_file(conn: &Connection) -> DbResult<()> {
    let only_here = |context: AuthContext<'_>| match context.action {
        AuthAction::Attach { .. } | AuthAction::Detach { .. } => Authorization::Deny,
        _ => Authorization::Allow,
    };
    conn.authorizer(Some(only_here));
    Ok(())
}

fn run(conn: &Connection, part: &DumpPart, opened: &mut ImportFile<'_>) -> DbResult<()> {
    if part.part == COLUMNS_PART {
        return Ok(());
    }
    // WHY execute: it refuses a text with a second statement
    let rows = conn
        .execute(&part.statement, [])
        .map_err(|error| stopped_at(part, &describe(error)))?;
    if part.part == ROWS_PART {
        opened
            .wrote(part, rows as u64)
            .map_err(|error| stopped_at(part, &error))?;
    }
    Ok(())
}

// *** ONLY THE ROWS

/// Writes the rows into the tables of the open database
pub(crate) fn fill_tables(
    conn: &Connection,
    mut opened: ImportFile<'_>,
) -> DbResult<DatabaseImported> {
    if opened.head().content != DumpContent::Rows {
        return Err(
            "The file has the structure too: it goes into a new file, never over a database that is there.".to_string(),
        );
    }
    stay_in_file(conn)?;
    conn.execute_batch("BEGIN IMMEDIATE; PRAGMA defer_foreign_keys = ON")
        .map_err(describe)?;
    let filled = check_and_fill(conn, &mut opened).and_then(|notes| {
        conn.execute_batch("COMMIT")
            .map(|()| notes)
            .map_err(describe)
    });
    match filled {
        Ok(notes) => Ok(opened.finish(notes)),
        Err(error) => {
            let _ = conn.execute_batch("ROLLBACK");
            Err(format!("{error}\n\nNothing is imported."))
        }
    }
}

fn check_and_fill(conn: &Connection, opened: &mut ImportFile<'_>) -> DbResult<Vec<String>> {
    let mut tables = Vec::new();
    for (name, in_file) in &opened.columns {
        let is_there = conn
            .query_row(
                "SELECT count(*) > 0 FROM main.sqlite_master WHERE type = 'table' AND name = ?1",
                [name],
                |row| row.get::<_, bool>(0),
            )
            .map_err(describe)?;
        if !is_there {
            check_columns(name, in_file, None, str::to_lowercase)?;
        }
        let info = read_table_info(conn, MAIN, name)?;
        let here: Vec<(String, String)> = info
            .columns
            .iter()
            .map(|column| (column.name.clone(), column.type_name.clone()))
            .collect();
        check_columns(name, in_file, Some(&here), str::to_lowercase)?;
        tables.push(name.clone());
    }
    while let Some(part) = opened.next_part()? {
        run(conn, &part, opened)?;
    }
    let mut notes = Vec::new();
    note_triggers(&read_triggers(conn, &tables)?, &mut notes);
    Ok(notes)
}

/// The triggers of the tables that run for a new row (the word is before the ON of the trigger)
fn read_triggers(conn: &Connection, tables: &[String]) -> DbResult<Vec<String>> {
    let mut statement = conn
        .prepare("SELECT name, tbl_name, lower(sql) FROM main.sqlite_master WHERE type = 'trigger' ORDER BY name")
        .map_err(describe)?;
    let found: Vec<(String, String, String)> = statement
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
        .and_then(Iterator::collect)
        .map_err(describe)?;
    Ok(found
        .into_iter()
        .filter(|(_, table, sql)| {
            let head = sql.split(" on ").next().unwrap_or_default();
            tables.contains(table) && head.split_whitespace().any(|word| word == "insert")
        })
        .map(|(name, _, _)| name)
        .collect())
}
