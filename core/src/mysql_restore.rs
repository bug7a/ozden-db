// Bismillah
//
// mysql_restore.rs - Ozden DB v0.4
// A FILE OF A WHOLE DATABASE INTO A MYSQL SERVER (restore.rs has the rules). MySQL ends a transaction at every CREATE, so a
// new database can not be taken back by a ROLLBACK: it is dropped when a statement fails. The rows of a file of only the
// rows go in one transaction.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::doubt::IMPORT_IN_DOUBT_TEXT;
use crate::dump::{list_names, DumpPart, Progress, COLUMNS_PART, ROWS_PART};
use crate::mysql::{describe, has_name_word, is_of_server, kept_by_triggers_text, quote};
use crate::mysql_dump::{FILE_SQL_MODE, FILE_TIME_ZONE};
use crate::mysql_schema::check_name;
use crate::mysql_sql::Script;
use crate::restore::{
    check_columns, check_part, named, note_triggers, refused, stopped_at, unnamed,
    DatabaseImported, ImportFile, PartRule,
};
use crate::sqlite::in_place;
use crate::{DbResult, Driver, TableInfo};
use mysql_async::prelude::Queryable;
use mysql_async::Conn;
use std::path::Path;

const KIND: &str = "mysql";
const RULES: &[PartRule] = &[
    named("table", &["CREATE TABLE "]),
    named(ROWS_PART, &["INSERT INTO "]),
    named(
        "function",
        &["CREATE FUNCTION ", "CREATE AGGREGATE FUNCTION "],
    ),
    named("procedure", &["CREATE PROCEDURE "]),
    named("trigger", &["CREATE TRIGGER "]),
    named("event", &["CREATE EVENT "]),
    unnamed("view", &["CREATE ALGORITHM="]),
    unnamed(
        SETTING_PART,
        &[
            "SET SESSION sql_mode = '",
            "SET SESSION collation_connection = '",
            "SET SESSION time_zone = '",
        ],
    ),
];
const SETTING_PART: &str = "set";
/// The rows written before a COMMIT, in bytes. WHY: a COMMIT waits for the disk, so one for each statement is slow, and one
/// transaction of a whole database is long to take back
const COMMIT_BYTES: usize = 16 * 1024 * 1024;
const IS_THERE_ERROR: u16 = 1007;
/// How the server begins the error of a row whose parent is not there
const NO_PARENT_ERROR: &str = "Error 1452 ";
/// The letters of a collation, a sql_mode or a time zone
const SETTING_LETTERS: &str = "_,:+-/";
/// The types whose values stand in their name
const CHOICE_TYPES: &[&str] = &["enum", "set"];
/// A number after one of these types is the width the old servers showed, not a part of the type
const WIDTH_TYPES: &[&str] = &["tinyint", "smallint", "mediumint", "int", "bigint", "year"];

/// The check of the statements of a file, in their order (a setting changes how the next ones are read)
struct Checker {
    /// false: a backslash in a text is itself (NO_BACKSLASH_ESCAPES)
    backslashes: bool,
    /// true: a name may stand in double quotes (ANSI_QUOTES)
    ansi_quotes: bool,
}

impl Checker {
    fn new() -> Self {
        Self {
            backslashes: true,
            ansi_quotes: false,
        }
    }

    fn check(&mut self, part: &DumpPart) -> DbResult<()> {
        check_part(part, RULES, '`').or_else(|error| match self.ansi_quotes {
            true => check_part(part, RULES, '"'),
            false => Err(error),
        })?;
        match part.part.as_str() {
            COLUMNS_PART => Ok(()),
            SETTING_PART => self.check_setting(part),
            _ => self.check_one(part),
        }
    }

    fn check_setting(&mut self, part: &DumpPart) -> DbResult<()> {
        let value = part.statement.split_once('\'').map(|(_, value)| value);
        let value = value.and_then(|value| value.strip_suffix('\''));
        let is_letter =
            |letter: char| letter.is_ascii_alphanumeric() || SETTING_LETTERS.contains(letter);
        let Some(value) = value.filter(|value| value.chars().all(is_letter)) else {
            return Err(refused(part));
        };
        if part.name == "sql_mode" {
            self.backslashes = !value.contains("NO_BACKSLASH_ESCAPES");
            self.ansi_quotes = value.contains("ANSI_QUOTES");
        }
        Ok(())
    }

    /// WHY: the server runs the statements after a ";" too
    fn check_one(&self, part: &DumpPart) -> DbResult<()> {
        let statement = part.statement.trim();
        let mut script = Script::new(statement);
        let first = script.next_statement(self.backslashes)?;
        let is_one = first.is_some_and(|first| first.len() == statement.len())
            && !script.has_more(self.backslashes);
        is_one.then_some(()).ok_or_else(|| refused(part))
    }
}

/// Opens the file and reads it whole; a statement longer than the server takes is said before anything is made
pub(crate) async fn open_file<'a>(
    conn: &mut Conn,
    file: &Path,
    progress: &'a Progress,
) -> DbResult<ImportFile<'a>> {
    let mut checker = Checker::new();
    let opened = in_place(|| ImportFile::open(file, KIND, progress, |part| checker.check(part)))?;
    let packet: Option<u64> = conn
        .query_first("SELECT @@SESSION.max_allowed_packet")
        .await
        .map_err(describe)?;
    if packet.is_some_and(|packet| opened.longest >= packet) {
        return Err(format!(
            "The longest statement of the file is {} MB, and this server takes {} MB at most (max_allowed_packet). Nothing is \
             imported.",
            megabytes(opened.longest),
            megabytes(packet.unwrap_or_default())
        ));
    }
    Ok(opened)
}

fn megabytes(bytes: u64) -> u64 {
    bytes.div_ceil(1024 * 1024)
}

// *** A NEW DATABASE

/// Makes the database, with the character set the file has. An Err: nothing was made
pub(crate) async fn make_database(
    conn: &mut Conn,
    database: &str,
    opened: &ImportFile<'_>,
) -> DbResult<()> {
    check_name(database, "database")?;
    let is_name = |word: &str| {
        !word.is_empty()
            && word
                .chars()
                .all(|letter| letter.is_ascii_alphanumeric() || letter == '_')
    };
    let words: Vec<&str> = opened.head().charset.split(' ').collect();
    let [charset, collation] = words[..] else {
        return Err("The file does not say its character set.".to_string());
    };
    if !is_name(charset) || !is_name(collation) {
        return Err("The file does not say its character set.".to_string());
    }
    let sql = format!(
        "CREATE DATABASE {} CHARACTER SET {charset} COLLATE {collation}",
        quote(database)
    );
    conn.query_drop(sql).await.map_err(|error| match error {
        mysql_async::Error::Server(server) if server.code == IS_THERE_ERROR => format!(
            "There is a database {database} already, and an import never writes over one: choose another name."
        ),
        other => describe(other),
    })
}

/// Runs every statement of the file in the new database
pub(crate) async fn fill_database(
    conn: &mut Conn,
    database: &str,
    mut opened: ImportFile<'_>,
) -> DbResult<DatabaseImported> {
    open_session(conn, database).await?;
    // WHY the keys are not checked: a table may point at one that comes after it, and the rows of one moment of a
    // database that checked them are right
    for setting in ["foreign_key_checks = 0", "autocommit = 0"] {
        conn.query_drop(format!("SET SESSION {setting}"))
            .await
            .map_err(describe)?;
    }
    let mut waiting = 0;
    while let Some(part) = opened.next_part()? {
        run(conn, &part, &mut opened).await?;
        waiting += part.statement.len();
        if waiting > COMMIT_BYTES {
            conn.query_drop("COMMIT").await.map_err(describe)?;
            waiting = 0;
        }
    }
    conn.query_drop("COMMIT").await.map_err(describe)?;
    let mut notes = Vec::new();
    let events = opened.names_of("event");
    if !events.is_empty() {
        notes.push(format!(
            "The events {} are switched off: ALTER EVENT ... ENABLE turns one on.",
            list_names(&events)
        ));
    }
    Ok(opened.finish(notes))
}

/// The settings the file was written for
async fn open_session(conn: &mut Conn, database: &str) -> DbResult<()> {
    let settings = [
        format!("USE {}", quote(database)),
        "SET NAMES utf8mb4".to_string(),
        format!("SET SESSION sql_mode = '{FILE_SQL_MODE}', time_zone = '{FILE_TIME_ZONE}'"),
    ];
    for setting in settings {
        conn.query_drop(setting).await.map_err(describe)?;
    }
    Ok(())
}

async fn run(conn: &mut Conn, part: &DumpPart, opened: &mut ImportFile<'_>) -> DbResult<()> {
    if part.part == COLUMNS_PART {
        return Ok(());
    }
    conn.query_drop(&part.statement)
        .await
        .map_err(|error| stopped_at(part, &describe(error)))?;
    if part.part == ROWS_PART {
        opened
            .wrote(part, conn.affected_rows())
            .map_err(|error| stopped_at(part, &error))?;
    }
    Ok(())
}

// *** ONLY THE ROWS

/// Writes the rows into the tables that are there, in one transaction
pub(crate) async fn fill_tables(
    driver: &dyn Driver,
    conn: &mut Conn,
    database: &str,
    mut opened: ImportFile<'_>,
) -> DbResult<DatabaseImported> {
    let tables = read_targets(driver, conn, database, &opened).await?;
    let triggers = read_triggers(conn, database, &tables).await?;
    let checked = tables_to_check(conn, database, &triggers).await?;
    let late = late_tables(&tables, &checked);
    open_session(conn, database).await?;
    conn.query_drop("START TRANSACTION")
        .await
        .map_err(describe)?;
    let filled = fill_and_check(conn, &mut opened, &tables, &late)
        .await
        .map_err(|error| with_order(error, &tables, &checked));
    let ended = match filled {
        Ok(()) => match conn.query_drop("COMMIT").await {
            Err(error) if !is_of_server(&error) => {
                opened.progress.leaves(IMPORT_IN_DOUBT_TEXT);
                return Err(IMPORT_IN_DOUBT_TEXT.to_string());
            }
            ended => ended.map_err(describe),
        },
        Err(error) => {
            let _ = conn.query_drop("ROLLBACK").await;
            Err(error)
        }
    };
    if let Err(error) = ended {
        let mut texts = vec![error, "Nothing is imported.".to_string()];
        for kept in tables.iter().filter_map(kept_by_triggers_text) {
            opened.progress.leaves(&kept);
            texts.push(kept);
        }
        return Err(texts.join("\n\n"));
    }
    let mut notes = Vec::new();
    let names: Vec<String> = triggers.into_iter().map(|trigger| trigger.name).collect();
    note_triggers(&names, &mut notes);
    Ok(opened.finish(notes))
}

/// The tables the rows go into, when every one of them can take them
async fn read_targets(
    driver: &dyn Driver,
    conn: &mut Conn,
    database: &str,
    opened: &ImportFile<'_>,
) -> DbResult<Vec<TableInfo>> {
    let here: Vec<String> = conn
        .exec(
            "SELECT TABLE_NAME FROM information_schema.TABLES WHERE TABLE_SCHEMA = ? AND TABLE_TYPE = 'BASE TABLE'",
            (database,),
        )
        .await
        .map_err(describe)?;
    let mut tables = Vec::new();
    for (name, in_file) in &opened.columns {
        if !here.contains(name) {
            check_columns(name, in_file, None, is_same_type)?;
        }
        let info = driver.table_info(database, name).await?;
        check_columns(name, in_file, Some(&columns_of(&info)), is_same_type)?;
        if !info.is_transactional {
            return Err(format!(
                "The table {name} is {}: it can not take changes back, so an error in the middle would leave a part of the \
                 rows. Nothing is imported.",
                info.engine
            ));
        }
        tables.push(info);
    }
    Ok(tables)
}

fn columns_of(info: &TableInfo) -> Vec<(String, String)> {
    info.columns
        .iter()
        .map(|column| (column.name.clone(), column.type_name.clone()))
        .collect()
}

fn is_same_type(own: &str, in_file: &str) -> bool {
    plain_type(own) == plain_type(in_file)
}

/// Ex: "int(11) unsigned" → "int unsigned". WHY not the choices of an ENUM: one is found without its case, and the table
/// keeps its own letters
fn plain_type(type_name: &str) -> String {
    let lower = type_name.to_lowercase();
    let Some((word, rest)) = lower.split_once('(') else {
        return lower;
    };
    if CHOICE_TYPES.contains(&word) {
        return format!("{word}{}", &type_name[word.len()..]);
    }
    match rest.split_once(')') {
        Some((_, after)) if WIDTH_TYPES.contains(&word) => format!("{word}{after}"),
        _ => lower,
    }
}

/// The tables with a key that points at rows written after its own: at themselves, or at a table that comes later. WHY not the
/// checked ones (tables_to_check): what their triggers write into another table would not be checked either
fn late_tables(tables: &[TableInfo], checked: &[String]) -> Vec<String> {
    let place_of = |name: &str| tables.iter().position(|table| table.table == name);
    tables
        .iter()
        .enumerate()
        .filter(|(_, table)| !checked.contains(&table.table))
        .filter(|(place, table)| {
            table.foreign_keys.iter().any(|key| {
                key.referenced_database == table.database
                    && place_of(&key.referenced_table).is_some_and(|other| other >= *place)
            })
        })
        .map(|(_, table)| table.table.clone())
        .collect()
}

/// The error of a row that points at one that comes after it, in a table whose keys are checked as it comes
fn with_order(error: String, tables: &[TableInfo], checked: &[String]) -> String {
    let late = late_tables(tables, &[]);
    let is_about_one = |table: &&String| {
        checked.contains(table) && error.contains(&format!("at the rows of {table}:"))
    };
    if !error.contains(NO_PARENT_ERROR) || !late.iter().any(|table| is_about_one(&table)) {
        return error;
    }
    format!(
        "{error}\n\nThe table has a trigger that writes into another table with foreign keys, so the server checks each row \
         as it comes: a row can not point at one that comes after it in the file."
    )
}

async fn fill_and_check(
    conn: &mut Conn,
    opened: &mut ImportFile<'_>,
    tables: &[TableInfo],
    late: &[String],
) -> DbResult<()> {
    let mut is_checking = true;
    while let Some(part) = opened.next_part()? {
        // WHY not for all of them: the server checks a key faster than a query after it, and says which row it is
        let is_late = late.contains(&part.name);
        if is_checking == is_late {
            is_checking = !is_late;
            let value = u8::from(is_checking);
            conn.query_drop(format!("SET SESSION foreign_key_checks = {value}"))
                .await
                .map_err(describe)?;
        }
        run(conn, &part, opened).await?;
    }
    for table in tables.iter().filter(|table| late.contains(&table.table)) {
        check_keys(conn, table).await?;
    }
    Ok(())
}

fn names_in(alias: &str, columns: &[String]) -> Vec<String> {
    let names = columns.iter();
    names
        .map(|name| format!("{alias}.{}", quote(name)))
        .collect()
}

/// The keys the server did not check: each row points at a row that is there
async fn check_keys(conn: &mut Conn, table: &TableInfo) -> DbResult<()> {
    for key in &table.foreign_keys {
        let own = names_in("c", &key.columns);
        let referenced = names_in("p", &key.referenced_columns);
        let is_set: Vec<String> = own
            .iter()
            .map(|name| format!("{name} IS NOT NULL"))
            .collect();
        let is_same: Vec<String> = own
            .iter()
            .zip(&referenced)
            .map(|(own, referenced)| format!("{referenced} = {own}"))
            .collect();
        let sql = format!(
            "SELECT 1 FROM {} c WHERE {} AND NOT EXISTS (SELECT 1 FROM {}.{} p WHERE {}) LIMIT 1 LOCK IN SHARE MODE",
            quote(&table.table),
            is_set.join(" AND "),
            quote(&key.referenced_database),
            quote(&key.referenced_table),
            is_same.join(" AND ")
        );
        let found: Option<u8> = conn.query_first(sql).await.map_err(describe)?;
        if found.is_some() {
            return Err(format!(
                "A row of {} points at a row of {} that is not there (the foreign key {}).",
                table.table, key.referenced_table, key.name
            ));
        }
    }
    Ok(())
}

struct Trigger {
    name: String,
    table: String,
    /// Its body in small letters
    body: String,
}

/// The triggers that run for the new rows
async fn read_triggers(
    conn: &mut Conn,
    database: &str,
    tables: &[TableInfo],
) -> DbResult<Vec<Trigger>> {
    let found: Vec<(String, String, String)> = conn
        .exec(
            "SELECT TRIGGER_NAME, EVENT_OBJECT_TABLE, LOWER(ACTION_STATEMENT) FROM information_schema.TRIGGERS \
             WHERE EVENT_OBJECT_SCHEMA = ? AND EVENT_MANIPULATION = 'INSERT' ORDER BY TRIGGER_NAME",
            (database,),
        )
        .await
        .map_err(describe)?;
    Ok(found
        .into_iter()
        .filter(|(_, table, _)| tables.iter().any(|other| &other.table == table))
        .map(|(name, table, body)| Trigger { name, table, body })
        .collect())
}

/// The tables with a trigger that may change rows a foreign key is about: it names a table with a key, or one with a
/// trigger or a routine that may do it. (A trigger that writes into a log without keys is the common one: not here)
async fn tables_to_check(
    conn: &mut Conn,
    database: &str,
    triggers: &[Trigger],
) -> DbResult<Vec<String>> {
    if triggers.is_empty() {
        return Ok(Vec::new());
    }
    const WITH_KEYS: &str = "SELECT DISTINCT LOWER(TABLE_SCHEMA), LOWER(TABLE_NAME) \
             FROM information_schema.KEY_COLUMN_USAGE WHERE REFERENCED_TABLE_NAME IS NOT NULL \
         UNION SELECT DISTINCT LOWER(EVENT_OBJECT_SCHEMA), LOWER(EVENT_OBJECT_TABLE) FROM information_schema.TRIGGERS \
         UNION SELECT DISTINCT LOWER(ROUTINE_SCHEMA), LOWER(ROUTINE_NAME) FROM information_schema.ROUTINES";
    const POINTED_AT: &str =
        "SELECT DISTINCT LOWER(REFERENCED_TABLE_SCHEMA), LOWER(REFERENCED_TABLE_NAME) \
         FROM information_schema.KEY_COLUMN_USAGE WHERE REFERENCED_TABLE_NAME IS NOT NULL";
    let with_keys: Vec<(String, String)> = conn.query(WITH_KEYS).await.map_err(describe)?;
    let pointed_at: Vec<(String, String)> = conn.query(POINTED_AT).await.map_err(describe)?;
    let own = database.to_lowercase();
    let names_one = |body: &str, list: &[(String, String)]| {
        list.iter().any(|(place, name)| {
            (place == &own || has_name_word(body, place)) && has_name_word(body, name)
        })
    };
    let may_break_a_key = |trigger: &&Trigger| {
        let takes_away = ["delete", "replace"]
            .iter()
            .any(|word| has_name_word(&trigger.body, word));
        names_one(&trigger.body, &with_keys)
            || (takes_away && names_one(&trigger.body, &pointed_at))
    };
    Ok(triggers
        .iter()
        .filter(may_break_a_key)
        .map(|trigger| trigger.table.clone())
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(kind: &str, name: &str, statement: &str) -> DumpPart {
        DumpPart {
            part: kind.to_string(),
            name: name.to_string(),
            statement: statement.to_string(),
            rows: 0,
        }
    }

    #[test]
    fn a_second_statement_is_not_taken() {
        let mut checker = Checker::new();
        let body = "CREATE TRIGGER `t` BEFORE INSERT ON `a` FOR EACH ROW BEGIN SET NEW.b = ';'; SET NEW.c = 1; END";
        for right in [
            part(
                "rows",
                "a",
                "INSERT INTO `a` (`b`) VALUES\n('x\\'; DROP TABLE a; --'),\n('y')",
            ),
            part("trigger", "t", body),
            part("trigger", "t", &format!("{body} -- the end; of it")),
            part(
                "set",
                "sql_mode",
                "SET SESSION sql_mode = 'ANSI_QUOTES,NO_BACKSLASH_ESCAPES'",
            ),
            part("rows", "a", "INSERT INTO `a` (`b`) VALUES ('\\')"),
            part(
                "function",
                "f",
                "CREATE FUNCTION \"f\"() RETURNS int RETURN 1",
            ),
            part("set", "sql_mode", "SET SESSION sql_mode = ''"),
        ] {
            assert_eq!(checker.check(&right), Ok(()), "{}", right.statement);
        }
        for wrong in [
            part(
                "function",
                "f",
                "CREATE FUNCTION \"f\"() RETURNS int RETURN 1",
            ),
            part(
                "rows",
                "a",
                "INSERT INTO `a` (`b`) VALUES ('x'); DROP TABLE `a`",
            ),
            part("trigger", "t", &format!("{body}; DROP DATABASE shop")),
            part(
                "set",
                "sql_mode",
                "SET SESSION sql_mode = ''; DROP TABLE `a`; SET @a = ''",
            ),
            part(
                "set",
                "sql_mode",
                "SET SESSION sql_mode = @@GLOBAL.sql_mode",
            ),
        ] {
            assert!(checker.check(&wrong).is_err(), "{}", wrong.statement);
        }
    }

    #[test]
    fn the_width_of_a_whole_number_is_not_its_type() {
        assert_eq!(plain_type("INT(11) unsigned"), "int unsigned");
        assert_eq!(plain_type("tinyint(1)"), plain_type("tinyint"));
        assert_ne!(plain_type("decimal(8,2)"), plain_type("decimal(12,2)"));
        assert_ne!(plain_type("varchar(8)"), plain_type("varchar(9)"));
    }
}
