// Bismillah
//
// restore.rs - Ozden DB v0.4
// A FILE OF A WHOLE DATABASE READ BACK (the file of dump.rs): what every kind shares. The statements are run by the driver
// of the kind: mysql_restore.rs, pg_restore.rs, sqlite_restore.rs.
//
// Two rules:
// - A database that is there is never written over. A file with the structure goes into a new database, and when a
//   statement fails, or the person stops it, the new database goes too. A file of only the rows goes into tables that are
//   there, all of them or none (one transaction), and only into columns of the same types: so each value arrives as it is.
// - The file is read whole before the first statement runs: cut, changed, of another kind, or with a statement an export
//   does not write, it is refused and nothing is done. This keeps a person from a mistake (a file of another program may
//   hold DROP DATABASE), not from a file made to harm: the functions and the triggers of a file run with the rights of the
//   connection, as every SQL file.
//
// Started Date: December 2026
// Webpage: https://bug7a.github.io/
//
// Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
// Licensed under the Apache License, Version 2.0
// SPDX-License-Identifier: Apache-2.0

use crate::dump::{
    counts_of_end, list_names, DumpContent, DumpHead, DumpPart, DumpReader, DumpedTable, Progress,
    COLUMNS_PART, ROWS_PART,
};
use crate::DbResult;
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;

// The bytes of a read from the file: its statements are up to 1 MB
const READ_BYTES: usize = 1024 * 1024;
// The last line of a file is shorter
const END_BYTES: u64 = 400;

/// Where a file goes
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DatabaseImport {
    /// The new database (a file with the structure), or the one whose tables take the rows
    pub database: String,
    /// cancel_query() stops a statement by it ("" for none); Progress::stop() stops the work between them
    #[serde(default)]
    pub cancel_key: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DatabaseImported {
    /// The tables that were made or filled, and the rows written into them
    pub tables: Vec<DumpedTable>,
    /// What to know of what was made; each a sentence for the person
    pub notes: Vec<String>,
}

/// What a file says of itself, for the page that asks where it goes
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DumpFile {
    /// "mysql", "postgres" or "sqlite"
    pub kind: String,
    pub content: DumpContent,
    /// The database it was made from, and its server. Ex: "shop (MySQL 8.4.11)"
    pub source: String,
    /// Only the name of it (SQLite: of its file)
    pub name: String,
    pub tables: u64,
    pub rows: u64,
}

/// Reads the first and the last lines of a file (the rest is read by its import)
pub fn read_dump_file(file: &Path) -> DbResult<DumpFile> {
    let head = DumpReader::open(open(file)?)?.head;
    let mut input = File::open(file).map_err(|error| not_opened(file, &error))?;
    let size = input.metadata().map_err(not_read)?.len();
    input
        .seek(SeekFrom::Start(size.saturating_sub(END_BYTES)))
        .map_err(not_read)?;
    let mut end = Vec::new();
    input.read_to_end(&mut end).map_err(not_read)?;
    let counts = counts_of_end(&String::from_utf8_lossy(&end))?;
    let name = head
        .source
        .rsplit_once(" (")
        .map_or(head.source.as_str(), |(name, _)| name);
    Ok(DumpFile {
        name: name.to_string(),
        kind: head.kind,
        content: head.content,
        source: head.source,
        tables: counts.tables,
        rows: counts.rows,
    })
}

fn open(file: &Path) -> DbResult<BufReader<File>> {
    let input = File::open(file).map_err(|error| not_opened(file, &error))?;
    Ok(BufReader::with_capacity(READ_BYTES, input))
}

fn not_opened(file: &Path, error: &std::io::Error) -> String {
    format!("The file {} could not be opened: {error}", file.display())
}

fn not_read(error: std::io::Error) -> String {
    format!("The file could not be read: {error}")
}

// *** THE STATEMENTS AN EXPORT WRITES

/// How a statement of a part begins
pub(crate) struct PartRule {
    pub part: &'static str,
    pub starts: &'static [&'static str],
    /// true: the name of what it makes or fills comes next, in quotes and with no database before it
    pub is_named: bool,
}

pub(crate) const fn named(part: &'static str, starts: &'static [&'static str]) -> PartRule {
    PartRule {
        part,
        starts,
        is_named: true,
    }
}

pub(crate) const fn unnamed(part: &'static str, starts: &'static [&'static str]) -> PartRule {
    PartRule {
        part,
        starts,
        is_named: false,
    }
}

/// The letter the names of a kind stand in
pub(crate) fn check_part(part: &DumpPart, rules: &[PartRule], quote: char) -> DbResult<()> {
    if part.part == COLUMNS_PART {
        return part.columns().map(|_| ());
    }
    let is_right = rules.iter().any(|rule| {
        rule.part == part.part
            && rule
                .starts
                .iter()
                .filter_map(|start| part.statement.strip_prefix(start))
                .any(|rest| !rule.is_named || is_own_name(rest, quote))
    });
    is_right.then_some(()).ok_or_else(|| refused(part))
}

pub(crate) fn refused(part: &DumpPart) -> String {
    format!(
        "The file has a statement an export of Ozden DB does not write ({}). Nothing is imported.",
        name_of(part)
    )
}

/// true: text begins with a name in quotes, and the name is not the place of another one (`shop`.`orders`)
fn is_own_name(text: &str, quote: char) -> bool {
    let Some(mut rest) = text.strip_prefix(quote) else {
        return false;
    };
    while let Some(end) = rest.find(quote) {
        rest = &rest[end + quote.len_utf8()..];
        match rest.strip_prefix(quote) {
            // (a quote written twice is a letter of the name)
            Some(after) => rest = after,
            None => return !rest.trim_start().starts_with('.'),
        }
    }
    false
}

/// Ex: "the table orders", "the rows of orders"
pub(crate) fn name_of(part: &DumpPart) -> String {
    match part.part.as_str() {
        ROWS_PART => format!("the rows of {}", part.name),
        COLUMNS_PART => format!("the columns of {}", part.name),
        "set" => format!("the setting {}", part.name),
        other => format!("the {other} {}", part.name),
    }
}

// *** THE FILE, STATEMENT BY STATEMENT

/// A file that was read whole and is right; its statements come one by one
pub(crate) struct ImportFile<'a> {
    reader: DumpReader<BufReader<File>>,
    size: u64,
    pub progress: &'a Progress,
    /// The bytes of its longest statement
    pub longest: u64,
    /// The columns of each table of a file of only the rows
    pub columns: Vec<(String, Vec<(String, String)>)>,
    /// The other parts by their kinds: (part, name)
    pub parts: Vec<(String, String)>,
    imported: DatabaseImported,
}

impl<'a> ImportFile<'a> {
    /// kind: the one of the connection. check: is a statement one an export writes
    pub fn open(
        file: &Path,
        kind: &str,
        progress: &'a Progress,
        mut check: impl FnMut(&DumpPart) -> DbResult<()>,
    ) -> DbResult<Self> {
        let size = std::fs::metadata(file)
            .map_err(|error| not_opened(file, &error))?
            .len();
        let mut opened = Self {
            reader: DumpReader::open(open(file)?)?,
            size,
            progress,
            longest: 0,
            columns: Vec::new(),
            parts: Vec::new(),
            imported: DatabaseImported::default(),
        };
        check_kind(&opened.reader.head, kind)?;
        while let Some(part) = opened.read_part(false)? {
            check(&part)?;
            opened.longest = opened.longest.max(part.statement.len() as u64);
            match part.part.as_str() {
                ROWS_PART => {}
                COLUMNS_PART => opened.columns.push((part.name.clone(), part.columns()?)),
                _ => opened.parts.push((part.part, part.name)),
            }
        }
        opened.reader = DumpReader::open(open(file)?)?;
        Ok(opened)
    }

    pub fn head(&self) -> &DumpHead {
        &self.reader.head
    }

    /// The names of the parts of one kind. Ex: the events
    pub fn names_of(&self, part: &str) -> Vec<String> {
        let found = self.parts.iter().filter(|(kind, _)| kind == part);
        found.map(|(_, name)| name.clone()).collect()
    }

    /// The next statement to run; None: the file is at its end, and it is still the file that was checked
    pub fn next_part(&mut self) -> DbResult<Option<DumpPart>> {
        let Some(part) = self.read_part(true)? else {
            return Ok(None);
        };
        if ["table", ROWS_PART, COLUMNS_PART].contains(&part.part.as_str()) {
            self.table(&part.name);
        }
        Ok(Some(part))
    }

    /// is_run: the progress says what it is (while the file is only checked, the step is "")
    fn read_part(&mut self, is_run: bool) -> DbResult<Option<DumpPart>> {
        self.progress.check()?;
        let part = self.reader.next_part()?;
        let percent = self.reader.bytes * 100 / self.size.max(1);
        if let Some(part) = &part {
            let step = if is_run { part.name.as_str() } else { "" };
            self.progress.set_percent(step, percent as i64);
        }
        Ok(part)
    }

    fn table(&mut self, name: &str) -> &mut DumpedTable {
        let tables = &mut self.imported.tables;
        let place = match tables.iter().position(|table| table.name == name) {
            Some(place) => place,
            None => {
                tables.push(DumpedTable {
                    name: name.to_string(),
                    rows: 0,
                });
                tables.len() - 1
            }
        };
        &mut tables[place]
    }

    /// The rows the database says it wrote for a part. WHY counted: a trigger or a rule of the table may leave one out
    /// without an error
    pub fn wrote(&mut self, part: &DumpPart, rows: u64) -> DbResult<()> {
        if rows != part.rows {
            return Err(format!(
                "{} of {} rows were written: something in the table (a trigger, a rule) left the others out.",
                rows, part.rows
            ));
        }
        self.progress.add(&part.name, rows);
        self.table(&part.name).rows += rows;
        Ok(())
    }

    pub fn finish(self, notes: Vec<String>) -> DatabaseImported {
        DatabaseImported {
            notes,
            ..self.imported
        }
    }
}

fn check_kind(head: &DumpHead, kind: &str) -> DbResult<()> {
    if head.kind == kind {
        return Ok(());
    }
    Err(format!(
        "The file is of a {} database, and this connection is {}: the SQL of one is not the SQL of the other. Nothing \
         is imported.",
        kind_name(&head.kind),
        kind_name(kind)
    ))
}

fn kind_name(kind: &str) -> &str {
    match kind {
        "mysql" => "MySQL",
        "postgres" => "PostgreSQL",
        "sqlite" => "SQLite",
        other => other,
    }
}

/// The error of a statement, with what it was about
pub(crate) fn stopped_at(part: &DumpPart, error: &str) -> String {
    format!("The import stopped at {}: {error}", name_of(part))
}

// *** THE ROWS INTO TABLES THAT ARE THERE

/// The columns of the rows of a table of the file, compared with the ones that are here (here: None: no such table).
/// WHY the same types, letter by letter: a server rounds a number or cuts the hours of a time without an error, when the
/// column is narrower. is_same: the type of here and the one of the file
pub(crate) fn check_columns(
    table: &str,
    in_file: &[(String, String)],
    here: Option<&[(String, String)]>,
    is_same: impl Fn(&str, &str) -> bool,
) -> DbResult<()> {
    let Some(here) = here else {
        return Err(format!(
            "There is no table {table} here: the file has only the rows, and they go into tables that are there. Nothing \
             is imported."
        ));
    };
    let missing: Vec<String> = in_file
        .iter()
        .filter(|(name, _)| !here.iter().any(|(other, _)| other == name))
        .map(|(name, _)| name.clone())
        .collect();
    if !missing.is_empty() {
        return Err(format!(
            "The table {table} has no {} {}, which the rows of the file have. Nothing is imported.",
            if missing.len() == 1 {
                "column"
            } else {
                "columns"
            },
            list_names(&missing)
        ));
    }
    for (name, type_name) in in_file {
        let own = here.iter().find(|(other, _)| other == name);
        let own = own
            .map(|(_, type_name)| type_name.as_str())
            .unwrap_or_default();
        if !is_same(own, type_name) {
            return Err(format!(
                "The column {name} of {table} is {} here and {} in the file: a value could be changed on its way. Nothing \
                 is imported.",
                shown_type(own),
                shown_type(type_name)
            ));
        }
    }
    Ok(())
}

fn shown_type(type_name: &str) -> &str {
    if type_name.is_empty() {
        "without a type"
    } else {
        type_name
    }
}

/// Said after an import of rows: the triggers of the tables ran for them
pub(crate) fn note_triggers(triggers: &[String], notes: &mut Vec<String>) {
    if !triggers.is_empty() {
        notes.push(format!(
            "The triggers of the tables ran for the new rows: {}.",
            list_names(triggers)
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RULES: &[PartRule] = &[
        named("table", &["CREATE TABLE "]),
        named("rows", &["INSERT INTO "]),
        unnamed("key", &["ALTER TABLE "]),
    ];

    fn is_taken(part: &str, statement: &str) -> bool {
        let part = DumpPart {
            part: part.to_string(),
            name: "t".to_string(),
            statement: statement.to_string(),
            rows: 0,
        };
        check_part(&part, RULES, '`').is_ok()
    }

    #[test]
    fn only_the_statements_of_an_export_are_taken() {
        assert!(is_taken("table", "CREATE TABLE `t` (id INT)"));
        assert!(is_taken("table", "CREATE TABLE `a``.b`(id INT)"));
        assert!(is_taken("key", "ALTER TABLE ONLY t ADD ..."));
        assert!(is_taken("columns", "-- [[\"id\",\"int\"]]"));
        let refused = [
            ("table", "DROP TABLE `t`"),
            ("table", "CREATE TABLE `shop`.`t` (id INT)"),
            ("table", "CREATE TABLE `shop` . `t` (id INT)"),
            ("table", "CREATE TABLE t (id INT)"),
            ("table", "CREATE TABLE `t"),
            ("rows", "CREATE TABLE `t` (id INT)"),
            ("user", "CREATE USER `t`"),
            ("columns", "DROP TABLE `t`"),
        ];
        for (part, statement) in refused {
            assert!(!is_taken(part, statement), "{part}: {statement}");
        }
    }

    #[test]
    fn the_rows_go_only_into_the_same_columns() {
        let is_same = |own: &str, in_file: &str| own.eq_ignore_ascii_case(in_file);
        let columns = |list: &[(&str, &str)]| -> Vec<(String, String)> {
            let owned =
                |(name, type_name): &(&str, &str)| (name.to_string(), type_name.to_string());
            list.iter().map(owned).collect()
        };
        let in_file = columns(&[("id", "int"), ("price", "decimal(12,4)")]);
        let check =
            |here: &[(&str, &str)]| check_columns("t", &in_file, Some(&columns(here)), is_same);
        assert_eq!(
            check(&[("new", "int"), ("price", "DECIMAL(12,4)"), ("id", "int")]),
            Ok(())
        );
        assert!(check(&[("id", "int")])
            .unwrap_err()
            .contains("no column price"));
        let error = check(&[("id", "int"), ("price", "decimal(8,2)")]).unwrap_err();
        assert!(
            error.contains("decimal(8,2) here and decimal(12,4) in the file"),
            "{error}"
        );
        let error = check_columns("t", &in_file, None, is_same).unwrap_err();
        assert!(error.contains("no table t"), "{error}");
    }
}
