// Bismillah
//
// sqlite_dump.rs - Ozden DB v0.4
// A WHOLE DATABASE OF SQLITE INTO A FILE: as SQL (dump.rs: the statements the file of the database keeps, the rows, then the
// indexes, the views and the triggers, so that no trigger runs for a row read back in), or as a copy of the file itself,
// page by page. A virtual table (a full-text search, an R-tree) keeps its data in tables only its module may write: the
// SQL leaves it out with what uses it and says so, the copy has it.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::dump::{
    list_names, order_by_needs, DatabaseExport, DatabaseExported, DumpContent, DumpHead,
    DumpWriter, DumpedTable, Progress,
};
use crate::export::{export_columns, ExportFormat, ExportWriter, SqlDialect, SqlNames};
use crate::sqlite::{
    describe, make_select_sql, quote, quoted_names, read_table_info, stored_value, BUSY_TIMEOUT,
    MAIN, ROWID_TYPE,
};
use crate::{ColumnInfo, DbResult, PageRequest, TableInfo};
use rusqlite::backup::{Backup, StepResult};
use rusqlite::hooks::{AuthAction, AuthContext, Authorization};
use rusqlite::{Connection, OpenFlags};
use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The pages of one step of a copy: a Stop is seen, and the percent is told, between two of them
const COPY_PAGES: std::ffi::c_int = 2000;
const COPY_WAIT: Duration = Duration::from_millis(50);
const SYSTEM_NAMES: &str = "sqlite_";
const SEQUENCES: &str = "sqlite_sequence";

/// A row of sqlite_master
struct Item {
    /// "table", "index", "view" or "trigger"
    kind: String,
    name: String,
    /// The table of an index or of a trigger
    table: String,
    sql: String,
}

/// file_name: of the database, for the top of the file
pub(crate) fn export_database(
    conn: &Connection,
    file_name: &str,
    request: &DatabaseExport,
    progress: &Progress,
    out: &mut (dyn Write + Send),
) -> DbResult<DatabaseExported> {
    // WHY a transaction: every read in it finds the file as it was at the first one
    conn.execute_batch("BEGIN").map_err(describe)?;
    let exported = write_file(conn, file_name, request, progress, out);
    let _ = conn.execute_batch("ROLLBACK");
    exported
}

fn write_file(
    conn: &Connection,
    file_name: &str,
    request: &DatabaseExport,
    progress: &Progress,
    out: &mut (dyn Write + Send),
) -> DbResult<DatabaseExported> {
    let mut notes = Vec::new();
    let items = read_items(conn, request, &mut notes)?;
    let tables = read_tables(conn, &items, request.content)?;
    if request.content.has_structure() {
        note_keys(&tables, &mut notes);
    }
    let head = DumpHead {
        kind: "sqlite".to_string(),
        content: request.content,
        source: format!("{file_name} (SQLite {})", rusqlite::version()),
        charset: String::new(),
    };
    let mut file = DumpWriter::start(out, &head, progress)?;
    file.other_lines(match request.content {
        DumpContent::Rows => "\nBEGIN TRANSACTION;\nPRAGMA defer_foreign_keys = ON;\n",
        _ => "\nPRAGMA foreign_keys = OFF;\nBEGIN TRANSACTION;\n",
    })?;
    if request.content.has_structure() {
        write_numbers_of_file(conn, &mut file)?;
        for item in items.iter().filter(|item| item.kind == "table") {
            file.statement("table", &item.name, &item.sql)?;
        }
    } else {
        for table in &tables {
            let columns: Vec<_> = written_columns(table, request.content)
                .iter()
                .map(name_and_type)
                .collect();
            file.columns(&table.table, &columns)?;
        }
    }
    let mut exported = DatabaseExported::default();
    for table in &tables {
        let rows = match request.content.has_rows() {
            true => write_table(conn, table, request.content, &mut file)?,
            false => 0,
        };
        exported.tables.push(DumpedTable {
            name: table.table.clone(),
            rows,
        });
    }
    if request.content == DumpContent::All {
        write_next_numbers(conn, &tables, &mut file)?;
    }
    if request.content.has_structure() {
        // WHY the indexes after the rows: one index made at once is faster than one changed with each row
        for kind in ["index", "view", "trigger"] {
            for item in items.iter().filter(|item| item.kind == kind) {
                file.statement(kind, &item.name, &item.sql)?;
            }
        }
    }
    file.other_lines("\nCOMMIT;\n")?;
    exported.notes = notes;
    file.finish(&exported)?;
    Ok(exported)
}

// *** WHAT GOES INTO THE FILE

fn read_items(
    conn: &Connection,
    request: &DatabaseExport,
    notes: &mut Vec<String>,
) -> DbResult<Vec<Item>> {
    let all = read_all_items(conn)?;
    let kinds = read_table_kinds(conn)?;
    let kind_of = |name: &str| kinds.get(name).map(String::as_str).unwrap_or_default();
    let is_own = |item: &Item| !["virtual", "shadow"].contains(&kind_of(&item.table));
    let mut missing: HashSet<String> = HashSet::new();
    let mut items = Vec::new();
    let mut is_analyzed = false;
    for item in all {
        if item.name.starts_with(SYSTEM_NAMES) {
            is_analyzed = is_analyzed || item.name.starts_with("sqlite_stat");
            continue;
        }
        if request.takes(&item.table) && is_own(&item) {
            items.push(item);
            continue;
        }
        if item.kind == "table" || item.kind == "view" {
            missing.insert(item.name.to_lowercase());
        }
    }
    let virtual_names = names_of_kind(&kinds, "virtual", request);
    if !virtual_names.is_empty() {
        notes.push(format!(
            "Not in the file: {}. A virtual table (a full-text search, an R-tree…) keeps its data where only its module \
             writes; \"A copy of the file\" has it.",
            list_names(&virtual_names)
        ));
    }
    if request.content == DumpContent::Rows {
        return Ok(items);
    }
    if is_analyzed {
        notes.push(
            "The numbers of ANALYZE are not in the file: run ANALYZE after an import.".to_string(),
        );
    }
    leave_out_broken(conn, &mut items, missing, notes)?;
    Ok(items)
}

/// WHY by the order they were made in: a statement may use what came before it
fn read_all_items(conn: &Connection) -> DbResult<Vec<Item>> {
    let mut statement = conn
        .prepare("SELECT type, name, tbl_name, sql FROM main.sqlite_master WHERE sql IS NOT NULL ORDER BY rowid")
        .map_err(describe)?;
    let found = statement.query_map([], |row| {
        Ok(Item {
            kind: row.get(0)?,
            name: row.get(1)?,
            table: row.get(2)?,
            sql: row.get(3)?,
        })
    });
    found.and_then(Iterator::collect).map_err(describe)
}

/// The name of each table and its kind: "table", "view", "virtual" or "shadow" (a table of a virtual one)
fn read_table_kinds(conn: &Connection) -> DbResult<HashMap<String, String>> {
    let mut statement = conn
        .prepare("SELECT name, type FROM pragma_table_list WHERE schema = 'main'")
        .map_err(describe)?;
    let found = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)));
    found.and_then(Iterator::collect).map_err(describe)
}

fn names_of_kind(
    kinds: &HashMap<String, String>,
    kind: &str,
    request: &DatabaseExport,
) -> Vec<String> {
    let mut names: Vec<String> = kinds
        .iter()
        .filter(|(name, of)| *of == kind && request.takes(name))
        .map(|(name, _)| name.clone())
        .collect();
    names.sort();
    names
}

/// Takes the views and the triggers away that use a table that is not in the file. WHY the triggers too: every write to
/// their table would fail in the new database
fn leave_out_broken(
    conn: &Connection,
    items: &mut Vec<Item>,
    mut missing: HashSet<String>,
    notes: &mut Vec<String>,
) -> DbResult<()> {
    let uses = read_uses(conn, items)?;
    loop {
        let is_broken = |item: &Item| {
            let used = uses.get(&item.name.to_lowercase())?;
            used.iter().find(|table| missing.contains(*table)).cloned()
        };
        let Some((place, used)) = items
            .iter()
            .enumerate()
            .filter(|(_, item)| item.kind == "view" || item.kind == "trigger")
            .find_map(|(place, item)| is_broken(item).map(|used| (place, used)))
        else {
            return Ok(());
        };
        let item = items.remove(place);
        notes.push(format!(
            "Not in the file: the {} {}, which uses {used}, and that is not in the file.",
            item.kind, item.name
        ));
        if item.kind == "view" {
            let view = item.name.to_lowercase();
            // (the triggers of a view go with it)
            items.retain(|other| {
                !other.table.eq_ignore_ascii_case(&view) || other.kind != "trigger"
            });
            missing.insert(view);
        }
    }
}

/// The tables each view and each trigger uses (all in small letters). WHY the authorizer: SQLite names them itself while
/// it prepares a statement, so no SQL is read here; nothing of it runs
fn read_uses(conn: &Connection, items: &[Item]) -> DbResult<HashMap<String, HashSet<String>>> {
    let uses: Arc<Mutex<HashMap<String, HashSet<String>>>> = Arc::default();
    let seen = uses.clone();
    conn.authorizer(Some(move |context: AuthContext<'_>| {
        let table = match context.action {
            AuthAction::Read { table_name, .. }
            | AuthAction::Insert { table_name }
            | AuthAction::Delete { table_name }
            | AuthAction::Update { table_name, .. } => Some(table_name),
            _ => None,
        };
        if let (Some(user), Some(table)) = (context.accessor, table) {
            let mut uses = seen.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            uses.entry(user.to_lowercase())
                .or_default()
                .insert(table.to_lowercase());
        }
        Authorization::Allow
    }));
    let with_triggers: HashSet<&str> = items
        .iter()
        .filter(|item| item.kind == "trigger")
        .map(|item| item.table.as_str())
        .collect();
    for item in items
        .iter()
        .filter(|item| item.kind == "table" || item.kind == "view")
    {
        let name = quote(&item.name);
        let mut tried = vec![format!("SELECT * FROM {name}")];
        if with_triggers.contains(item.name.as_str()) {
            tried.push(format!("INSERT INTO {name} DEFAULT VALUES"));
            tried.push(format!("DELETE FROM {name}"));
            tried.extend(update_of_all(conn, &item.name));
        }
        for sql in tried {
            // (one that does not work here either says what it uses as far as it was read, and is written as it is)
            let _ = conn.prepare(&sql);
        }
    }
    conn.authorizer(None::<fn(AuthContext<'_>) -> Authorization>);
    let uses = uses.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    Ok(uses.clone())
}

/// An UPDATE that names every column, so a trigger of one of them is in it
fn update_of_all(conn: &Connection, table: &str) -> Option<String> {
    let info = read_table_info(conn, MAIN, table).ok()?;
    let parts: Vec<String> = info
        .columns
        .iter()
        .filter(|column| !column.is_generated && column.type_name != ROWID_TYPE)
        .map(|column| format!("{0} = {0}", quote(&column.name)))
        .collect();
    (!parts.is_empty()).then(|| format!("UPDATE {} SET {}", quote(table), parts.join(", ")))
}

fn read_tables(
    conn: &Connection,
    items: &[Item],
    content: DumpContent,
) -> DbResult<Vec<TableInfo>> {
    let tables: Vec<TableInfo> = items
        .iter()
        .filter(|item| item.kind == "table")
        .map(|item| read_table_info(conn, MAIN, &item.name))
        .collect::<DbResult<_>>()?;
    if content != DumpContent::Rows {
        return Ok(tables);
    }
    // WHY: the rows go into tables that are there, with their foreign keys
    Ok(order_by_needs(tables, |table, other| {
        let mut keys = table.foreign_keys.iter();
        keys.any(|key| key.referenced_table.eq_ignore_ascii_case(&other.table))
    }))
}

/// WHY said: a write to a table whose foreign key points at no table is an error
fn note_keys(tables: &[TableInfo], notes: &mut Vec<String>) {
    for table in tables {
        for key in &table.foreign_keys {
            let pointed = &key.referenced_table;
            if tables
                .iter()
                .any(|other| other.table.eq_ignore_ascii_case(pointed))
            {
                continue;
            }
            notes.push(format!(
                "A foreign key of {} points at {pointed}, which is not in the file.",
                table.table
            ));
        }
    }
}

// *** THE ROWS AND THE NUMBERS

fn write_table(
    conn: &Connection,
    info: &TableInfo,
    content: DumpContent,
    file: &mut DumpWriter<'_>,
) -> DbResult<u64> {
    let columns = written_columns(info, content);
    let names = SqlNames {
        table: quote(&info.table),
        columns: quoted_names(&columns),
        source: info.table.clone(),
        dialect: SqlDialect::Sqlite,
        overrides_identity: false,
        structure: String::new(),
        after_rows: String::new(),
    };
    let sql = make_select_sql(&PageRequest::whole(MAIN, &info.table), info, &columns)?;
    let mut statement = conn.prepare(&sql).map_err(describe)?;
    let mut writer = ExportWriter::part(file, &columns, names);
    let mut found = statement.raw_query();
    while let Some(row) = found.next().map_err(describe)? {
        let values = (0..columns.len())
            .map(|place| row.get_ref(place).map(stored_value))
            .collect::<Result<Vec<_>, _>>()
            .map_err(describe)?;
        writer.write_stored_row(&values)?;
    }
    Ok(writer.finish()?.rows)
}

/// WHY no rowid in a file of only the rows: they go beside the rows of a table that is there, and its rowids are taken
/// The type of a column that keeps every value as it is given, in the line of the columns of a file. WHY not "ANY": out of
/// a STRICT table a column of that type makes a number of '00123'
pub(crate) const STRICT_ANY: &str = "ANY (STRICT)";

/// A column as the file of only the rows names it, to be compared with the one the rows go into
pub(crate) fn name_and_type(column: &ColumnInfo) -> (String, String) {
    let is_strict_any = column.base_type.as_deref() == Some("BLOB");
    let type_name = if is_strict_any {
        STRICT_ANY
    } else {
        &column.type_name
    };
    (column.name.clone(), type_name.to_string())
}

fn written_columns(info: &TableInfo, content: DumpContent) -> Vec<ColumnInfo> {
    let mut columns = export_columns_of(info, ExportFormat::Sql);
    if content == DumpContent::Rows {
        columns.retain(|column| column.type_name != ROWID_TYPE);
    }
    columns
}

/// The columns a file has of a table: its rowid too when nothing else tells its rows apart
// WHY: in a table with a key of its own the rowid is only how the page finds a row
pub(crate) fn export_columns_of(info: &TableInfo, format: ExportFormat) -> Vec<ColumnInfo> {
    let mut columns = export_columns(info, format);
    let has_own_key = columns
        .iter()
        .any(|column| column.is_key && column.type_name != ROWID_TYPE);
    if has_own_key {
        columns.retain(|column| column.type_name != ROWID_TYPE);
    }
    columns
}

/// The two numbers a program keeps in the head of the file (which version its tables are, which program it is)
fn write_numbers_of_file(conn: &Connection, file: &mut DumpWriter<'_>) -> DbResult<()> {
    for name in ["application_id", "user_version"] {
        let number: i64 = conn
            .query_row(&format!("PRAGMA {name}"), [], |row| row.get(0))
            .map_err(describe)?;
        if number != 0 {
            file.statement("set", name, &format!("PRAGMA {name} = {number}"))?;
        }
    }
    Ok(())
}

/// The last number each AUTOINCREMENT column gave. WHY: the number of a deleted row is never given again, also in the copy
fn write_next_numbers(
    conn: &Connection,
    tables: &[TableInfo],
    file: &mut DumpWriter<'_>,
) -> DbResult<()> {
    let has_numbers: bool = conn
        .query_row(
            "SELECT count(*) > 0 FROM main.sqlite_master WHERE name = ?1",
            [SEQUENCES],
            |row| row.get(0),
        )
        .map_err(describe)?;
    if !has_numbers {
        return Ok(());
    }
    let mut statement = conn
        .prepare("SELECT seq FROM main.sqlite_sequence WHERE name = ?1 AND typeof(seq) = 'integer'")
        .map_err(describe)?;
    for table in tables {
        let name = format!("'{}'", table.table.replace('\'', "''"));
        let numbers: Vec<i64> = statement
            .query_map([&table.table], |row| row.get(0))
            .and_then(Iterator::collect)
            .map_err(describe)?;
        let Some(number) = numbers.first() else {
            continue;
        };
        file.statement(
            "number",
            &table.table,
            &format!("DELETE FROM {SEQUENCES} WHERE name = {name}"),
        )?;
        file.statement(
            "number",
            &table.table,
            &format!("INSERT INTO {SEQUENCES} (name, seq) VALUES ({name}, {number})"),
        )?;
    }
    Ok(())
}

// *** A COPY OF THE FILE

/// Copies the database into file, page by page, as it was at one moment. WHY the backup of SQLite, not a copy of the
/// file: a write on its way is in two files, and not VACUUM INTO, which may give a row without a key another rowid
pub(crate) fn copy_database(
    conn: &Connection,
    file: &Path,
    file_name: &str,
    progress: &Progress,
) -> DbResult<()> {
    let flags = OpenFlags::SQLITE_OPEN_READ_WRITE
        | OpenFlags::SQLITE_OPEN_CREATE
        | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let mut copy = Connection::open_with_flags(file, flags).map_err(describe)?;
    // WHY a read transaction: without it the copy begins again with every write of another program
    conn.execute_batch("BEGIN; SELECT count(*) FROM sqlite_master")
        .map_err(describe)?;
    let copied = copy_pages(conn, &mut copy, file_name, progress);
    let _ = conn.execute_batch("ROLLBACK");
    copied?;
    copy.close().map_err(|(_, error)| describe(error))
}

fn copy_pages(
    conn: &Connection,
    copy: &mut Connection,
    file_name: &str,
    progress: &Progress,
) -> DbResult<()> {
    let backup = Backup::new(conn, copy).map_err(describe)?;
    let mut waits_since: Option<Instant> = None;
    loop {
        progress.check()?;
        match backup.step(COPY_PAGES).map_err(describe)? {
            StepResult::Done => return Ok(()),
            StepResult::More => waits_since = None,
            // (another program writes to the file now)
            _ => {
                let since = waits_since.get_or_insert_with(Instant::now);
                if since.elapsed() > BUSY_TIMEOUT {
                    return Err(format!(
                        "The file is locked: another program writes to it. {file_name} is not copied."
                    ));
                }
                std::thread::sleep(COPY_WAIT);
            }
        }
        let pages = backup.progress();
        let done = i64::from(pages.pagecount - pages.remaining);
        progress.set_percent(file_name, done * 100 / i64::from(pages.pagecount.max(1)));
    }
}
