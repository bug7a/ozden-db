// Bismillah
//
// mysql_dump.rs - Ozden DB v0.4
// A WHOLE DATABASE OF MYSQL OR MARIADB INTO A FILE (dump.rs): its tables as SHOW CREATE TABLE writes them, their rows, then
// the functions, the views, the triggers and the events, so that each finds what it needs and no trigger runs for a row
// read back in. Everything is read in one transaction (a consistent snapshot). What the server gives in a form that
// would not come back, or that would do harm in a copy, is changed here and said: the DEFINER (a user of this server) goes, an
// event is written switched off.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::dump::{
    list_names, names_database, order_by_needs, DatabaseExport, DatabaseExported, DumpContent,
    DumpHead, DumpWriter, DumpedTable, Progress, NEVER_IN_FILE_TEXT,
};
use crate::export::{export_columns, ExportFormat, ExportWriter, SqlDialect, SqlNames};
use crate::mysql::{
    describe, is_short_float, make_select_sql, quote, quoted_names, write_rows,
    TRANSACTIONAL_ENGINES,
};
use crate::mysql_databases::is_of_server;
use crate::mysql_kept::{made_text, note_changed_values, with_exact_defaults};
use crate::{DbResult, Driver, PageRequest, TableInfo};
use mysql_async::prelude::Queryable;
use mysql_async::{Conn, Row};
use std::io::Write;

/// The sql_mode of the session that runs the file. WHY strict: a value that does not fit is an error, never cut. WHY without
/// NO_ZERO_DATE: an old table has zero dates; a 0 of an AUTO_INCREMENT column stays 0
pub(crate) const FILE_SQL_MODE: &str =
    "STRICT_ALL_TABLES,NO_AUTO_VALUE_ON_ZERO,ERROR_FOR_DIVISION_BY_ZERO,NO_ENGINE_SUBSTITUTION";
/// The zone the TIMESTAMPs of the file are written in
pub(crate) const FILE_TIME_ZONE: &str = "+00:00";
/// The engines whose rows are in other tables, or nowhere
const ENGINES_WITHOUT_ROWS: &[&str] =
    &["mrg_myisam", "federated", "blackhole", "connect", "spider"];

/// A view, a routine, a trigger or an event, as the file writes it
struct Made {
    part: &'static str,
    name: String,
    statement: String,
    /// The settings of the session it was made in ("": any)
    sql_mode: String,
    collation: String,
    time_zone: String,
}

/// The settings the session of the file has now: one is written only where it changes
struct SessionNow {
    sql_mode: String,
    collation: String,
    time_zone: String,
}

pub(crate) async fn export_database(
    driver: &dyn Driver,
    conn: &mut Conn,
    version: &str,
    request: &DatabaseExport,
    progress: &Progress,
    out: &mut (dyn Write + Send),
) -> DbResult<DatabaseExported> {
    let database = &request.database;
    if is_of_server(database) {
        // WHY: its tables are the users and the counters of this server; another server has its own
        return Err(format!(
            "{database} is a database of the server itself: it is not exported."
        ));
    }
    let charset = read_charset(conn, database).await?;
    open_snapshot(conn, database).await?;
    let mut notes = vec![NEVER_IN_FILE_TEXT.to_string()];
    let tables = read_tables(driver, conn, request, progress, &mut notes).await?;
    let head = DumpHead {
        kind: "mysql".to_string(),
        content: request.content,
        source: format!("{database} ({} {version})", server_name(version)),
        charset,
    };
    let mut file = DumpWriter::start(out, &head, progress)?;
    file.other_lines(&start_lines(request.content))?;
    if request.content.has_structure() {
        for table in &tables {
            file.statement("table", &table.name, &table.create_sql(request.content))?;
        }
    } else {
        for table in &tables {
            let written = export_columns(&table.info, ExportFormat::Sql);
            let columns: Vec<_> = written
                .into_iter()
                .map(|column| (column.name, column.type_name))
                .collect();
            file.columns(&table.name, &columns)?;
        }
    }
    let mut exported = DatabaseExported::default();
    for table in &tables {
        let rows = match request.content.has_rows() && table.has_own_rows() {
            true => write_table(conn, &table.info, &mut file).await?,
            false => 0,
        };
        exported.tables.push(DumpedTable {
            name: table.name.clone(),
            rows,
        });
    }
    if request.content.has_structure() {
        write_others(conn, request, &mut file, &mut notes).await?;
    }
    file.other_lines(&end_lines(request.content))?;
    exported.notes = notes;
    file.finish(&exported)?;
    Ok(exported)
}

fn server_name(version: &str) -> &'static str {
    if version.to_lowercase().contains("mariadb") {
        return "MariaDB";
    }
    "MySQL"
}

/// The lines for the mysql client (an import of Ozden DB sets its session itself: mysql_restore.rs). WHY no check of
/// the foreign keys with the structure: two tables may point at each other, and a row at one that comes later
fn start_lines(content: DumpContent) -> String {
    let mut lines = format!(
        "\nSET NAMES utf8mb4;\n\
         SET @OZDEN_DB_SQL_MODE = @@SESSION.sql_mode, @OZDEN_DB_TIME_ZONE = @@SESSION.time_zone, \
         @OZDEN_DB_KEYS = @@SESSION.foreign_key_checks;\n\
         SET SESSION sql_mode = '{FILE_SQL_MODE}';\n\
         SET SESSION time_zone = '{FILE_TIME_ZONE}';\n"
    );
    lines.push_str(match content {
        DumpContent::Rows => "START TRANSACTION;\n",
        _ => "SET SESSION foreign_key_checks = 0;\n",
    });
    lines
}

fn end_lines(content: DumpContent) -> String {
    let commit = if content == DumpContent::Rows {
        "\nCOMMIT;"
    } else {
        ""
    };
    format!(
        "{commit}\nSET SESSION sql_mode = @OZDEN_DB_SQL_MODE, time_zone = @OZDEN_DB_TIME_ZONE, \
         foreign_key_checks = @OZDEN_DB_KEYS;\n"
    )
}

/// The character set and the collation a new table of the database gets. Ex: "utf8mb4 utf8mb4_0900_ai_ci"
async fn read_charset(conn: &mut Conn, database: &str) -> DbResult<String> {
    let found: Option<(String, String)> = conn
        .exec_first(
            "SELECT DEFAULT_CHARACTER_SET_NAME, DEFAULT_COLLATION_NAME FROM information_schema.SCHEMATA \
             WHERE SCHEMA_NAME = ?",
            (database,),
        )
        .await
        .map_err(describe)?;
    match found {
        Some((charset, collation)) => Ok(format!("{charset} {collation}")),
        None => Err(format!("There is no database {database}.")),
    }
}

/// WHY no sql_mode: ANSI_QUOTES or NO_BACKSLASH_ESCAPES of the server would change how the statements are written. WHY USE:
/// the server leaves out the name of the database it is in, so the file goes into a database of any name
async fn open_snapshot(conn: &mut Conn, database: &str) -> DbResult<()> {
    let settings = [
        "SET SESSION sql_mode = '', sql_quote_show_create = 1".to_string(),
        format!("SET SESSION time_zone = '{FILE_TIME_ZONE}'"),
        "SET SESSION TRANSACTION ISOLATION LEVEL REPEATABLE READ".to_string(),
        format!("USE {}", quote(database)),
        "START TRANSACTION WITH CONSISTENT SNAPSHOT, READ ONLY".to_string(),
    ];
    for setting in settings {
        conn.query_drop(setting).await.map_err(describe)?;
    }
    Ok(())
}

// *** THE TABLES

struct Table {
    name: String,
    info: TableInfo,
    /// SHOW CREATE TABLE
    made: String,
}

impl Table {
    fn has_own_rows(&self) -> bool {
        !ENGINES_WITHOUT_ROWS.contains(&self.info.engine.to_lowercase().as_str())
    }

    fn create_sql(&self, content: DumpContent) -> String {
        match content {
            DumpContent::Structure => without_next_number(&self.made),
            _ => self.made.clone(),
        }
    }
}

/// The tables of the request, with what the person should know of them in notes
async fn read_tables(
    driver: &dyn Driver,
    conn: &mut Conn,
    request: &DatabaseExport,
    progress: &Progress,
    notes: &mut Vec<String>,
) -> DbResult<Vec<Table>> {
    let database = &request.database;
    let found: Vec<(String, String)> = conn
        .exec(
            "SELECT TABLE_NAME, TABLE_TYPE FROM information_schema.TABLES \
             WHERE TABLE_SCHEMA = ? AND TABLE_TYPE NOT LIKE '%VIEW%' ORDER BY TABLE_NAME",
            (database,),
        )
        .await
        .map_err(describe)?;
    let mut sequences = Vec::new();
    let mut tables = Vec::new();
    for (name, table_type) in found {
        if !request.takes(&name) {
            continue;
        }
        if table_type == "SEQUENCE" {
            sequences.push(name);
            continue;
        }
        if table_type == "SYSTEM VERSIONED" {
            notes.push(format!(
                "{name} keeps its old rows (WITH SYSTEM VERSIONING): only the ones of now are in the file."
            ));
        }
        progress.check()?;
        progress.add(&name, 0);
        let info = driver.table_info(database, &name).await?;
        let mut made = read_made(conn, &format!("SHOW CREATE TABLE {}", quote(&name)), 1)
            .await?
            .ok_or_else(|| format!("The server does not show how the table {name} is made."))?;
        if request.content.has_rows() {
            note_changed_values(conn, &info, &made, progress, notes).await?;
        }
        if request.content.has_structure() {
            made = with_exact_defaults(conn, &info, made, notes).await?;
        }
        tables.push(Table { name, info, made });
    }
    if !sequences.is_empty() {
        notes.push(format!(
            "Not in the file: the sequences {}.",
            list_names(&sequences)
        ));
    }
    note_tables(&tables, request, notes);
    if request.content == DumpContent::Rows {
        // WHY: the rows go into tables that are there, with their foreign keys
        tables = order_by_needs(tables, |table, other| {
            let mut keys = table.info.foreign_keys.iter();
            keys.any(|key| {
                &key.referenced_database == database && key.referenced_table == other.name
            })
        });
    }
    Ok(tables)
}

fn note_tables(tables: &[Table], request: &DatabaseExport, notes: &mut Vec<String>) {
    let names_where = |is_one: &dyn Fn(&Table) -> bool| -> Vec<String> {
        tables
            .iter()
            .filter(|table| is_one(table))
            .map(|table| table.name.clone())
            .collect()
    };
    let without_rows = names_where(&|table| !table.has_own_rows());
    if !without_rows.is_empty() && request.content.has_rows() {
        notes.push(format!(
            "The rows of {} are not in the file: their engine keeps them in another place.",
            list_names(&without_rows)
        ));
    }
    let not_of_one_moment = names_where(&|table| {
        table.has_own_rows()
            && !TRANSACTIONAL_ENGINES.contains(&table.info.engine.to_lowercase().as_str())
    });
    if !not_of_one_moment.is_empty() && request.content.has_rows() {
        notes.push(format!(
            "The engine of {} has no transactions: a row changed there while the file was written may not be of the same \
             moment as the others.",
            list_names(&not_of_one_moment)
        ));
    }
    if !request.content.has_structure() {
        return;
    }
    let with_mark = names_where(&|table| table.made.contains('?'));
    if !with_mark.is_empty() {
        notes.push(format!(
            "How {} is made has a \"?\" in it: the server shows an emoji in a default, a comment or an ENUM as \"?\", so \
             look at it in the file.",
            list_names(&with_mark)
        ));
    }
    for table in tables {
        for key in &table.info.foreign_keys {
            let is_here = key.referenced_database == request.database;
            if is_here
                && tables
                    .iter()
                    .any(|other| other.name == key.referenced_table)
            {
                continue;
            }
            let place = match is_here {
                true => key.referenced_table.clone(),
                false => format!("{}.{}", key.referenced_database, key.referenced_table),
            };
            notes.push(format!(
                "The foreign key {} of {} points at {place}, which is not in the file.",
                key.name, table.name
            ));
        }
    }
}

async fn write_table(
    conn: &mut Conn,
    info: &TableInfo,
    file: &mut DumpWriter<'_>,
) -> DbResult<u64> {
    let columns = export_columns(info, ExportFormat::Sql);
    let names = SqlNames {
        table: quote(&info.table),
        columns: quoted_names(&columns),
        source: info.table.clone(),
        dialect: SqlDialect::MySql,
        overrides_identity: false,
        structure: String::new(),
        after_rows: String::new(),
    };
    let floats: Vec<bool> = columns.iter().map(is_short_float).collect();
    let sql = make_select_sql(
        &PageRequest::whole(&info.database, &info.table),
        info,
        &columns,
    );
    let mut result = conn.query_iter(sql).await.map_err(describe)?;
    let mut writer = ExportWriter::part(file, &columns, names);
    write_rows(&mut result, &mut writer, &floats).await?;
    Ok(writer.finish()?.rows)
}

/// A table without rows begins at its first number again: " AUTO_INCREMENT=31" goes from the options of the table
fn without_next_number(made: &str) -> String {
    const NUMBER: &str = " AUTO_INCREMENT=";
    let Some(options) = made.rfind("\n) ENGINE=") else {
        return made.to_string();
    };
    let tail = &made[options..];
    let end_of_search = tail.find(" COMMENT='").unwrap_or(tail.len());
    let Some(found) = tail[..end_of_search].find(NUMBER) else {
        return made.to_string();
    };
    let after = &tail[found + NUMBER.len()..];
    let rest = after.trim_start_matches(|letter: char| letter.is_ascii_digit());
    format!("{}{}{rest}", &made[..options], &tail[..found])
}

// *** THE ROUTINES, THE VIEWS, THE TRIGGERS AND THE EVENTS

/// A text of the answer of a SHOW CREATE (None: the server does not show it to this user)
async fn read_made(conn: &mut Conn, sql: &str, place: usize) -> DbResult<Option<String>> {
    try_made(conn, sql, place).await.map_err(describe)
}

/// read_made() with the error of the server
pub(crate) async fn try_made(
    conn: &mut Conn,
    sql: &str,
    place: usize,
) -> mysql_async::Result<Option<String>> {
    let row: Option<Row> = conn.query_first(sql).await?;
    Ok(row.and_then(|row| text_at(&row, place)))
}

fn text_at(row: &Row, place: usize) -> Option<String> {
    let bytes: Option<Vec<u8>> = row.get_opt(place)?.ok()?;
    made_text(bytes?)
}

async fn write_others(
    conn: &mut Conn,
    request: &DatabaseExport,
    file: &mut DumpWriter<'_>,
    notes: &mut Vec<String>,
) -> DbResult<()> {
    let mut made = read_routines(conn, &request.database, notes).await?;
    made.extend(read_views(conn, request, notes).await?);
    made.extend(read_triggers(conn, request, notes).await?);
    made.extend(read_events(conn, &request.database, notes).await?);
    let mut now = SessionNow {
        sql_mode: FILE_SQL_MODE.to_string(),
        collation: String::new(),
        time_zone: FILE_TIME_ZONE.to_string(),
    };
    for item in &made {
        write_settings(item, &mut now, file)?;
        if item.part == "view" {
            file.statement(item.part, &item.name, &item.statement)?;
        } else {
            file.statement_with_body(item.part, &item.name, &item.statement)?;
        }
    }
    let naming: Vec<String> = made
        .iter()
        .filter(|item| names_database(&item.statement, &request.database))
        .map(|item| format!("the {} {}", item.part, item.name))
        .collect();
    if !naming.is_empty() {
        notes.push(format!(
            "The text of {} names the database {}: in a database of another name it still works on that one.",
            list_names(&naming),
            request.database
        ));
    }
    Ok(())
}

/// WHY: a routine keeps the sql_mode and the collation of the session that made it, and works by them
fn write_settings(item: &Made, now: &mut SessionNow, file: &mut DumpWriter<'_>) -> DbResult<()> {
    let settings = [
        ("sql_mode", &item.sql_mode, &mut now.sql_mode),
        ("collation_connection", &item.collation, &mut now.collation),
        ("time_zone", &item.time_zone, &mut now.time_zone),
    ];
    for (name, value, held) in settings {
        if value == held || (value.is_empty() && name != "sql_mode") {
            continue;
        }
        let value_there = without_old_modes(value);
        file.statement(
            "set",
            name,
            &format!("SET SESSION {name} = '{value_there}'"),
        )?;
        *held = value.clone();
    }
    Ok(())
}

/// A sql_mode without the words a newer server refuses: they changed only GRANT and the texts of SHOW CREATE
fn without_old_modes(value: &str) -> String {
    const OLD_MODES: &[&str] = &[
        "NO_AUTO_CREATE_USER",
        "NO_FIELD_OPTIONS",
        "NO_KEY_OPTIONS",
        "NO_TABLE_OPTIONS",
    ];
    let kept: Vec<&str> = value
        .split(',')
        .filter(|word| !OLD_MODES.contains(word))
        .collect();
    kept.join(",")
}

async fn read_routines(
    conn: &mut Conn,
    database: &str,
    notes: &mut Vec<String>,
) -> DbResult<Vec<Made>> {
    let found: Vec<(String, String)> = conn
        .exec(
            "SELECT ROUTINE_NAME, ROUTINE_TYPE FROM information_schema.ROUTINES WHERE ROUTINE_SCHEMA = ? \
             ORDER BY ROUTINE_TYPE, ROUTINE_NAME",
            (database,),
        )
        .await
        .map_err(describe)?;
    let mut made = Vec::new();
    let mut left = Vec::new();
    for (name, routine_type) in found {
        let part = match routine_type.as_str() {
            "FUNCTION" => "function",
            "PROCEDURE" => "procedure",
            _ => {
                left.push(format!("{} {name}", routine_type.to_lowercase()));
                continue;
            }
        };
        let sql = format!("SHOW CREATE {routine_type} {}", quote(&name));
        let row: Option<Row> = conn.query_first(sql).await.map_err(describe)?;
        let Some((row, text)) = row.and_then(|row| text_at(&row, 2).map(|text| (row, text))) else {
            left.push(format!("{part} {name} (this user may not read its text)"));
            continue;
        };
        made.push(Made {
            part,
            name,
            statement: without_definer(&text),
            sql_mode: text_at(&row, 1).unwrap_or_default(),
            collation: text_at(&row, 4).unwrap_or_default(),
            time_zone: String::new(),
        });
    }
    if !left.is_empty() {
        notes.push(format!("Not in the file: {}.", list_names(&left)));
    }
    Ok(made)
}

async fn read_views(
    conn: &mut Conn,
    request: &DatabaseExport,
    notes: &mut Vec<String>,
) -> DbResult<Vec<Made>> {
    let names: Vec<(String, String)> = conn
        .exec(
            "SELECT TABLE_NAME, TABLE_TYPE FROM information_schema.TABLES WHERE TABLE_SCHEMA = ? ORDER BY TABLE_NAME",
            (&request.database,),
        )
        .await
        .map_err(describe)?;
    let mut missing: Vec<String> = Vec::new();
    let mut views = Vec::new();
    for (name, table_type) in names {
        if !request.takes(&name) {
            missing.push(name);
            continue;
        }
        if !table_type.contains("VIEW") {
            continue;
        }
        // WHY: a view of a table that is gone can not be made again, and would stop the import of the others
        let works = conn
            .query_drop(format!("SELECT 1 FROM {} LIMIT 0", quote(&name)))
            .await
            .map_err(describe);
        if let Err(error) = works {
            notes.push(format!(
                "Not in the file: the view {name}, which does not work here either ({error})."
            ));
            missing.push(name);
            continue;
        }
        let row: Option<Row> = conn
            .query_first(format!("SHOW CREATE VIEW {}", quote(&name)))
            .await
            .map_err(describe)?;
        let Some((row, text)) = row.and_then(|row| text_at(&row, 1).map(|text| (row, text))) else {
            notes.push(format!(
                "Not in the file: the view {name} (this user may not read its text)."
            ));
            missing.push(name);
            continue;
        };
        views.push(Made {
            part: "view",
            name,
            statement: without_definer(&text),
            sql_mode: FILE_SQL_MODE.to_string(),
            collation: text_at(&row, 3).unwrap_or_default(),
            time_zone: String::new(),
        });
    }
    let ordered = order_by_needs(views, |view, other| {
        reads_from(&view.statement, &other.name)
    });
    // (in this order a view comes after the ones it reads, so one left out takes the ones after it with it)
    let mut kept = Vec::new();
    for view in ordered {
        let reads = missing
            .iter()
            .find(|name| reads_from(&view.statement, name));
        if let Some(name) = reads {
            notes.push(format!(
                "Not in the file: the view {}, which reads {name}, and that is not in the file.",
                view.name
            ));
            missing.push(view.name);
            continue;
        }
        kept.push(view);
    }
    Ok(kept)
}

/// true: the text of a view, as the server writes it, has the table or the view name after FROM or JOIN
fn reads_from(statement: &str, name: &str) -> bool {
    let name = quote(name);
    ["from ", "join ", "("]
        .iter()
        .any(|before| statement.contains(&format!("{before}{name}")))
}

async fn read_triggers(
    conn: &mut Conn,
    request: &DatabaseExport,
    notes: &mut Vec<String>,
) -> DbResult<Vec<Made>> {
    type TriggerRow = (String, String, String, String, String);
    let found: Vec<TriggerRow> = conn
        .exec(
            "SELECT TRIGGER_NAME, ACTION_TIMING, EVENT_MANIPULATION, EVENT_OBJECT_TABLE, ACTION_STATEMENT \
             FROM information_schema.TRIGGERS WHERE TRIGGER_SCHEMA = ? \
             ORDER BY EVENT_OBJECT_TABLE, ACTION_TIMING, EVENT_MANIPULATION, ACTION_ORDER",
            (&request.database,),
        )
        .await
        .map_err(describe)?;
    let mut made = Vec::new();
    for (name, timing, event, table, body) in found {
        if !request.takes(&table) {
            continue;
        }
        let sql = format!("SHOW CREATE TRIGGER {}", quote(&name));
        let row: Option<Row> = conn.query_first(sql).await.map_err(describe)?;
        let Some((row, text)) = row.and_then(|row| text_at(&row, 2).map(|text| (row, text))) else {
            notes.push(format!(
                "Not in the file: the trigger {name} (this user may not read its text)."
            ));
            continue;
        };
        // WHY made again: MariaDB shows the statement as it was written, so it may have the name of the database
        let statement = match whole_body(&text, &body) {
            Some(body) => format!(
                "CREATE TRIGGER {} {timing} {event} ON {} FOR EACH ROW {body}",
                quote(&name),
                quote(&table)
            ),
            None => without_definer(&text),
        };
        made.push(Made {
            part: "trigger",
            name,
            statement,
            sql_mode: text_at(&row, 1).unwrap_or_default(),
            collation: text_at(&row, 4).unwrap_or_default(),
            time_zone: String::new(),
        });
    }
    Ok(made)
}

/// The body of a trigger from its whole text. WHY not shown, the one of information_schema: it has a "?" in the place of
/// a letter of 4 bytes (an emoji); it only says how long the body is
fn whole_body<'a>(text: &'a str, shown: &str) -> Option<&'a str> {
    let text = text.trim_end();
    let shown = shown.trim_end();
    let length = shown.chars().count();
    let start = text.char_indices().rev().nth(length.checked_sub(1)?)?.0;
    let body = &text[start..];
    let is_same = body
        .chars()
        .zip(shown.chars())
        .all(|(letter, other)| letter == other || (other == '?' && letter.len_utf8() == 4));
    is_same.then_some(body)
}

async fn read_events(
    conn: &mut Conn,
    database: &str,
    notes: &mut Vec<String>,
) -> DbResult<Vec<Made>> {
    let names: Vec<String> = conn
        .exec(
            "SELECT EVENT_NAME FROM information_schema.EVENTS WHERE EVENT_SCHEMA = ? ORDER BY EVENT_NAME",
            (database,),
        )
        .await
        .map_err(describe)?;
    let mut made = Vec::new();
    let mut switched_off = Vec::new();
    for name in names {
        let sql = format!("SHOW CREATE EVENT {}", quote(&name));
        let row: Option<Row> = conn.query_first(sql).await.map_err(describe)?;
        let Some((row, text)) = row.and_then(|row| text_at(&row, 3).map(|text| (row, text))) else {
            notes.push(format!(
                "Not in the file: the event {name} (this user may not read its text)."
            ));
            continue;
        };
        let text = without_definer(&text);
        let statement = switch_off(&text);
        if statement != text {
            switched_off.push(name.clone());
        }
        made.push(Made {
            part: "event",
            name,
            statement,
            sql_mode: text_at(&row, 1).unwrap_or_default(),
            collation: text_at(&row, 5).unwrap_or_default(),
            time_zone: text_at(&row, 2).unwrap_or_default(),
        });
    }
    if !switched_off.is_empty() {
        notes.push(format!(
            "The events {} are switched off in the file, so a copy does not begin to work by itself: switch one on with \
             ALTER EVENT ... ENABLE.",
            list_names(&switched_off)
        ));
    }
    Ok(made)
}

/// The text of SHOW CREATE EVENT with DISABLE in the place of its ENABLE
fn switch_off(text: &str) -> String {
    for kept in [" ON COMPLETION NOT PRESERVE ", " ON COMPLETION PRESERVE "] {
        if let Some((start, rest)) = text.split_once(kept) {
            if let Some(rest) = rest.strip_prefix("ENABLE ") {
                return format!("{start}{kept}DISABLE {rest}");
            }
        }
    }
    text.to_string()
}

/// The text of a SHOW CREATE without its "DEFINER=`root`@`localhost` ". WHY: the user may not be on the server the file
/// goes into, and only an administrator may make a thing in the name of another one
fn without_definer(text: &str) -> String {
    const WORD: &str = "DEFINER=";
    let Some(start) = text.find(WORD) else {
        return text.to_string();
    };
    let is_at_start = text[..start]
        .split_whitespace()
        .all(|word| word == "CREATE" || word.starts_with("ALGORITHM="));
    if !is_at_start {
        return text.to_string();
    }
    let mut rest = after_name(&text[start + WORD.len()..]);
    if let Some(host) = rest.strip_prefix('@') {
        rest = after_name(host);
    }
    format!("{}{}", &text[..start], rest.trim_start())
}

/// The text after a name in backticks (a backtick in it is written twice), or after a word
fn after_name(text: &str) -> &str {
    let Some(quoted) = text.strip_prefix('`') else {
        let end = text
            .find(|letter: char| letter == '@' || letter.is_whitespace())
            .unwrap_or(text.len());
        return &text[end..];
    };
    let mut letters = quoted.char_indices().peekable();
    while let Some((place, letter)) = letters.next() {
        if letter != '`' {
            continue;
        }
        if letters.peek().is_some_and(|(_, next)| *next == '`') {
            letters.next();
            continue;
        }
        return &quoted[place + 1..];
    }
    ""
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_definer_goes_and_nothing_else() {
        for (text, kept) in [
            (
                "CREATE DEFINER=`root`@`localhost` PROCEDURE `p`() SELECT 'DEFINER=x'",
                "CREATE PROCEDURE `p`() SELECT 'DEFINER=x'",
            ),
            (
                "CREATE ALGORITHM=UNDEFINED DEFINER=`o'd ``x @`@`%` SQL SECURITY DEFINER VIEW `v` AS select 1",
                "CREATE ALGORITHM=UNDEFINED SQL SECURITY DEFINER VIEW `v` AS select 1",
            ),
            ("CREATE DEFINER=root@localhost FUNCTION f()", "CREATE FUNCTION f()"),
            ("CREATE DEFINER=`a_role` EVENT `e`", "CREATE EVENT `e`"),
            (
                "CREATE TABLE `t` (`a` INT COMMENT 'DEFINER=`x`@`y` ')",
                "CREATE TABLE `t` (`a` INT COMMENT 'DEFINER=`x`@`y` ')",
            ),
        ] {
            assert_eq!(without_definer(text), kept);
        }
    }

    #[test]
    fn an_event_is_switched_off_and_its_texts_stay() {
        assert_eq!(
            switch_off("CREATE EVENT `e` ON SCHEDULE EVERY 1 DAY ON COMPLETION NOT PRESERVE ENABLE COMMENT 'ENABLE ' DO SET @a = 'ENABLE '"),
            "CREATE EVENT `e` ON SCHEDULE EVERY 1 DAY ON COMPLETION NOT PRESERVE DISABLE COMMENT 'ENABLE ' DO SET @a = 'ENABLE '"
        );
        let off =
            "CREATE EVENT `e` ON SCHEDULE EVERY 1 DAY ON COMPLETION PRESERVE DISABLE DO SET @a = 1";
        assert_eq!(switch_off(off), off);
    }

    #[test]
    fn a_table_without_rows_begins_at_its_first_number() {
        let made = "CREATE TABLE `t` (\n  `a` int COMMENT ' AUTO_INCREMENT=9 '\n) ENGINE=InnoDB AUTO_INCREMENT=31 DEFAULT CHARSET=utf8mb4";
        assert_eq!(
            without_next_number(made),
            "CREATE TABLE `t` (\n  `a` int COMMENT ' AUTO_INCREMENT=9 '\n) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4"
        );
        let commented =
            "CREATE TABLE `t` (\n  `a` int\n) ENGINE=InnoDB COMMENT='an AUTO_INCREMENT=31 '";
        assert_eq!(without_next_number(commented), commented);
    }

    #[test]
    fn the_body_of_a_trigger_keeps_its_letters() {
        let text = "CREATE DEFINER=`root`@`%` TRIGGER shop.t BEFORE INSERT ON shop.a FOR EACH ROW SET NEW.b = '😀ş?'";
        assert_eq!(
            whole_body(text, "SET NEW.b = '?ş?'"),
            Some("SET NEW.b = '😀ş?'")
        );
        assert_eq!(whole_body(text, "SET NEW.c = '?ş?'"), None);
        assert_eq!(whole_body(text, ""), None);
    }

    #[test]
    fn a_view_reads_the_tables_after_from_and_join() {
        let view = "CREATE VIEW `v` AS select `a`.`id` AS `total` from (`a` join `b``c` on((`a`.`id` = `b``c`.`id`)))";
        assert!(reads_from(view, "a"));
        assert!(reads_from(view, "b`c"));
        assert!(!reads_from(view, "total"));
        assert!(!reads_from(view, "c"));
    }
}
