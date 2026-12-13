// Bismillah
//
// main.rs - Ozden DB v0.4
// ROUND TRIP: every type of a column, through every way a value is written, on the three kinds of database. The rule
// is one: a value arrives as it is, or the app refuses it with an error and nothing changes; never a third thing. The
// ways: a Save of a copied cell (an UPDATE, a new row), a deleted row, Show SQL run as it is, a CSV file, an SQL file, the result of
// a query as a file, a text typed or imported into a column of another type, a default, a new type of a column, and a
// row found again by its key and by "Filter by this value".
//   types.rs   the types and their values: a new one goes there
//   bench.rs   the tables, and what they hold read past the app
//   judge.rs   is a text the value that was written
// OZDEN_DB_MATRIX=<words> checks only the types whose name has one of them. A failed way names every value it lost.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

mod bench;
mod judge;
mod types;

use bench::{csv_of, delete_of, insert_of, read_cell, text_of, update_of, Bench, Held, Kind};
use futures::stream::{self, StreamExt};
use ozden_db_core::{
    CellEdit, CellValue, ColumnDefault, ExportFormat, FilterAsk, FilterColumn, FilterRow,
    SchemaChange, TableEdits, ValuesRequest,
};
use std::collections::BTreeMap;
use tokio::sync::Mutex;
use types::{Form, TypeCase, TYPED};

// The types checked at the same time
const AT_ONCE: usize = 8;
// One path at a time on each kind: a server takes about 100 connections
static TURNS: [Mutex<()>; 3] = [
    Mutex::const_new(()),
    Mutex::const_new(()),
    Mutex::const_new(()),
];
// The ids of the rows a path writes begin here: after the values of a type
const WRITTEN_FROM: i64 = 1000;
// The most bytes Show SQL writes whole
const SHOWN_BYTES: usize = 1000;
// The letters of a value a finding shows
const SHOWN_LETTERS: usize = 70;

/// What the window of the WHERE asks of a value, and whether the row that has it is found
const ASKED: &[(FilterAsk, bool)] = &[
    (FilterAsk::Equals, true),
    (FilterAsk::InList, true),
    (FilterAsk::LessOrEqual, true),
    (FilterAsk::GreaterOrEqual, true),
    (FilterAsk::Between, true),
    (FilterAsk::Contains, true),
    (FilterAsk::StartsWith, true),
    (FilterAsk::EndsWith, true),
    (FilterAsk::NotEquals, false),
    (FilterAsk::NotInList, false),
    (FilterAsk::Less, false),
    (FilterAsk::Greater, false),
];

/// The casts that write the same value in another form the judge does not read
const RIGHT_CASTS: &[(&str, &str)] = &[
    ("point", "box"),
    ("box", "point"),
    ("macaddr", "macaddr8"),
    ("macaddr8", "macaddr"),
    ("integer[]", "bytea[]"),
    ("bit(4)", "integer"),
    ("bit(4)", "bigint"),
    ("inet", "name"),
    // MariaDB: the 16 bytes of them
    ("uuid", "varbinary(40)"),
    ("uuid", "blob"),
    ("inet6", "varbinary(40)"),
    ("inet6", "blob"),
];

/// The values a path may refuse though its type has them: (the kind, the path, the type, a part of the value, why)
const MAY_BE_REFUSED: &[(Kind, &[&str], &str, &str, &str)] = &[
    (
        Kind::MySql,
        &["save", "show_sql", "csv_file", "query_file"],
        "",
        "-00",
        "a zero date of an old table: a strict sql_mode does not write it, and a Save and an import are strict",
    ),
    (
        Kind::MySql,
        &["save", "show_sql", "csv_file", "query_file"],
        "year",
        "0000",
        "the same of a year",
    ),
    (
        Kind::MySql,
        &["query_file"],
        "timestamp",
        "Sql: The clocks show the time 2015-11-08 03:30:00 twice",
        "the result of a query does not say which of the two it is: no file rather than another moment in it",
    ),
    (
        Kind::MySql,
        &["filter"],
        "",
        "-00",
        "the link of a foreign key with a zero date: no row of a strict server has one",
    ),
    (
        Kind::Sqlite,
        &["conditions"],
        "",
        "is a number",
        "a text in a column of numbers: the window takes numbers there (its list offers the text)",
    ),
    (
        Kind::Sqlite,
        &["save", "show_sql"],
        "BLOB",
        "holds bytes",
        "a column of bytes takes a file, not a text",
    ),
    (
        Kind::Postgres,
        &["key"],
        "pair",
        "",
        "a key of a composite type: PostgreSQL reads no text of one it is not told the name of",
    ),
];

/// What a path found in one type: the values that were lost, and how many were kept and refused
#[derive(Default)]
struct Outcome {
    lost: Vec<String>,
    kept: usize,
    refused: Vec<String>,
}

impl Outcome {
    fn add(&mut self, other: Outcome) {
        self.lost.extend(other.lost);
        self.kept += other.kept;
        self.refused.extend(other.refused);
    }

    fn lose(&mut self, case: &TypeCase, what: &str) {
        self.lost
            .push(format!("{} {}: {what}", case.sql, case.suffix));
    }

    fn refuse(&mut self, case: &TypeCase, what: &str) {
        self.refused
            .push(format!("{} {}: {what}", case.sql, case.suffix));
    }
}

fn shown(text: &str) -> String {
    let start: String = text.chars().take(SHOWN_LETTERS).collect();
    let cut = if start.len() < text.len() { "…" } else { "" };
    format!("{start:?}{cut}")
}

fn shown_held(held: Option<&Held>) -> String {
    match held {
        None => "no row".to_string(),
        Some(Held { text: None, .. }) => "NULL".to_string(),
        Some(Held {
            text: Some(text),
            print,
        }) => format!("{} [{}]", shown(text), shown(print)),
    }
}

fn is_judged(kind: Kind, path: &str, case: &TypeCase) -> bool {
    let is_read_by_server = kind != Kind::Sqlite && matches!(case.form, Form::Other | Form::Shape);
    !(is_read_by_server && TYPED_PATHS.contains(&path))
}

fn is_chosen(case: &TypeCase) -> bool {
    match std::env::var("OZDEN_DB_MATRIX") {
        Ok(words) => words.split(',').any(|word| case.sql.contains(word)),
        Err(_) => true,
    }
}

/// Runs one path over every type of a kind and fails with every value it lost. may_refuse: this path may refuse a
/// value (a text typed into another type); else every refusal fails too, as a value that can not be written back
/// The paths that write the texts of TYPED: they are not judged in a type only the server reads (an array, a range...)
const TYPED_PATHS: &[&str] = &["typed", "typed_csv", "default"];

async fn check_path<F>(kind: Kind, path: &'static str, may_refuse: bool, check: F)
where
    F: AsyncFn(&Bench, &TypeCase, String) -> Outcome,
{
    let _turn = TURNS[kind as usize].lock().await;
    let bench = Bench::open(kind, path).await;
    let types = bench.types();
    // WHY one at a time: a SQLite file has one writer
    let at_once = if kind == Kind::Sqlite { 1 } else { AT_ONCE };
    let outcomes: Vec<Outcome> = stream::iter(types.iter().enumerate())
        .filter(|(_, case)| std::future::ready(is_chosen(case) && is_judged(kind, path, case)))
        .map(async |(number, case)| {
            let table = bench.table(number);
            let outcome = check(&bench, case, table.clone()).await;
            bench.driver.close_session(&table).await;
            outcome
        })
        .buffered(at_once)
        .collect()
        .await;
    let mut all = Outcome::default();
    for outcome in outcomes {
        all.add(outcome);
    }
    println!(
        "{kind:?} {path}: {} values kept, {} refused, {} lost",
        all.kept,
        all.refused.len(),
        all.lost.len()
    );
    if std::env::var("OZDEN_DB_MATRIX_REFUSED").is_ok() {
        println!("{}", all.refused.join("\n"));
    }
    assert!(
        all.lost.is_empty(),
        "LOST or changed without a word:\n{}",
        all.lost.join("\n")
    );
    let is_known = |refusal: &&String| {
        MAY_BE_REFUSED
            .iter()
            .any(|(of, paths, type_name, value, _)| {
                *of == kind
                    && paths.contains(&path)
                    && refusal.starts_with(type_name)
                    && refusal.contains(value)
            })
    };
    let unknown: Vec<&str> = all
        .refused
        .iter()
        .filter(|refusal| !is_known(refusal))
        .map(String::as_str)
        .collect();
    assert!(
        may_refuse || unknown.is_empty(),
        "REFUSED though it is a value of its type:\n{}",
        unknown.join("\n")
    );
    assert!(all.kept > 0, "nothing was written at all");
    bench.close(types.len()).await;
}

/// The rows a path wrote (written: the id and the row it was copied from) hold what the rows they came from hold
async fn compare_copies(
    bench: &Bench,
    case: &TypeCase,
    table: &str,
    written: &[(i64, i64)],
    before: &BTreeMap<i64, Held>,
) -> Outcome {
    let mut outcome = Outcome::default();
    let after = bench.held(table, case).await;
    for (id, source) in written {
        let (from, to) = (before.get(source), after.get(id));
        let is_same = match (from, to) {
            (Some(from), Some(to)) => from.print == to.print || is_text_as_bytes(bench, from, to),
            _ => false,
        };
        match is_same {
            true => outcome.kept += 1,
            false => outcome.lose(
                case,
                &format!("{} became {}", shown_held(from), shown_held(to)),
            ),
        }
    }
    for (id, held) in before {
        let was_written = written.iter().any(|(written, _)| written == id);
        if !was_written && after.get(id) != Some(held) {
            outcome.lose(
                case,
                &format!(
                    "the row {id} that was not written changed: {}",
                    shown_held(Some(held))
                ),
            );
        }
    }
    outcome
}

/// A text of SQLite that is not UTF-8, written as the blob of its bytes: the page has only the bytes
fn is_text_as_bytes(bench: &Bench, from: &Held, to: &Held) -> bool {
    let bytes_of = |held: &Held, start: &str| held.print.strip_prefix(start).map(str::to_string);
    let is_bytes = from
        .text
        .as_deref()
        .is_some_and(|text| text.starts_with("0x"));
    bench.kind == Kind::Sqlite
        && is_bytes
        && bytes_of(from, "text ").is_some()
        && bytes_of(from, "text ") == bytes_of(to, "blob ")
}

/// true: a foreign key may point at the value, so the link of one is tried with it. WHY not the others: the filter of a
/// link has only the names of its columns, and no foreign key is made of a FLOAT, a JSON or a column without a type
fn may_be_linked(kind: Kind, case: &TypeCase, held: Option<&Held>) -> bool {
    let is_text = matches!(case.form, Form::Text | Form::PaddedText | Form::Choice);
    let is_day = matches!(case.form, Form::Date | Form::DateTime | Form::Moment);
    let is_not_utf8 = held.is_some_and(|held| held.print == "text 61FF");
    match kind {
        Kind::Sqlite => !is_not_utf8 && (is_text || case.form == Form::Loose),
        _ => is_text || is_day || case.form == Form::Number || case.sql == "uuid",
    }
}

/// A cell copied and pasted into another row, into a new row, and back into itself
async fn save(bench: &Bench, case: &TypeCase, table: String) -> Outcome {
    let mut outcome = Outcome::default();
    bench.make_table(&table, case, false).await.unwrap();
    bench.fill(&table, case, true).await;
    let before = bench.held(&table, case).await;
    let mut written = Vec::new();
    let null = CellEdit {
        column: "v".to_string(),
        ..Default::default()
    };
    for cell in bench.copied(&table, case).await {
        let (empty, new) = (WRITTEN_FROM + cell.id, 2 * WRITTEN_FROM + cell.id);
        bench
            .run(
                &table,
                &format!("INSERT INTO {table} (id, v) VALUES ({empty}, NULL)"),
            )
            .await;
        for (target, what, edits) in [
            (
                empty,
                "pasted",
                update_of(empty, cell.edit.clone(), vec![null.clone()]),
            ),
            (new, "a new row", insert_of(new, cell.edit.clone())),
            (
                cell.id,
                "saved as it is",
                update_of(cell.id, cell.edit.clone(), vec![cell.read.clone()]),
            ),
        ] {
            match bench.save(&table, &edits).await {
                Ok(_) => written.push((target, cell.id)),
                Err(_) if cell.is_read_only => outcome.kept += 1,
                Err(error) => outcome.refuse(
                    case,
                    &format!("{what}, {}: {error}", shown_held(before.get(&cell.id))),
                ),
            }
        }
    }
    outcome.add(compare_copies(bench, case, &table, &written, &before).await);
    outcome
}

/// A deleted row is compared with every cell the page read: an untouched one goes, whatever its type; one another
/// session changed since stays
async fn delete(bench: &Bench, case: &TypeCase, table: String) -> Outcome {
    let mut outcome = Outcome::default();
    bench.make_table(&table, case, false).await.unwrap();
    bench.fill(&table, case, true).await;
    let before = bench.held(&table, case).await;
    let cells = bench.copied(&table, case).await;
    let mut gone = Vec::new();
    for (place, cell) in cells.iter().enumerate() {
        let edits = delete_of(cell.id, cell.read.clone());
        let is_null = cell.edit.value.is_none() && cell.edit.bytes.is_none();
        // WHY every other one: both are tried with each type
        if place % 2 == 1 && !is_null {
            let sql = format!("UPDATE {table} SET v = NULL WHERE id = {}", cell.id);
            bench.run(&table, &sql).await;
            match bench.save(&table, &edits).await {
                Ok(_) => outcome.lose(
                    case,
                    &format!(
                        "deleted with the change of another session, {}",
                        shown_held(before.get(&cell.id))
                    ),
                ),
                Err(_) => outcome.kept += 1,
            }
            continue;
        }
        match bench.save(&table, &edits).await {
            Ok(_) => gone.push(cell.id),
            Err(error) => outcome.refuse(
                case,
                &format!("{}: {error}", shown_held(before.get(&cell.id))),
            ),
        }
    }
    let after = bench.held(&table, case).await;
    for cell in &cells {
        match gone.contains(&cell.id) == after.contains_key(&cell.id) {
            true => outcome.lose(case, &format!("the row {} is not as it was said", cell.id)),
            false => outcome.kept += 1,
        }
    }
    outcome
}

/// The statements Show SQL writes, run by hand, write what the Save writes
async fn show_sql(bench: &Bench, case: &TypeCase, table: String) -> Outcome {
    let mut outcome = Outcome::default();
    bench.make_table(&table, case, false).await.unwrap();
    bench.fill(&table, case, true).await;
    let before = bench.held(&table, case).await;
    let mut written = Vec::new();
    for cell in bench.copied(&table, case).await {
        // WHY: the bytes of a long file are shown cut, with a word that says so
        let is_long = cell
            .edit
            .bytes
            .as_ref()
            .is_some_and(|bytes| bytes.len() > SHOWN_BYTES);
        if cell.is_read_only || is_long {
            outcome.kept += 1;
            continue;
        }
        let new = WRITTEN_FROM + cell.id;
        let sql = bench
            .driver
            .save_sql(&bench.place, &table, &insert_of(new, cell.edit))
            .await;
        let run = match sql {
            Ok(sql) => bench.run_as_new(&sql).await,
            Err(error) => Err(error),
        };
        match run {
            Ok(()) => written.push((new, cell.id)),
            Err(error) => outcome.refuse(
                case,
                &format!("{}: {error}", shown_held(before.get(&cell.id))),
            ),
        }
    }
    outcome.add(compare_copies(bench, case, &table, &written, &before).await);
    outcome
}

/// The rows of a table before and after they went through a file. retyped: SQLite named the column as one whose values
/// a CSV file gives another type, so their texts are compared
fn compare_rows(
    case: &TypeCase,
    before: &BTreeMap<i64, Held>,
    after: &BTreeMap<i64, Held>,
    retyped: bool,
) -> Outcome {
    let mut outcome = Outcome::default();
    for (id, held) in before {
        let found = after.get(id);
        let is_same = match (found, retyped) {
            (Some(found), false) => found.print == held.print,
            (Some(found), true) => is_same_text(held, found),
            (None, _) => false,
        };
        match is_same {
            true => outcome.kept += 1,
            false => outcome.lose(
                case,
                &format!(
                    "{} came back as {}",
                    shown_held(Some(held)),
                    shown_held(found)
                ),
            ),
        }
    }
    if after.len() > before.len() {
        outcome.lose(case, "more rows came back than went out");
    }
    outcome
}

/// The same text, or the same bytes (a blob that is a text: 0x616263 and abc)
fn is_same_text(first: &Held, second: &Held) -> bool {
    match (&first.text, &second.text) {
        (Some(first), Some(second)) => judge::is_same_loosely(first, second),
        (first, second) => first == second,
    }
}

/// A table exported as CSV and imported again
async fn csv_file(bench: &Bench, case: &TypeCase, table: String) -> Outcome {
    let mut outcome = Outcome::default();
    bench.make_table(&table, case, false).await.unwrap();
    bench.fill(&table, case, true).await;
    let before = bench.held(&table, case).await;
    let (file, retyped) = bench.export(&table, ExportFormat::Csv).await;
    bench.run(&table, &format!("DELETE FROM {table}")).await;
    if let Err(error) = bench.import(&table, &file).await {
        outcome.refuse(case, &error);
        return outcome;
    }
    let after = bench.held(&table, case).await;
    outcome.add(compare_rows(
        case,
        &before,
        &after,
        retyped.contains(&"v".to_string()),
    ));
    outcome
}

/// A table exported as SQL with its structure, dropped, and made again by the file
async fn sql_file(bench: &Bench, case: &TypeCase, table: String) -> Outcome {
    let mut outcome = Outcome::default();
    bench.make_table(&table, case, false).await.unwrap();
    bench.fill(&table, case, true).await;
    let before = bench.held(&table, case).await;
    let (file, _) = bench.export(&table, ExportFormat::SqlWithStructure).await;
    let sql = String::from_utf8(file).expect("an SQL file is UTF-8");
    bench.run(&table, &format!("DROP TABLE {table}")).await;
    if let Err(error) = bench.run_as_new(&sql).await {
        outcome.refuse(case, &error);
        return outcome;
    }
    let after = bench.held(&table, case).await;
    outcome.add(compare_rows(case, &before, &after, false));
    outcome
}

/// PostgreSQL: a print has the number of the type, and a type made again in another schema has another one
fn without_oid(bench: &Bench, held: &BTreeMap<i64, Held>) -> BTreeMap<i64, Held> {
    const OID: std::ops::Range<usize> = 8..16;
    let mut held = held.clone();
    if bench.kind == Kind::Postgres {
        for value in held.values_mut() {
            value.print.replace_range(OID, "");
        }
    }
    held
}

/// A file of the whole database read back: into a new database, then only its rows into the emptied table
async fn database_file(bench: &Bench, case: &TypeCase, table: String) -> Outcome {
    let mut outcome = Outcome::default();
    bench.make_table(&table, case, false).await.unwrap();
    bench.fill(&table, case, true).await;
    let before = bench.held(&table, case).await;
    match bench.new_database(&table).await {
        Ok(copy) => {
            let after = copy.held(&table, case).await;
            let (old, new) = (without_oid(bench, &before), without_oid(bench, &after));
            outcome.add(compare_rows(case, &old, &new, false));
            copy.driver.close_session(&table).await;
            copy.drop_database().await;
        }
        Err(error) => outcome.refuse(case, &error),
    }
    match bench.rows_again(&table).await {
        Ok(()) => {
            let after = bench.held(&table, case).await;
            outcome.add(compare_rows(case, &before, &after, false));
        }
        Err(error) => outcome.refuse(case, &error),
    }
    outcome
}

/// The rows of a SELECT of the SQL tab: exported as SQL and as CSV, and put back
async fn query_file(bench: &Bench, case: &TypeCase, table: String) -> Outcome {
    let mut outcome = Outcome::default();
    bench.make_table(&table, case, false).await.unwrap();
    bench.fill(&table, case, true).await;
    let before = bench.held(&table, case).await;
    let select = format!("SELECT id, v FROM {table} ORDER BY id");
    for format in [ExportFormat::Sql, ExportFormat::Csv] {
        let mut file = Vec::new();
        let exported = bench
            .driver
            .export_query("", &bench.place, &select, format, &mut file)
            .await;
        let retyped = match exported {
            Ok(exported) => exported.retyped.contains(&"v".to_string()),
            Err(error) => {
                outcome.refuse(case, &format!("{format:?}: {error}"));
                continue;
            }
        };
        bench.run(&table, &format!("DELETE FROM {table}")).await;
        let put_back = match format {
            ExportFormat::Csv => bench.import(&table, &file).await.map(|_| ()),
            _ => {
                bench
                    .run_as_new(&String::from_utf8(file).expect("UTF-8"))
                    .await
            }
        };
        if let Err(error) = put_back {
            outcome.refuse(case, &format!("{format:?}: {error}"));
        } else {
            let after = bench.held(&table, case).await;
            outcome.add(compare_rows(case, &before, &after, retyped));
        }
        bench.run(&table, &format!("DELETE FROM {table}")).await;
        bench.fill(&table, case, true).await;
    }
    outcome
}

/// The results of the SQL tab: a statement with a FLOAT is read another way (mysql_exact.rs), and shows the same texts
async fn with_float(bench: &Bench, case: &TypeCase, table: String) -> Outcome {
    let mut outcome = Outcome::default();
    bench.make_table(&table, case, false).await.unwrap();
    bench
        .run(
            &table,
            &format!("ALTER TABLE {table} ADD COLUMN f FLOAT NULL"),
        )
        .await;
    bench.fill(&table, case, true).await;
    let read = async |columns: &str| {
        let sql = format!("SELECT {columns} FROM {table} ORDER BY id");
        let run = bench
            .driver
            .run_query(&bench.place, &sql, true)
            .await
            .unwrap();
        assert!(run.error.is_none(), "{:?}", run.error);
        run.results[0].rows.clone()
    };
    for (plain, exact) in read("id, v").await.iter().zip(read("id, v, f").await) {
        let is_single = case.form == Form::Single;
        match plain[1] == exact[1] || is_single {
            true => outcome.kept += 1,
            false => outcome.lose(case, &format!("{:?} became {:?}", plain[1], exact[1])),
        }
    }
    outcome
}

/// A column with a default, written again with another comment: its values and its default stay
async fn rewrite(bench: &Bench, case: &TypeCase, table: String) -> Outcome {
    let mut outcome = Outcome::default();
    for value in &case.values {
        bench
            .run(&table, &format!("DROP TABLE IF EXISTS {table}"))
            .await;
        let make = format!(
            "CREATE TABLE {table} (id BIGINT NOT NULL PRIMARY KEY, v {} DEFAULT {value})",
            case.sql
        );
        // WHY: not every type takes a default, and not every value is one
        if bench.try_run(&table, &make).await.is_err() {
            continue;
        }
        bench
            .run(&table, &format!("INSERT INTO {table} (id) VALUES (1)"))
            .await;
        let mut structure = bench
            .driver
            .table_structure(&bench.place, &table)
            .await
            .unwrap();
        let place = structure
            .columns
            .iter()
            .position(|column| column.name == "v");
        let detail = structure.columns.swap_remove(place.expect("v"));
        let Some(mut definition) = detail.definition else {
            outcome.kept += 1;
            continue;
        };
        definition.comment = "a new comment".to_string();
        let change = SchemaChange::ChangeColumn {
            name: "v".to_string(),
            column: definition,
        };
        if let Err(error) = bench
            .driver
            .change_schema(&bench.place, &table, &change)
            .await
        {
            outcome.refuse(case, &format!("{value}: {error}"));
            continue;
        }
        bench
            .run(&table, &format!("INSERT INTO {table} (id) VALUES (2)"))
            .await;
        let held = bench.held(&table, case).await;
        match held.get(&1) == held.get(&2) {
            true => outcome.kept += 1,
            false => outcome.lose(
                case,
                &format!(
                    "the default {} became {}",
                    shown_held(held.get(&1)),
                    shown_held(held.get(&2))
                ),
            ),
        }
    }
    outcome
}

/// What a column holds after a text was written into it: the text, or nothing (it was refused)
async fn compare_typed(
    bench: &Bench,
    case: &TypeCase,
    table: &str,
    written: &[(i64, &str)],
) -> Outcome {
    let mut outcome = Outcome::default();
    let after = bench.held(table, case).await;
    for (id, text) in written {
        let held = after.get(id);
        let kept = held.and_then(|held| held.text.as_deref());
        // WHY: an empty field of a number or a date is a NULL in a file
        let is_kept = match kept {
            Some(kept) => judge::is_same(case.form, text, kept),
            None => held.is_some() && text.trim().is_empty(),
        };
        match is_kept {
            true => outcome.kept += 1,
            false => outcome.lose(
                case,
                &format!("{} became {}", shown(text), shown_held(held)),
            ),
        }
    }
    outcome
}

/// Every text typed into a cell of every type (the check of Rust, not the one the page does before it)
async fn typed(bench: &Bench, case: &TypeCase, table: String) -> Outcome {
    let mut outcome = Outcome::default();
    bench.make_table(&table, case, false).await.unwrap();
    let mut written = Vec::new();
    for (place, text) in TYPED.iter().enumerate() {
        let id = place as i64 + 1;
        let cell = CellEdit {
            column: "v".to_string(),
            value: Some(text.to_string()),
            ..Default::default()
        };
        match bench.save(&table, &insert_of(id, cell)).await {
            Ok(_) => written.push((id, *text)),
            Err(error) => outcome.refuse(case, &format!("{}: {error}", shown(text))),
        }
    }
    outcome.add(compare_typed(bench, case, &table, &written).await);
    outcome
}

/// Every text in a CSV file, imported into a column of every type
async fn typed_csv(bench: &Bench, case: &TypeCase, table: String) -> Outcome {
    let mut outcome = Outcome::default();
    bench.make_table(&table, case, false).await.unwrap();
    let mut written = Vec::new();
    for (place, text) in TYPED.iter().enumerate() {
        let id = place as i64 + 1;
        match bench.import(&table, &csv_of(id, text)).await {
            Ok(_) => written.push((id, *text)),
            Err(error) => outcome.refuse(case, &format!("{}: {error}", shown(text))),
        }
    }
    outcome.add(compare_typed(bench, case, &table, &written).await);
    outcome
}

/// Every text as the default of a new column: the row that is there takes it
async fn default(bench: &Bench, case: &TypeCase, table: String) -> Outcome {
    let mut outcome = Outcome::default();
    bench.make_table(&table, case, false).await.unwrap();
    let structure = bench
        .driver
        .table_structure(&bench.place, &table)
        .await
        .unwrap();
    let detail = structure
        .columns
        .iter()
        .find(|column| column.name == "v")
        .expect("v");
    let Some(definition) = detail.definition.clone() else {
        outcome.kept += 1;
        return outcome;
    };
    let mut definition = definition;
    definition.is_nullable = true;
    for text in TYPED {
        definition.default = ColumnDefault::Text(text.to_string());
        let run = async |sql: String| bench.run(&table, &sql).await;
        run(format!("DROP TABLE {table}")).await;
        run(format!(
            "CREATE TABLE {table} (id INTEGER NOT NULL PRIMARY KEY) {}",
            case.suffix
        ))
        .await;
        let change = SchemaChange::AddColumn {
            column: definition.clone(),
            after: None,
        };
        let changed = bench
            .driver
            .change_schema(&bench.place, &table, &change)
            .await;
        if let Err(error) = changed {
            outcome.refuse(case, &format!("{}: {error}", shown(text)));
            continue;
        }
        // WHY an error of this one is a lost value: every new row would fail
        if let Err(error) = bench
            .try_run(&table, &format!("INSERT INTO {table} (id) VALUES (1)"))
            .await
        {
            outcome.lose(
                case,
                &format!(
                    "the default {} is taken, and a new row fails: {error}",
                    shown(text)
                ),
            );
            continue;
        }
        outcome.add(compare_typed(bench, case, &table, &[(1, text)]).await);
    }
    outcome
}

/// A row found by its key: an UPDATE and a DELETE of the row the page shows touch that row alone
async fn key(bench: &Bench, case: &TypeCase, table: String) -> Outcome {
    let mut outcome = Outcome::default();
    // WHY: MySQL has no key on a TEXT or a BLOB without a length, and a JSON or a point is no key
    if bench.make_table(&table, case, true).await.is_err() {
        return outcome;
    }
    bench.fill(&table, case, false).await;
    let before = bench.held(&table, case).await;
    let page = bench.page(&table, "").await.unwrap();
    if !page.info.can_edit {
        return outcome;
    }
    let place_of = |name: &String| {
        page.info
            .columns
            .iter()
            .position(|column| &column.name == name)
    };
    let key_places: Vec<usize> = page.info.key.iter().filter_map(place_of).collect();
    let id_place = place_of(&"id".to_string()).expect("id");
    for (number, row) in page.rows.iter().enumerate() {
        let key: Vec<Option<String>> = key_places
            .iter()
            .map(|place| text_of(&row[*place]))
            .collect();
        let is_binary =
            |place: &usize| matches!(row[*place], ozden_db_core::CellValue::Binary { .. });
        if key_places.iter().any(is_binary) {
            continue;
        }
        let id: i64 = text_of(&row[id_place])
            .expect("an id")
            .parse()
            .expect("an id");
        let new_id = WRITTEN_FROM + number as i64;
        let what = shown_held(before.get(&id));
        let cell_of = |value: i64| CellEdit {
            column: "id".to_string(),
            value: Some(value.to_string()),
            ..Default::default()
        };
        let old = page
            .info
            .columns
            .iter()
            .zip(row)
            .map(|(column, value)| read_cell(&column.name, value))
            .collect();
        let update = TableEdits {
            updates: vec![ozden_db_core::RowChange {
                key: key.clone(),
                values: vec![cell_of(new_id)],
                old,
            }],
            ..Default::default()
        };
        let rows_before = bench.held(&table, case).await;
        if let Err(error) = bench.save(&table, &update).await {
            outcome.refuse(case, &format!("the row of {what}: {error}"));
            continue;
        }
        let mut wanted = rows_before.clone();
        let moved = wanted.remove(&id).expect("the row");
        wanted.insert(new_id, moved);
        let after = bench.held(&table, case).await;
        match after == wanted {
            true => outcome.kept += 1,
            false => outcome.lose(
                case,
                &format!("the UPDATE of the row of {what} changed another one"),
            ),
        }
        let delete = TableEdits {
            deletes: vec![key],
            ..Default::default()
        };
        let deleted = bench.save(&table, &delete).await;
        wanted.remove(&new_id);
        match deleted {
            Err(error) => outcome.refuse(case, &format!("the delete of {what}: {error}")),
            Ok(_) if bench.held(&table, case).await == wanted => outcome.kept += 1,
            Ok(_) => outcome.lose(
                case,
                &format!("the DELETE of the row of {what} deleted another one"),
            ),
        }
    }
    outcome
}

/// "Filter by this value" and the link of a foreign key: the rows they show have the value, and the row it was taken
/// from is one of them
async fn filter(bench: &Bench, case: &TypeCase, table: String) -> Outcome {
    let mut outcome = Outcome::default();
    bench.make_table(&table, case, false).await.unwrap();
    bench.fill(&table, case, true).await;
    let held = bench.held(&table, case).await;
    let page = bench.page(&table, "").await.unwrap();
    for row in &page.rows {
        let id: i64 = text_of(&row[0]).expect("an id").parse().expect("an id");
        let what = shown_held(held.get(&id));
        let by_value = bench
            .driver
            .value_filter("", "v", &page.info.columns[1].type_name, &row[1]);
        let by_link = bench.driver.row_filter(&["v".to_string()], &row[1..2]);
        let is_linked = may_be_linked(bench.kind, case, held.get(&id));
        for (name, condition) in [("value_filter", by_value), ("row_filter", by_link)] {
            let Ok(condition) = condition else { continue };
            if name == "row_filter" && !is_linked {
                continue;
            }
            match bench.page(&table, &condition).await {
                Err(error) => outcome.refuse(case, &format!("{name} of {what}: {error}")),
                Ok(found) => {
                    let has_row = found.rows.iter().any(|found| found[0] == row[0]);
                    match has_row {
                        true => outcome.kept += 1,
                        false => outcome
                            .lose(case, &format!("{name} of {what} does not show its own row")),
                    }
                }
            }
        }
    }
    outcome
}

/// The conditions of the window of the WHERE: what they ask of a value of a row finds that row, or does not, as their
/// words say; the text they are written in is read back into the same condition; the list of the values of the column
/// finds every row that has one
async fn conditions(bench: &Bench, case: &TypeCase, table: String) -> Outcome {
    let mut outcome = Outcome::default();
    bench.make_table(&table, case, false).await.unwrap();
    bench.fill(&table, case, true).await;
    let held = bench.held(&table, case).await;
    let page = bench.page(&table, "").await.unwrap();
    let columns = [FilterColumn {
        name: "v".to_string(),
        kind: page.info.columns[1].kind.clone(),
        type_name: page.info.columns[1].type_name.clone(),
        base_type: page.info.columns[1].base_type.clone(),
    }];
    for row in &page.rows {
        let CellValue::Text(value) = &row[1] else {
            continue;
        };
        let id: i64 = text_of(&row[0]).expect("an id").parse().expect("an id");
        for (ask, finds) in ASKED {
            let count = if *ask == FilterAsk::Between { 2 } else { 1 };
            let asked = FilterRow {
                column: "v".to_string(),
                ask: *ask,
                values: vec![value.clone(); count],
                ..Default::default()
            };
            let what = format!("{ask:?} {}", shown_held(held.get(&id)));
            let written = bench
                .driver
                .filter_text(&columns, std::slice::from_ref(&asked));
            if !written.errors[0].is_empty() {
                // What the window does not offer for this kind of column, or of this text
                let is_right = written.errors[0].contains("is not asked of")
                    || (value.is_empty() && written.errors[0].contains("needs its value"));
                if !is_right {
                    outcome.refuse(case, &format!("{what}: {}", written.errors[0]));
                }
                continue;
            }
            // WHY: LIKE of SQLite reads a real in 15 digits, the grid shows it whole
            let is_part = matches!(
                ask,
                FilterAsk::Contains | FilterAsk::StartsWith | FilterAsk::EndsWith
            );
            if is_part
                && held
                    .get(&id)
                    .is_some_and(|held| held.print.starts_with("real "))
            {
                continue;
            }
            match bench.page(&table, &written.filter).await {
                Err(error) => outcome.refuse(case, &format!("{what}: {error}")),
                Ok(found) if found.rows.iter().any(|one| one[0] == row[0]) == *finds => {
                    outcome.kept += 1;
                }
                Ok(_) => outcome.lose(case, &format!("{what}: wrong rows: {}", written.filter)),
            }
            let read = bench.driver.filter_rows(&columns, &written.filter);
            // (a list of one value not in it is "not equal")
            let is_same = match (ask, read.as_slice()) {
                (FilterAsk::NotInList, [one]) if one.ask == FilterAsk::NotEquals => {
                    one.values == asked.values
                }
                (_, read) => read == [asked],
            };
            if !is_same {
                outcome.lose(case, &format!("{what}: read back as {read:?}"));
            }
        }
    }
    let request = ValuesRequest {
        database: bench.place.clone(),
        table: table.clone(),
        column: "v".to_string(),
        search: String::new(),
        limit: 200,
        cancel_key: String::new(),
    };
    let listed = match bench.driver.column_values(&request).await {
        Ok(listed) => listed.values,
        Err(error) if error.contains("are not listed") => return outcome,
        Err(error) => {
            outcome.refuse(case, &format!("the values of the column: {error}"));
            return outcome;
        }
    };
    let written = bench.driver.filter_text(
        &columns,
        &[FilterRow {
            column: "v".to_string(),
            ask: FilterAsk::InList,
            values: listed.clone(),
            ..Default::default()
        }],
    );
    if written.filter.is_empty() {
        return outcome;
    }
    // (bytes in a column of texts are in no list, and neither is a text over 64 KB of MySQL)
    let is_listed =
        |cell: &CellValue| matches!(cell, CellValue::Text(text) if text.len() < 1 << 16);
    let with_value = page.rows.iter().filter(|row| is_listed(&row[1]));
    match bench.page(&table, &written.filter).await {
        Err(error) => outcome.refuse(case, &format!("the list {listed:?}: {error}")),
        Ok(found) if found.rows.len() == with_value.count() => outcome.kept += 1,
        Ok(_) => outcome.lose(
            case,
            &format!("a row is missing: the list {}", written.filter),
        ),
    }
    outcome
}

/// A new type of a column: the values are the same in it, or the change is refused and nothing is changed
async fn new_type(bench: &Bench, case: &TypeCase, table: String) -> Outcome {
    let mut outcome = Outcome::default();
    let types = bench.types();
    let everything: Vec<usize> = (0..case.values.len()).collect();
    for target in types.iter().filter(|target| target.sql != case.sql) {
        // All the values first; when they are refused, each one alone (one that does not fit hides the others)
        let refused = change_type(bench, case, target, &table, &everything, &mut outcome).await;
        if refused && everything.len() > 1 {
            for place in &everything {
                change_type(bench, case, target, &table, &[*place], &mut outcome).await;
            }
        }
    }
    outcome
}

/// true: the change was refused (and the table stayed as it was)
async fn change_type(
    bench: &Bench,
    case: &TypeCase,
    target: &TypeCase,
    table: &str,
    places: &[usize],
    outcome: &mut Outcome,
) -> bool {
    let chosen = TypeCase {
        sql: case.sql,
        form: case.form,
        values: places.iter().map(|place| case.values[*place]).collect(),
        suffix: case.suffix,
    };
    bench.make_table(table, case, false).await.unwrap();
    bench.fill(table, &chosen, true).await;
    let before = bench.held(table, case).await;
    let structure = bench
        .driver
        .table_structure(&bench.place, table)
        .await
        .unwrap();
    let detail = structure
        .columns
        .iter()
        .find(|column| column.name == "v")
        .expect("v");
    let Some(mut definition) = detail.definition.clone() else {
        outcome.refuse(
            case,
            &format!("the column is locked: {}", detail.locked_reason),
        );
        return false;
    };
    let words = target
        .sql
        .split(" character set ")
        .next()
        .unwrap_or(target.sql);
    definition.type_name = words.split(" collate ").next().unwrap_or(words).to_string();
    // WHY: the dialog sends the character set of a text only with a text
    if !matches!(
        target.form,
        Form::Text | Form::PaddedText | Form::Choice | Form::Set
    ) {
        definition.charset = String::new();
        definition.collation = String::new();
    }
    let change = SchemaChange::ChangeColumn {
        name: "v".to_string(),
        column: definition,
    };
    let changed = bench
        .driver
        .change_schema(&bench.place, table, &change)
        .await;
    if let Err(error) = changed {
        outcome.refuse(case, &format!("to {}: {error}", target.sql));
        if bench.held(table, case).await != before {
            outcome.lose(
                case,
                &format!(
                    "to {}: refused, and the values changed all the same",
                    target.sql
                ),
            );
        }
        return true;
    }
    let after = bench.held(table, target).await;
    for (id, held) in &before {
        let found = after.get(id);
        let is_same = match (&held.text, found.map(|found| &found.text)) {
            (None, Some(None)) => true,
            (Some(text), Some(Some(kept))) => {
                judge::is_same_in(case.form, target.form, text, kept)
                    || RIGHT_CASTS.contains(&(case.sql, target.sql))
            }
            _ => false,
        };
        match is_same {
            true => outcome.kept += 1,
            false => outcome.lose(
                case,
                &format!(
                    "to {}: {} became {}",
                    target.sql,
                    shown_held(Some(held)),
                    shown_held(found)
                ),
            ),
        }
    }
    false
}

// Every path on every kind: a test of its own, so a failed one names what it is about
macro_rules! paths {
    ($($module:ident $kind:expr => { $($name:ident $may_refuse:literal),* $(,)? })*) => {
        $(mod $module {
            $(#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
            async fn $name() {
                super::check_path($kind, stringify!($name), $may_refuse, super::$name).await;
            })*
        })*
    };
}

paths! {
    mysql crate::Kind::MySql => {
        save false, delete false, show_sql false, csv_file false, sql_file false, query_file false, database_file false, typed true, typed_csv true,
        default true, key false, filter false, conditions false, new_type true, rewrite true, with_float false,
    }
    postgres crate::Kind::Postgres => {
        save false, delete false, show_sql false, csv_file false, sql_file false, query_file false, database_file false, typed true, typed_csv true,
        default true, key false, filter false, conditions false, new_type true, rewrite true,
    }
    sqlite crate::Kind::Sqlite => {
        save false, delete false, show_sql false, csv_file false, sql_file false, query_file false, database_file false, typed true, typed_csv true,
        default true, key false, filter false, conditions false,
    }
}
