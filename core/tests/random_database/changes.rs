// Bismillah
//
// random_database/changes.rs - Ozden DB v0.4
// One cell, one column, one index or one table changed through the app: everything else in the database stays as it was.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::alive::{self, Act};
use crate::file::{differences, first_difference, without_counter};
use crate::maker::{quote, MadeColumn, MadeTable, Rng};
use crate::seen::{look, Rows, Seen};
use crate::Place;
use std::collections::BTreeMap;

use ozden_db_core::{
    CellEdit, CellValue, ColumnDefault, ColumnDefinition, PageRequest, RowChange, SchemaChange,
    TableEdits,
};

const NEW_NAME: &str = "zz_new";

/// What a change may touch: the words of the thing it changes; the rest is compared after they are taken out
#[derive(Clone)]
struct Change {
    said: String,
    change: SchemaChange,
    table: String,
    /// The new name of the table ("": the same)
    new_table: String,
    /// The column whose values are not compared ("": none)
    column: String,
    new_column: String,
    /// What comes or goes: a line or a thing with one of these words may differ
    words: Vec<String>,
    /// SQLite keeps the statement as it was written and cuts the change into it, with other spaces
    is_free_text: bool,
}

pub async fn check(
    place: &Place,
    tables: &[MadeTable],
    rng: &mut Rng,
    count: usize,
) -> Vec<String> {
    let mut failures = Vec::new();
    if tables.is_empty() {
        return failures;
    }
    for _ in 0..count {
        let table = rng.pick(tables);
        let found = match rng.below(2) {
            0 => save_a_cell(place, table, rng).await,
            _ => change_structure(place, tables, table, rng).await,
        };
        failures.extend(found);
        if !failures.is_empty() {
            // WHY: the tables are not as the maker knows them any more
            break;
        }
    }
    failures
}

// *** A CELL

async fn save_a_cell(place: &Place, table: &MadeTable, rng: &mut Rng) -> Vec<String> {
    let driver = place.driver.as_ref();
    let request = PageRequest {
        database: place.name.clone(),
        table: table.name.clone(),
        filter: String::new(),
        order_by: String::new(),
        descending: false,
        offset: 0,
        limit: 100,
        known_total: None,
        cancel_key: String::new(),
        skip_count: false,
        listed_for: None,
    };
    // (a table with a new name is not there under its old one)
    let Ok(page) = driver.table_page(&request).await else {
        return Vec::new();
    };
    let writable: Vec<&MadeColumn> = table.columns.iter().filter(|one| !one.is_given).collect();
    if page.rows.is_empty() || !page.info.can_edit || writable.is_empty() || table.has_trigger {
        return Vec::new();
    }
    let column = *rng.pick(&writable);
    let value = *rng.pick(column.kind.values);
    if value.starts_with('=') && place.kind != "sqlite" {
        return Vec::new();
    }
    // (an expression of SQLite is a number or a text in quotes: as the person would write it)
    let value = value.trim_start_matches('=').trim_matches('\'');
    if value.starts_with("X'") || value.contains("||") {
        return Vec::new();
    }
    let row = rng.below(page.rows.len());
    let place_of = |name: &str| page.info.columns.iter().position(|one| one.name == name);
    let old = |index: usize| edit_of(&page.info.columns[index].name, &page.rows[row][index]);
    if place_of(&column.name).is_none() {
        return Vec::new();
    }
    let key = page.info.key.iter().map(|name| {
        let cell = &page.rows[row][place_of(name).expect("a column of the key")];
        match cell {
            CellValue::Text(text) => Some(text.clone()),
            _ => None,
        }
    });
    let new_value = (!column.is_nullable || rng.chance(85)).then(|| value.to_string());
    let edits = TableEdits {
        key_columns: page.info.key.clone(),
        updates: vec![RowChange {
            key: key.collect(),
            values: vec![CellEdit {
                column: column.name.clone(),
                value: new_value.clone(),
                ..Default::default()
            }],
            old: (0..page.info.columns.len()).map(old).collect(),
        }],
        ..Default::default()
    };
    let before = look(place.kind, driver, &place.name).await;
    let saved = driver.save_changes(&place.name, &table.name, &edits).await;
    let after = look(place.kind, driver, &place.name).await;
    let said = format!(
        "Save of {new_value:?} into {:?} ({}) of {:?}, row {:?}",
        column.name, column.kind.sql, table.name, page.rows[row]
    );
    if std::env::var("OZDEN_DB_SHOW").is_ok() {
        println!("-- {said} {saved:?}");
    }
    if let Err(error) = saved {
        let found = differences(&before, &after, &[]);
        let is_conflict = error.contains("Another session changed");
        if is_conflict {
            return vec![format!("{said}: a conflict with nobody: {error}")];
        }
        return found
            .into_iter()
            .map(|one| format!("{said}: refused ({error}), and something changed: {one}"))
            .collect();
    }
    check_one_cell(&before, &after, table, column)
        .into_iter()
        .map(|one| format!("{said}: {one}"))
        .collect()
}

/// The cell as the page sends it back with a Save
fn edit_of(column: &str, cell: &CellValue) -> CellEdit {
    let mut edit = CellEdit {
        column: column.to_string(),
        ..Default::default()
    };
    match cell {
        CellValue::Text(text) => edit.value = Some(text.clone()),
        CellValue::Null => {}
        CellValue::Binary { binary, hex } => {
            edit.bytes_start =
                serde_json::from_value(serde_json::json!({ "binary": binary, "hex": hex })).ok();
        }
    }
    edit
}

/// One row of the table has another value in the column (and in the ones the server makes from it); nothing else differs
fn check_one_cell(
    before: &Seen,
    after: &Seen,
    table: &MadeTable,
    column: &MadeColumn,
) -> Vec<String> {
    let (mut left, mut right) = (before.clone(), after.clone());
    let (Some(old), Some(new)) = (
        left.rows.remove(&table.name),
        right.rows.remove(&table.name),
    ) else {
        return vec!["the table is gone".to_string()];
    };
    // (a key that other tables point at takes their rows with it)
    let is_key = column.name == table.key;
    left.rows.retain(|name, _| !is_part_of(name, &table.name));
    right.rows.retain(|name, _| !is_part_of(name, &table.name));
    if is_key {
        left.rows.clear();
        right.rows.clear();
    }
    let mut found = differences(&left, &right, &[]);
    let is_made = |name: &String| {
        let known = table.columns.iter().find(|one| one.name == *name);
        known.is_none_or(|one| {
            one.is_given
                || one
                    .kind
                    .defaults
                    .iter()
                    .any(|words| words.contains("ON UPDATE"))
        })
    };
    let kept = |rows: &Rows| {
        without(rows, |name| {
            name == &column.name || (is_made(name) && *name != table.key)
        })
    };
    let (old_rest, new_rest) = (kept(&old), kept(&new));
    if old_rest != new_rest && !is_key {
        found.push(format!(
            "another cell: {}",
            first_difference(&old_rest.rows, &new_rest.rows)
        ));
    }
    let whole = |rows: &Rows| without(rows, |name| is_made(name) && *name != table.key).rows;
    let (old_rows, new_rows) = (whole(&old), whole(&new));
    let others = new_rows
        .iter()
        .filter(|row| !old_rows.contains(row))
        .count();
    if others > 1 && !is_key {
        found.push(format!("{others} rows are others now"));
    }
    found
}

/// A partition of the table (make_partitions: "people 3 low" of "people 3"): it changes with it
fn is_part_of(name: &str, table: &str) -> bool {
    name.strip_prefix(table)
        .is_some_and(|rest| rest.starts_with(' '))
}

fn without(rows: &Rows, is_out: impl Fn(&String) -> bool) -> Rows {
    let keep: Vec<usize> = (0..rows.columns.len())
        .filter(|place| !is_out(&rows.columns[*place]))
        .collect();
    let pick = |row: &Vec<String>| keep.iter().map(|place| row[*place].clone()).collect();
    let mut kept = Rows {
        columns: pick(&rows.columns),
        rows: rows.rows.iter().map(pick).collect(),
    };
    kept.rows.sort();
    kept
}

// *** THE STRUCTURE

async fn change_structure(
    place: &Place,
    tables: &[MadeTable],
    table: &MadeTable,
    rng: &mut Rng,
) -> Vec<String> {
    let driver = place.driver.as_ref();
    let Ok(structure) = driver.table_structure(&place.name, &table.name).await else {
        return Vec::new();
    };
    let names: Vec<String> = structure
        .columns
        .iter()
        .map(|one| one.name.clone())
        .collect();
    // (PostgreSQL lets the last column of a table go)
    if names.is_empty() {
        return Vec::new();
    }
    let definitions: Vec<ColumnDefinition> = structure
        .columns
        .iter()
        .filter_map(|one| one.definition.clone())
        .collect();
    let mut change = Change {
        said: String::new(),
        change: SchemaChange::DropTable,
        table: table.name.clone(),
        new_table: String::new(),
        column: String::new(),
        new_column: String::new(),
        words: Vec::new(),
        is_free_text: place.kind == "sqlite",
    };
    match rng.below(10) {
        0 | 1 if !definitions.is_empty() => {
            let column = rng.pick(&definitions);
            change.column = column.name.clone();
            change.new_column = NEW_NAME.to_string();
            change.change = SchemaChange::ChangeColumn {
                name: column.name.clone(),
                column: ColumnDefinition {
                    name: NEW_NAME.to_string(),
                    ..column.clone()
                },
            };
        }
        // (a column written again as it is)
        2 if !definitions.is_empty() => {
            let column = rng.pick(&definitions);
            change.change = SchemaChange::ChangeColumn {
                name: column.name.clone(),
                column: column.clone(),
            };
        }
        3 if !definitions.is_empty() => {
            let column = rng.pick(&definitions);
            change.words = vec![column.name.clone()];
            change.change = SchemaChange::ChangeColumn {
                name: column.name.clone(),
                column: ColumnDefinition {
                    is_nullable: !column.is_nullable,
                    default: ColumnDefault::None,
                    ..column.clone()
                },
            };
        }
        // (as it was made: the table goes)
        4 => {}
        9 => {
            change.new_table = NEW_NAME.to_string();
            change.change = SchemaChange::RenameTable {
                new_name: NEW_NAME.to_string(),
            };
        }
        5 | 6 => {
            let column = rng.pick(&names).clone();
            change.words = vec![column.clone()];
            change.column = column.clone();
            change.change = SchemaChange::DropColumn { name: column };
        }
        7 => {
            let is_number = rng.chance(50);
            change.words = vec![NEW_NAME.to_string()];
            change.column = NEW_NAME.to_string();
            change.change = SchemaChange::AddColumn {
                column: ColumnDefinition {
                    name: NEW_NAME.to_string(),
                    type_name: if is_number { "int" } else { "varchar(20)" }.to_string(),
                    is_nullable: rng.chance(60),
                    default: if rng.chance(50) {
                        ColumnDefault::Text("5".to_string())
                    } else {
                        ColumnDefault::None
                    },
                    is_auto: false,
                    on_update: String::new(),
                    comment: String::new(),
                    charset: String::new(),
                    collation: String::new(),
                },
                after: (place.kind == "mysql" && rng.chance(50)).then(|| rng.pick(&names).clone()),
            };
        }
        _ => {
            let index =
                (!structure.indexes.is_empty()).then(|| rng.pick(&structure.indexes).name.clone());
            match index.filter(|_| rng.chance(50)) {
                Some(name) => {
                    change.words = vec![name.clone()];
                    change.change = SchemaChange::DropIndex { name };
                }
                None => {
                    change.words = vec![NEW_NAME.to_string()];
                    change.change = SchemaChange::AddIndex {
                        name: NEW_NAME.to_string(),
                        columns: vec![rng.pick(&names).clone()],
                        is_unique: rng.chance(30),
                    };
                }
            }
        }
    }
    let is_index = matches!(
        change.change,
        SchemaChange::AddIndex { .. } | SchemaChange::DropIndex { .. }
    );
    if is_index {
        // (each partition has its own of it)
        change.words.push(format!("index {} ", change.table));
    }
    change.said = format!("{:?} on {:?}", change.change, change.table);
    // (a try moves the counters of the tables: before the first look)
    let acts = alive::acts(place, tables, rng).await;
    run_change(place, &change, &acts).await
}

async fn run_change(place: &Place, change: &Change, acts: &[Act]) -> Vec<String> {
    let driver = place.driver.as_ref();
    let before = look(place.kind, driver, &place.name).await;
    let done = driver
        .change_schema(&place.name, &change.table, &change.change)
        .await;
    let after = look(place.kind, driver, &place.name).await;
    if std::env::var("OZDEN_DB_SHOW").is_ok() {
        println!("-- {} {done:?}", change.said);
    }
    let is_dropped = matches!(change.change, SchemaChange::DropTable);
    let mut broken: Vec<String> = Vec::new();
    // (a view of a dropped table can not be read any more: the wish of the person, and no data is lost)
    let unread = after.unread.iter().filter(|_| !is_dropped);
    for (view, error) in unread {
        let was_there = before.things.contains_key(&format!("view {view}"));
        if was_there && !before.unread.contains_key(view) {
            broken.push(format!(
                "{}: the view {view} fails now: {error}",
                change.said
            ));
        }
    }
    if !broken.is_empty() {
        return broken;
    }
    let found = match &done {
        Err(_) => differences(&before, &after, &[]),
        // WHY only the rows of the others: what is of the table goes with it
        Ok(()) if is_dropped => {
            let others = |seen: &Seen| Seen {
                rows: rows_of_others(seen, &change.table),
                ..Default::default()
            };
            differences(&others(&before), &others(&after), &[])
        }
        Ok(()) => {
            let change = &with_its_keys(change, &before);
            let (left, right) = (plain(&before, change), plain(&after, change));
            differences(&left, &right, &[])
        }
    };
    let mut found = found;
    if done.is_ok() && place.kind == "postgres" {
        found.extend(shared_keys_gone(change, &before, &after));
    }
    let mut found: Vec<String> = found
        .into_iter()
        .map(|one| format!("{} ({done:?}): {one}", change.said))
        .collect();
    if done.is_ok() && found.is_empty() {
        let broken = alive::broken(place, acts, &change.table, &change.change).await;
        found = broken
            .into_iter()
            .map(|one| format!("{}: {one}", change.said))
            .collect();
    }
    if done.is_ok() && found.is_empty() {
        found = take_back(place, change, &before).await;
    }
    found
}

fn rows_of_others(seen: &Seen, table: &str) -> BTreeMap<String, Rows> {
    let others = seen.rows.iter().filter(|(name, _)| {
        *name != table && !is_part_of(name, table) && *name != "sqlite_sequence"
    });
    others
        .map(|(name, rows)| (name.clone(), rows.clone()))
        .collect()
}

/// The keys, checks and indexes of PostgreSQL that went with a column and held others too. WHY asked: what names the column
/// may differ, so their loss is seen nowhere else
fn shared_keys_gone(change: &Change, before: &Seen, after: &Seen) -> Vec<String> {
    let SchemaChange::DropColumn { name } = &change.change else {
        return Vec::new();
    };
    let names: Vec<&String> = before
        .rows
        .values()
        .flat_map(|rows| &rows.columns)
        .collect();
    // (no name of the maker is a part of another one: each has its number)
    let holds_another = |text: &str| {
        // (the column a foreign key points at is of another table)
        let text = text.split(" REFERENCES ").next().unwrap_or(text);
        let mut others = names.iter().filter(|one| **one != name);
        others.any(|one| text.contains(quote("postgres", one).as_str()))
    };
    let is_key = |thing: &str| thing.starts_with("constraint ") || thing.starts_with("index ");
    let gone = before
        .things
        .iter()
        .filter(|(thing, _)| is_key(thing) && !after.things.contains_key(*thing));
    gone.filter(|(_, text)| text.contains(quote("postgres", name).as_str()) && holds_another(text))
        .map(|(thing, text)| format!("{thing} went with the column: {text}"))
        .collect()
}

/// A key of MySQL loses the column that goes and keeps its others: its line may differ too. The key MySQL made for a
/// foreign key goes when the person makes one
fn with_its_keys(change: &Change, before: &Seen) -> Change {
    let mut change = change.clone();
    if let SchemaChange::AddIndex { columns, .. } = &change.change {
        let column = columns[0].replace('`', "``");
        change.words.push(format!("KEY `{column}` (`{column}`)"));
    }
    if !matches!(change.change, SchemaChange::DropColumn { .. }) {
        return change;
    }
    let made = before.things.get(&format!("table {}", change.table));
    let column = format!("`{}`", change.column.replace('`', "``"));
    for line in made.map_or("", |text| text.as_str()).lines() {
        if let Some((_, rest)) = line.split_once("KEY `") {
            if rest.contains(&column) {
                let end = rest.find("` (").unwrap_or(0);
                change.words.push(format!("KEY `{}`", &rest[..end]));
            }
        }
    }
    change
}

/// The new name goes back, so the next changes find the table as the maker knows it. There and back is as it was
async fn take_back(place: &Place, change: &Change, before: &Seen) -> Vec<String> {
    let driver = place.driver.as_ref();
    let (table, back) = match &change.change {
        SchemaChange::RenameTable { new_name } => (
            new_name,
            SchemaChange::RenameTable {
                new_name: change.table.clone(),
            },
        ),
        SchemaChange::ChangeColumn { name, column } if column.name != *name => (
            &change.table,
            SchemaChange::ChangeColumn {
                name: column.name.clone(),
                column: ColumnDefinition {
                    name: name.clone(),
                    ..column.clone()
                },
            },
        ),
        SchemaChange::AddColumn { column, .. } => (
            &change.table,
            SchemaChange::DropColumn {
                name: column.name.clone(),
            },
        ),
        SchemaChange::AddIndex { name, .. } => {
            // (MySQL keeps it when a foreign key took it for its own)
            let back = SchemaChange::DropIndex { name: name.clone() };
            let _ = driver
                .change_schema(&place.name, &change.table, &back)
                .await;
            return Vec::new();
        }
        _ => return Vec::new(),
    };
    if let Err(error) = driver.change_schema(&place.name, table, &back).await {
        // WHY: while a view reads a table that was dropped, SQLite drops no column of any table, and names the view
        if error.starts_with("error in view ") && error.contains("no such table") {
            return Vec::new();
        }
        return vec![format!("{}: not taken back: {error}", change.said)];
    }
    let now = look(place.kind, driver, &place.name).await;
    let without_counters = |seen: &Seen| {
        let mut seen = plain(seen, change);
        // (the tries of alive.rs moved them; a sequence is "the number it is at | what it is")
        for (name, text) in &mut seen.things {
            *text = match text.split_once(" | ") {
                Some((_, words)) if name.starts_with("sequence ") => words.to_string(),
                _ => without_counter(text),
            };
        }
        seen
    };
    let (left, right) = (without_counters(before), without_counters(&now));
    differences(&left, &right, &[])
        .into_iter()
        .map(|one| format!("{}, there and back: {one}", change.said))
        .collect()
}

/// The statement of a SQLite table without the column that was added: SQLite writes it behind the last column, in its line
fn without_added(text: &str) -> String {
    let Some(start) = text.find(&format!(", \"{NEW_NAME}\"")) else {
        return text.to_string();
    };
    let rest = &text[start + 1..];
    let end = rest.find(",\n").or(rest.rfind(')')).unwrap_or(rest.len());
    format!("{}{}", &text[..start], &rest[end..])
}

/// The name MySQL gives a foreign key and a check follows the name of the table, in small letters on some systems
fn without_given_name(line: &str) -> &str {
    let is_given = line.contains("_ibfk_") || line.contains("_chk_");
    let place = line.find("` FOREIGN KEY").or(line.find("` CHECK"));
    match place {
        Some(place) if is_given => &line[place..],
        _ => line,
    }
}

/// What must be the same before and after the change: one name for the old and the new one, the lines and the things of
/// what comes or goes taken out
fn plain(seen: &Seen, change: &Change) -> Seen {
    let one_name = |text: &str| {
        let mut text = text.to_string();
        for (old, new, word) in [
            (&change.table, &change.new_table, "@table"),
            (&change.column, &change.new_column, "@column"),
        ] {
            if new.is_empty() {
                continue;
            }
            // (MySQL of macOS and Windows writes the name of a table in small letters in some statements)
            for name in [new, old, &old.to_lowercase()] {
                for quote in ["\"", "`"] {
                    let doubled = name.replace(quote, &quote.repeat(2));
                    text = text.replace(&format!("{quote}{doubled}{quote}"), word);
                }
                text = text.replace(name.as_str(), word);
            }
        }
        text
    };
    let is_touched = |text: &str| {
        change.words.iter().any(|word| {
            text.contains(word.as_str())
                || text.contains(&word.replace('"', "\"\""))
                || text.contains(&word.replace('`', "``"))
        })
    };
    let mut kept = Seen::default();
    for (key, text) in &seen.things {
        // (MySQL itself cuts the default of a FLOAT to 6 digits in every ALTER TABLE of its table)
        if is_touched(key) || key.starts_with("default ") {
            continue;
        }
        let is_adding = matches!(change.change, SchemaChange::AddColumn { .. });
        let text = match is_adding && key.starts_with("table ") {
            true => without_added(text),
            // (the counter of a table goes with its column)
            false => without_counter(text),
        };
        let lines: Vec<String> = text
            .lines()
            .filter(|line| !is_touched(line))
            // (the last line of a list has no comma)
            .map(|line| one_name(without_given_name(line.trim_end_matches(','))))
            .collect();
        // (an index or a constraint of the column goes with it)
        if lines.is_empty() && !text.is_empty() {
            continue;
        }
        let mut text = lines.join("\n");
        if change.is_free_text {
            text.retain(|letter| !letter.is_whitespace() && letter != ',');
        }
        kept.things.insert(one_name(key), text);
    }
    for (table, rows) in &seen.rows {
        // (its rows are the names of the tables)
        if table == "sqlite_sequence" {
            continue;
        }
        let mut rows = rows.clone();
        let is_changed = *table == change.table || is_part_of(table, &change.table);
        if is_changed || *table == change.new_table {
            if change.new_column.is_empty() {
                rows = without(&rows, |name| {
                    *name == change.column && !change.column.is_empty()
                });
            }
            rows.columns = rows.columns.iter().map(|name| one_name(name)).collect();
        }
        kept.rows.insert(one_name(table), rows);
    }
    kept
}
