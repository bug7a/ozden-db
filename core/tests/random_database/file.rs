// Bismillah
//
// random_database/file.rs - Ozden DB v0.4
// The random database into a file and back: the copy holds the same, or the export said what is not the same.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::samples::{new_file, open_sqlite, try_export};
use crate::seen::{look, Seen};
use crate::{Place, COPY};
use ozden_db_core::{
    import_to_new_sqlite_file, DatabaseImport, DbResult, Driver, DumpContent, Progress,
};
use std::path::PathBuf;

const SHOWN: usize = 700;

/// The copy of a database: in the same server, or a file of its own
struct Copy {
    driver: Option<Box<dyn Driver>>,
    file: Option<PathBuf>,
}

pub async fn check(place: &Place) -> Vec<String> {
    let mut failures = Vec::new();
    let before = look(place.kind, place.driver.as_ref(), &place.name).await;
    for ways in [
        &[DumpContent::All][..],
        &[DumpContent::Structure, DumpContent::Rows],
    ] {
        let has_trigger = before.things.keys().any(|name| name.starts_with("trigger"));
        // WHY: the triggers of the tables run for the rows of a file of only the rows, and write rows of their own
        if ways.len() == 2 && has_trigger {
            continue;
        }
        let what = if ways.len() == 1 {
            "the whole file"
        } else {
            "the structure, then the rows"
        };
        place.drop_copy().await;
        match copy(place, ways).await {
            Ok((after, notes)) => failures.extend(
                differences(&counted(&before, ways), &counted(&after, ways), &notes)
                    .into_iter()
                    .map(|one| format!("{what}: {one}")),
            ),
            // (it would leave a part of the rows after an error: said, and nothing is imported)
            Err(error) if error.contains("MyISAM") && ways.len() == 2 => {}
            Err(error) => failures.push(format!("{what}: {error}")),
        }
    }
    let now = look(place.kind, place.driver.as_ref(), &place.name).await;
    failures.extend(
        differences(&before, &now, &[])
            .into_iter()
            .map(|one| format!("an export changed the database: {one}")),
    );
    failures
}

/// WHY: a file of only the structure tells no next number of a table, as mysqldump --no-data --skip-opt does not; the
/// rows that come after it move it
fn counted(seen: &Seen, ways: &[DumpContent]) -> Seen {
    let mut seen = seen.clone();
    if ways.len() == 1 {
        return seen;
    }
    seen.things.retain(|name, _| !name.starts_with("sequence "));
    seen.rows.remove("sqlite_sequence");
    for text in seen.things.values_mut() {
        *text = without_counter(text);
    }
    seen
}

/// SHOW CREATE TABLE without the next number
pub fn without_counter(text: &str) -> String {
    let Some((start, rest)) = text.split_once(" AUTO_INCREMENT=") else {
        return text.to_string();
    };
    let rest = rest.trim_start_matches(|letter: char| letter.is_ascii_digit());
    format!("{start}{rest}")
}

/// What the copy holds after the files of these ways, and what the exports said
async fn copy(place: &Place, ways: &[DumpContent]) -> DbResult<(Seen, Vec<String>)> {
    let mut notes = Vec::new();
    let mut made = Copy {
        driver: None,
        file: None,
    };
    let mut failed = None;
    for way in ways {
        let (text, exported) = try_export(place.driver.as_ref(), &place.name, *way, None).await?;
        notes.extend(exported.notes);
        if let Err(error) = import(place, &mut made, &text, &mut notes).await {
            failed = Some(format!("{error}\n{}", keep(&text)));
            break;
        }
    }
    let target = made.driver.as_ref().unwrap_or(&place.driver);
    let name = if made.driver.is_some() { "main" } else { COPY };
    let seen = match failed {
        None => Ok(look(place.kind, target.as_ref(), name).await),
        Some(error) => Err(error),
    };
    if let Some(driver) = &made.driver {
        driver.close().await;
    }
    if let Some(file) = made.file {
        let _ = std::fs::remove_file(file);
    }
    Ok((seen?, notes))
}

async fn import(
    place: &Place,
    made: &mut Copy,
    text: &str,
    notes: &mut Vec<String>,
) -> DbResult<()> {
    let file = new_file();
    std::fs::write(&file, text).unwrap();
    let progress = Progress::default();
    let imported = if place.kind == "sqlite" && made.file.is_none() {
        let target = new_file();
        let imported = import_to_new_sqlite_file(&file, &target, &progress);
        if imported.is_ok() {
            made.driver = Some(open_sqlite(&target).await);
        }
        made.file = Some(target);
        imported
    } else {
        let driver = made.driver.as_ref().unwrap_or(&place.driver);
        let request = DatabaseImport {
            database: if made.driver.is_some() { "main" } else { COPY }.to_string(),
            cancel_key: String::new(),
        };
        driver.import_database(&request, &file, &progress).await
    };
    let _ = std::fs::remove_file(&file);
    notes.extend(imported?.notes);
    Ok(())
}

/// The file of a failure, kept to be looked at (OZDEN_DB_KEEP_DUMPS=<folder>)
fn keep(text: &str) -> String {
    let Ok(folder) = std::env::var("OZDEN_DB_KEEP_DUMPS") else {
        return String::new();
    };
    let path = PathBuf::from(folder).join(format!("chance-{}.sql", text.len()));
    std::fs::write(&path, text).unwrap();
    path.to_string_lossy().to_string()
}

/// What is not the same, without the things a note names
pub fn differences(before: &Seen, after: &Seen, notes: &[String]) -> Vec<String> {
    let is_said = |name: &str| {
        let name = name.split_once(' ').map_or(name, |(_, rest)| rest);
        notes.iter().any(|note| note.contains(name))
    };
    let mut found = Vec::new();
    let keys = before.things.keys().chain(after.things.keys());
    let mut keys: Vec<&String> = keys.collect();
    keys.sort();
    keys.dedup();
    for key in keys {
        let (old, new) = (before.things.get(key), after.things.get(key));
        if old != new && !is_said(key) {
            found.push(format!("{key}\n  was {}\n  is  {}", short(old), short(new)));
        }
    }
    for (table, old) in &before.rows {
        let Some(new) = after.rows.get(table) else {
            if !is_said(&format!("rows {table}")) {
                found.push(format!("the rows of {table} are gone"));
            }
            continue;
        };
        if old != new && !is_said(&format!("rows {table}")) {
            found.push(format!(
                "the rows of {table}: {}",
                first_difference(&old.rows, &new.rows)
            ));
        }
    }
    found
}

pub fn first_difference(old: &[Vec<String>], new: &[Vec<String>]) -> String {
    let place = (0..old.len().max(new.len())).find(|place| old.get(*place) != new.get(*place));
    let row = |rows: &[Vec<String>]| {
        let row = place.and_then(|place| rows.get(place));
        short(row.map(|row| format!("{row:?}")).as_ref())
    };
    format!(
        "{} rows, then {}\n  was {}\n  is  {}",
        old.len(),
        new.len(),
        row(old),
        row(new)
    )
}

fn short(text: Option<&String>) -> String {
    text.map_or("nothing".to_string(), |text| {
        text.chars().take(SHOWN).collect()
    })
}
