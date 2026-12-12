// Bismillah
//
// pg_restore.rs - Ozden DB v0.4
// A FILE OF A WHOLE SCHEMA INTO A POSTGRESQL DATABASE (restore.rs has the rules). The structure is a part of a transaction
// here, so everything is in one: an error or a Stop leaves nothing. WHY each statement goes as the extended protocol
// sends it: the server takes only one statement so, never a second one after a ";".
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::doubt::IMPORT_IN_DOUBT_TEXT;
use crate::dump::{
    list_names, DumpContent, DumpPart, Progress, COLUMNS_PART, EXTENSION_PART, ROWS_PART,
};
use crate::pg_dump::{is_same_type, read_column_types, read_schema_oid};
use crate::pg_schema::{check_name, read_default_sequences, read_own_sequences, OwnSequence};
use crate::postgres::{describe, quote, SAME_TEXT_IN_ANY_SESSION};
use crate::restore::{
    check_columns, check_part, named, note_triggers, stopped_at, unnamed, DatabaseImported,
    ImportFile, PartRule,
};
use crate::sqlite::in_place;
use crate::DbResult;
use std::path::Path;
use tokio_postgres::error::SqlState;
use tokio_postgres::Client;

const KIND: &str = "postgres";
const RULES: &[PartRule] = &[
    named(EXTENSION_PART, &["CREATE EXTENSION IF NOT EXISTS "]),
    unnamed("collation", &["CREATE COLLATION "]),
    unnamed("type", &["CREATE TYPE ", "CREATE DOMAIN "]),
    unnamed(
        "function",
        &[
            "CREATE OR REPLACE FUNCTION ",
            "CREATE OR REPLACE PROCEDURE ",
        ],
    ),
    named("sequence", &["CREATE SEQUENCE "]),
    named("table", &["CREATE TABLE ", "CREATE UNLOGGED TABLE "]),
    named("partition", &["CREATE TABLE ", "CREATE UNLOGGED TABLE "]),
    named("attach", &["ALTER TABLE "]),
    named("view", &["CREATE VIEW ", "CREATE MATERIALIZED VIEW "]),
    named(ROWS_PART, &["INSERT INTO "]),
    named("refresh", &["REFRESH MATERIALIZED VIEW "]),
    named("owner", &["ALTER SEQUENCE "]),
    unnamed("constraint", &["ALTER TABLE "]),
    unnamed("index", &["CREATE INDEX ", "CREATE UNIQUE INDEX "]),
    unnamed("key", &["ALTER TABLE "]),
    unnamed("statistics", &["CREATE STATISTICS "]),
    unnamed("rule", &["CREATE RULE ", "ALTER TABLE "]),
    unnamed(
        "trigger",
        &[
            "CREATE TRIGGER ",
            "CREATE CONSTRAINT TRIGGER ",
            "ALTER TABLE ",
        ],
    ),
    named("security", &["ALTER TABLE "]),
    unnamed("policy", &["CREATE POLICY "]),
    unnamed("number", &["SELECT setval("]),
    unnamed("comment", &["COMMENT ON "]),
];
/// The rows of a table that points at itself wait in it (of the transaction, gone at its end)
const WAITING_TABLE: &str = "pg_temp.ozden_db_rows";
const ALWAYS_WORDS: &str = " OVERRIDING SYSTEM VALUE";

pub(crate) fn open_file<'a>(file: &Path, progress: &'a Progress) -> DbResult<ImportFile<'a>> {
    in_place(|| ImportFile::open(file, KIND, progress, |part| check_part(part, RULES, '"')))
}

/// Writes the file into a new schema, or its rows into the tables of one that is there
pub(crate) async fn import_file(
    client: &Client,
    schema: &str,
    mut opened: ImportFile<'_>,
) -> DbResult<DatabaseImported> {
    check_name(schema, "schema")?;
    client.batch_execute("BEGIN").await.map_err(describe)?;
    let filled = match opened.head().content {
        DumpContent::Rows => fill_tables(client, schema, &mut opened).await,
        _ => fill_schema(client, schema, &mut opened).await,
    };
    let ended = match filled {
        Ok(notes) => match client.batch_execute("COMMIT").await {
            Err(error) if error.as_db_error().is_none() => {
                opened.progress.leaves(IMPORT_IN_DOUBT_TEXT);
                return Err(IMPORT_IN_DOUBT_TEXT.to_string());
            }
            ended => ended.map(|()| notes).map_err(describe),
        },
        Err(error) => {
            let _ = client.batch_execute("ROLLBACK").await;
            Err(error)
        }
    };
    match ended {
        Ok(notes) => Ok(opened.finish(notes)),
        Err(error) => Err(format!("{error}\n\nNothing is imported.")),
    }
}

/// The settings the file was written for. WHY no check of the bodies: a function may read a table that comes after it
async fn open_session(client: &Client, places: &[String]) -> DbResult<()> {
    client
        .batch_execute(&format!(
            "{SAME_TEXT_IN_ANY_SESSION}; SET LOCAL TimeZone = 'UTC'; SET LOCAL check_function_bodies = off; \
             SET LOCAL standard_conforming_strings = on; SET LOCAL xmloption = content; SET LOCAL statement_timeout = 0; \
             SET LOCAL search_path TO {}",
            places.join(", ")
        ))
        .await
        .map_err(describe)
}

/// The schema, then the ones its extensions are in: the types of the file are written without their schema. WHY pg_temp at
/// the end: without it, PostgreSQL looks there first, and a table may have the name of the one the rows wait in
fn search_path(schema: &str, extensions: &[(String, String)]) -> Vec<String> {
    let mut places = vec![quote(schema)];
    for (_, place) in extensions {
        let place = quote(place);
        if !places.contains(&place) {
            places.push(place);
        }
    }
    places.push("pg_temp".to_string());
    places
}

/// The extensions of the database: (its name, the schema it is in)
async fn read_extensions(client: &Client) -> DbResult<Vec<(String, String)>> {
    let rows = client
        .query(
            "SELECT e.extname::text, n.nspname::text FROM pg_extension e JOIN pg_namespace n ON n.oid = e.extnamespace \
             WHERE n.nspname <> 'pg_catalog' ORDER BY e.extname",
            &[],
        )
        .await
        .map_err(describe)?;
    Ok(rows.iter().map(|row| (row.get(0), row.get(1))).collect())
}

async fn run(client: &Client, part: &DumpPart, opened: &mut ImportFile<'_>) -> DbResult<()> {
    let rows = client
        .execute(&part.statement, &[])
        .await
        .map_err(|error| stopped_at(part, &describe(error)))?;
    if part.part == ROWS_PART {
        opened
            .wrote(part, rows)
            .map_err(|error| stopped_at(part, &error))?;
    }
    Ok(())
}

// *** A NEW SCHEMA

/// Returns the notes
async fn fill_schema(
    client: &Client,
    schema: &str,
    opened: &mut ImportFile<'_>,
) -> DbResult<Vec<String>> {
    // (by its name: the ones in pg_catalog too)
    let mut extensions = read_extensions(client).await?;
    let needed = opened.names_of(EXTENSION_PART);
    check_extensions(client, &needed).await?;
    extensions.retain(|(name, _)| needed.contains(name));
    let is_searched = searches(client, schema).await?;
    client
        .batch_execute(&format!("CREATE SCHEMA {}", quote(schema)))
        .await
        .map_err(|error| match error.code() {
            Some(&SqlState::DUPLICATE_SCHEMA) => format!(
                "There is a schema {schema} already, and an import never writes over one: choose another name."
            ),
            _ => describe(error),
        })?;
    open_session(client, &search_path(schema, &extensions)).await?;
    while let Some(part) = opened.next_part()? {
        if part.part != EXTENSION_PART {
            run(client, &part, opened).await?;
        }
    }
    let mut notes = Vec::new();
    if !is_searched && !opened.names_of("function").is_empty() {
        notes.push(format!(
            "The functions of {schema} look for their tables in the search_path of the session, as before: {schema} is not \
             in the one a new session of this server gets. The SQL tab of {schema} has it; another program needs SET \
             search_path TO {}.",
            quote(schema)
        ));
    }
    Ok(notes)
}

/// WHY not made here: an extension is of the whole database, and it may need an administrator
async fn check_extensions(client: &Client, needed: &[String]) -> DbResult<()> {
    let rows = client
        .query(
            "SELECT n FROM unnest($1::text[]) AS n WHERE n NOT IN (SELECT extname::text FROM pg_extension)",
            &[&needed],
        )
        .await
        .map_err(describe)?;
    let missing: Vec<String> = rows.iter().map(|row| row.get(0)).collect();
    if missing.is_empty() {
        return Ok(());
    }
    let statements: Vec<String> = missing
        .iter()
        .map(|name| format!("CREATE EXTENSION {};", quote(name)))
        .collect();
    Err(format!(
        "The file needs {} {}, which this database does not have. Run this in the SQL tab first (its user may need to be \
         an administrator):\n{}",
        if missing.len() == 1 { "the extension" } else { "the extensions" },
        list_names(&missing),
        statements.join("\n")
    ))
}

/// true: a new session finds the things of the schema without its name
async fn searches(client: &Client, schema: &str) -> DbResult<bool> {
    let row = client
        .query_one(
            "SELECT $1::text = ANY(SELECT trim(both '\" ' FROM s) FROM \
                    regexp_split_to_table(current_setting('search_path'), ',') s)",
            &[&schema],
        )
        .await
        .map_err(describe)?;
    Ok(row.get(0))
}

// *** ONLY THE ROWS

/// A table the rows go into
struct Target {
    oid: u32,
    name: String,
    /// The columns the file has, as the statements write them: "\"id\", \"name\""
    columns: String,
    names: Vec<String>,
    /// A key of it points at its own rows
    points_at_itself: bool,
}

/// Returns the notes
async fn fill_tables(
    client: &Client,
    schema: &str,
    opened: &mut ImportFile<'_>,
) -> DbResult<Vec<String>> {
    let extensions = read_extensions(client).await?;
    open_session(client, &search_path(schema, &extensions)).await?;
    let targets = read_targets(client, schema, opened).await?;
    let oids: Vec<u32> = targets.iter().map(|target| target.oid).collect();
    let rules = read_rules(client, &oids).await?;
    let mut waiting: Option<Waiting> = None;
    while let Some(part) = opened.next_part()? {
        if part.part == COLUMNS_PART {
            continue;
        }
        if waiting
            .as_ref()
            .is_some_and(|waiting| waiting.table != part.name)
        {
            give(client, &targets, waiting.take()).await?;
        }
        let target = targets.iter().find(|target| target.name == part.name);
        match target.filter(|target| target.points_at_itself) {
            None => run(client, &part, opened).await?,
            Some(target) => hold(client, target, part, &mut waiting, opened).await?,
        }
    }
    give(client, &targets, waiting.take()).await?;
    // WHY here: a sequence does not go back with the transaction, so the keys that wait for its end are checked before one
    // is moved
    client
        .batch_execute("SET CONSTRAINTS ALL IMMEDIATE")
        .await
        .map_err(describe)?;
    let mut notes = Vec::new();
    for target in &targets {
        move_numbers(client, target, &mut notes).await?;
    }
    note_triggers(&read_triggers(client, &oids).await?, &mut notes);
    if !rules.is_empty() {
        notes.push(format!(
            "The rules of the tables ran for the new rows: {}.",
            list_names(&rules)
        ));
    }
    Ok(notes)
}

async fn read_targets(
    client: &Client,
    schema: &str,
    opened: &ImportFile<'_>,
) -> DbResult<Vec<Target>> {
    let schema_oid = read_schema_oid(client, schema).await?;
    let mut targets = Vec::new();
    for (name, in_file) in &opened.columns {
        let rows = client
            .query(
                "SELECT c.oid, EXISTS (SELECT 1 FROM pg_constraint n WHERE n.conrelid = c.oid AND n.contype = 'f' \
                        AND n.confrelid = c.oid) \
                 FROM pg_class c WHERE c.relnamespace = $1 AND c.relname = $2 AND c.relkind IN ('r', 'p')",
                &[&schema_oid, name],
            )
            .await
            .map_err(describe)?;
        let Some(row) = rows.first() else {
            check_columns(name, in_file, None, is_same_type)?;
            continue;
        };
        let here = read_column_types(client, row.get(0)).await?;
        check_columns(name, in_file, Some(&here), is_same_type)?;
        let names: Vec<String> = in_file.iter().map(|(name, _)| name.clone()).collect();
        let quoted: Vec<String> = names.iter().map(|name| quote(name)).collect();
        targets.push(Target {
            oid: row.get(0),
            name: name.clone(),
            columns: quoted.join(", "),
            names,
            points_at_itself: row.get(1),
        });
    }
    Ok(targets)
}

/// The rows of a table that points at itself, before they go into it. WHY: the server checks a key after each statement,
/// and a row may point at one of a later statement
struct Waiting {
    table: String,
    rows: u64,
    is_always: bool,
}

async fn hold(
    client: &Client,
    target: &Target,
    mut part: DumpPart,
    waiting: &mut Option<Waiting>,
    opened: &mut ImportFile<'_>,
) -> DbResult<()> {
    let start = format!("INSERT INTO {}", quote(&target.name));
    let Some(rest) = part.statement.strip_prefix(&start) else {
        return Err(crate::restore::refused(&part));
    };
    let held = waiting.get_or_insert_with(|| Waiting {
        table: target.name.clone(),
        rows: 0,
        is_always: rest
            .strip_prefix(&format!(" ({})", target.columns))
            .is_some_and(|rest| rest.starts_with(ALWAYS_WORDS)),
    });
    if held.rows == 0 {
        client
            .batch_execute(&format!(
                "DROP TABLE IF EXISTS {WAITING_TABLE}; CREATE TEMPORARY TABLE ozden_db_rows ON COMMIT DROP AS \
                 SELECT {} FROM {} WITH NO DATA",
                target.columns,
                quote(&target.name)
            ))
            .await
            .map_err(describe)?;
    }
    part.statement = format!("INSERT INTO {WAITING_TABLE}{rest}");
    held.rows += part.rows;
    run(client, &part, opened).await
}

/// Writes the rows that wait into their table, in one statement
async fn give(client: &Client, targets: &[Target], waiting: Option<Waiting>) -> DbResult<()> {
    let Some(waiting) = waiting else {
        return Ok(());
    };
    let Some(target) = targets.iter().find(|target| target.name == waiting.table) else {
        return Ok(());
    };
    let always = if waiting.is_always { ALWAYS_WORDS } else { "" };
    let sql = format!(
        "INSERT INTO {} ({}){always} SELECT {} FROM {WAITING_TABLE}",
        quote(&target.name),
        target.columns,
        target.columns
    );
    let rows = client.execute(&sql, &[]).await.map_err(|error| {
        format!(
            "The import stopped at the rows of {}: {}",
            target.name,
            describe(error)
        )
    })?;
    if rows != waiting.rows {
        return Err(format!(
            "The import stopped at the rows of {}: {rows} of {} rows were written: something in the table (a trigger, a \
             rule) left the others out.",
            target.name, waiting.rows
        ));
    }
    Ok(())
}

/// The next number of a column is after the biggest one of the new rows. WHY: PostgreSQL does not look at a number that is
/// given, so the next new row would meet one that is there
async fn move_numbers(client: &Client, target: &Target, notes: &mut Vec<String>) -> DbResult<()> {
    let mut sequences: Vec<OwnSequence> = read_own_sequences(client, target.oid).await?;
    for (sequence, is_number) in read_default_sequences(client, target.oid).await? {
        if is_number {
            sequences.push(sequence);
        } else if target.names.contains(&sequence.column) {
            notes.push(format!(
                "The default of {} of {} makes its value with the sequence {}, which is where it was: see that its next number \
                 is not one of the new rows.",
                sequence.column, target.name, sequence.name
            ));
        }
    }
    for sequence in sequences {
        if !target.names.contains(&sequence.column) || !sequence.grows() {
            continue;
        }
        let place = sequence.target();
        let sql = format!(
            "SELECT setval(s.oid::regclass, m.biggest) \
             FROM (SELECT max({})::bigint AS biggest FROM {}) m, (SELECT last_value, is_called FROM {place}) l, \
                  (SELECT {}::oid AS oid) s \
             WHERE has_sequence_privilege(s.oid, 'UPDATE') \
                   AND (m.biggest > l.last_value OR (m.biggest = l.last_value AND NOT l.is_called))",
            quote(&sequence.column),
            quote(&target.name),
            sequence.oid
        );
        client.execute(&sql, &[]).await.map_err(describe)?;
    }
    Ok(())
}

/// The rules that run beside an INSERT into the tables (ev_type 3). Err: one that runs in place of it, so the rows would go
/// to another table, or nowhere, and be counted as written
async fn read_rules(client: &Client, tables: &[u32]) -> DbResult<Vec<String>> {
    let rows = client
        .query(
            "SELECT r.rulename::text, c.relname::text, r.is_instead FROM pg_rewrite r JOIN pg_class c ON c.oid = r.ev_class \
             WHERE r.ev_class = ANY($1) AND r.ev_type = '3' AND r.ev_enabled IN ('O', 'A') ORDER BY 2, 1",
            &[&tables],
        )
        .await
        .map_err(describe)?;
    if let Some(row) = rows.iter().find(|row| row.get(2)) {
        let (rule, table): (String, String) = (row.get(0), row.get(1));
        return Err(format!(
            "The table {table} has the rule {rule}, which does something else in place of a new row: the rows of the file \
             would not be in it. Switch it off first: ALTER TABLE {} DISABLE RULE {};",
            quote(&table),
            quote(&rule)
        ));
    }
    Ok(rows.iter().map(|row| row.get(0)).collect())
}

/// The triggers of the tables that ran for the new rows (4: the bit of INSERT)
async fn read_triggers(client: &Client, tables: &[u32]) -> DbResult<Vec<String>> {
    let rows = client
        .query(
            "SELECT DISTINCT tgname::text FROM pg_trigger WHERE tgrelid = ANY($1) AND NOT tgisinternal \
             AND tgenabled IN ('O', 'A') AND (tgtype::int & 4) = 4 ORDER BY 1",
            &[&tables],
        )
        .await
        .map_err(describe)?;
    Ok(rows.iter().map(|row| row.get(0)).collect())
}
